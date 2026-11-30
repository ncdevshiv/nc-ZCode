//! Pure derivation of the data-sync device rows from a `SourceServerManagementSnapshot`.
//!
//! Extracted from the reference `DataSyncSection.buildDataSyncDevices` so it can be unit
//! tested without React render infra (nc-code's UI tests are pure `node:test` modules).
//!
//! Scope note: the reference derives a live connection dimension per device from the
//! connection-state machine + remote-connection presentation (`resolveRemoteConnectionPresentation`).
//! Those states are produced by a live SSH/WSL/docker transport, which nc-code does not have.
//! Until one exists the Rust store reports `states: []`, so every device derives as
//! `disconnected` — the honest local-store reading, never a fake "online".

import type {
  SourceServerConnectionProfile,
  SourceServerManagementSnapshot,
} from "@zcode/shared";

/** A device row's connection dimension. With no live transport every device is `disconnected`. */
export type DataSyncDeviceConnection = "online" | "connecting" | "disconnected";

/** One connection-profile row under a device (the transport + address to reach it). */
export interface DataSyncProfileRow {
  readonly profileId: string;
  readonly transport: string;
  /** Human-readable target summary, e.g. `zhipu@192.168.1.20:22` or `Ubuntu` or `container`. */
  readonly targetLabel: string;
  readonly lifecycleState: "active" | "retired";
  readonly isPreferred: boolean;
}

/** A device row: an installed source server with at least one non-retired profile. */
export interface DataSyncDeviceRow {
  readonly sourceServerId: string;
  readonly name: string;
  /** transport + address of the preferred (or first active) profile. */
  readonly description: string;
  readonly connection: DataSyncDeviceConnection;
  /** The profile whose transport/address the row shows (preferred, else first active). */
  readonly profileId?: string;
  readonly profiles: readonly DataSyncProfileRow[];
}

/** Human-readable target summary for a profile's discriminated target. */
export function formatProfileTargetLabel(
  profile: SourceServerConnectionProfile,
): string {
  const target = profile.target;
  switch (target.kind) {
    case "ssh": {
      const userinfo = target.username ? `${target.username}@` : "";
      const port = target.port ? `:${target.port}` : "";
      return `${userinfo}${target.host}${port}`;
    }
    case "wsl":
      return target.distro ?? "WSL";
    case "docker":
      return target.container;
  }
}

/** Preferred profile for a server, else its first active profile, else undefined. */
function pickPrimaryProfile(
  snapshot: SourceServerManagementSnapshot,
  serverId: string,
  preferredProfileId?: string,
): SourceServerConnectionProfile | undefined {
  const active = snapshot.profiles.filter(
    (profile) =>
      profile.sourceServerId === serverId && profile.lifecycleState !== "retired",
  );
  if (active.length === 0) return undefined;
  if (preferredProfileId) {
    const preferred = active.find((profile) => profile.profileId === preferredProfileId);
    if (preferred) return preferred;
  }
  return active[0];
}

/**
 * Devices come from the local Source Server management snapshot: installed servers with at
 * least one non-retired connection profile. Transport/address come from the primary profile;
 * connection is always `disconnected` because there is no live transport to report state.
 */
export function buildDataSyncDeviceRows(
  snapshot: SourceServerManagementSnapshot | null | undefined,
): DataSyncDeviceRow[] {
  if (!snapshot) return [];
  const rows: DataSyncDeviceRow[] = [];
  for (const server of snapshot.servers) {
    if (server.installState !== "installed") continue;
    const hasActiveProfile = snapshot.profiles.some(
      (profile) =>
        profile.sourceServerId === server.sourceServerId &&
        profile.lifecycleState !== "retired",
    );
    if (!hasActiveProfile) continue;
    const primary = pickPrimaryProfile(
      snapshot,
      server.sourceServerId,
      server.preferredProfileId,
    );
    const profiles: DataSyncProfileRow[] = snapshot.profiles
      .filter((profile) => profile.sourceServerId === server.sourceServerId)
      .map((profile) => ({
        profileId: profile.profileId,
        transport: profile.transport,
        targetLabel: formatProfileTargetLabel(profile),
        lifecycleState: profile.lifecycleState === "retired" ? "retired" : "active",
        isPreferred: profile.profileId === server.preferredProfileId,
      }));
    rows.push({
      sourceServerId: server.sourceServerId,
      name: server.displayName,
      description: primary
        ? `${primary.transport} · ${formatProfileTargetLabel(primary)}`
        : server.displayName,
      connection: "disconnected",
      profileId: primary?.profileId,
      profiles,
    });
  }
  return rows;
}
