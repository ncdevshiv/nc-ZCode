import { useMemo } from "react";
import { ArrowRightLeft, Server } from "lucide-react";
import type { SourceServerManagementSnapshot } from "@zcode/shared";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { buildDataSyncDeviceRows, type DataSyncDeviceRow } from "./deviceRows.js";

export interface DataSyncSectionProps {
  /** The local source-server management snapshot (`source-server.getSnapshot`). */
  snapshot: SourceServerManagementSnapshot | null;
  /** Opening the migration wizard imports local config from other AI tools (SSH-dependent). */
  onOpenMigration?: () => void;
}

/**
 * Data-sync settings section: renders the device list + per-device connection-profile rows
 * from the local source-server store (`source-server.getSnapshot`).
 *
 * Scope: this is the genuinely-local half of the reference data-sync UI. The reference also
 * opens a live SSH connection wizard and a push dialog (subagents/commands/hooks via
 * `user-config-sync`); those need a live SSH transport nc-code does not have, so every device
 * reports `disconnected` and connect/retry actions are not offered (they would fake a
 * connection). The migration entry point is exposed only when a handler is provided.
 */
export function DataSyncSection(props: DataSyncSectionProps) {
  const { intl } = useZCodeIntl();
  const devices = useMemo(() => buildDataSyncDeviceRows(props.snapshot), [props.snapshot]);

  return (
    <div className="space-y-6" data-testid="remote-sync-section">
      <div className="space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-ui-settings-title font-semibold tracking-tight text-foreground lg:text-ui-settings-title-lg">
            {intl.formatMessage({ id: "remoteSync.title" })}
          </h2>
          {props.onOpenMigration ? (
            <div data-testid="remote-sync-list-actions">
              <button
                type="button"
                data-testid="remote-sync-migrate"
                onClick={props.onOpenMigration}
              >
                <ArrowRightLeft className="size-3.5" aria-hidden="true" />
                {intl.formatMessage({ id: "remoteSync.action.migrate" })}
              </button>
            </div>
          ) : null}
        </div>
        <p
          className="text-ui-base text-remote-foreground-muted"
          data-testid="remote-sync-description"
        >
          {intl.formatMessage({ id: "remoteSync.description" })}
        </p>
      </div>

      {devices.length === 0 ? (
        <div
          data-testid="remote-sync-empty"
          className="rounded-xl border border-dashed border-border px-6 py-12 text-center"
        >
          <Server className="mx-auto size-8 text-foreground-subtlest" aria-hidden="true" />
          <div className="mt-3 text-ui-base font-medium text-foreground">
            {intl.formatMessage({ id: "remoteSync.empty.title" })}
          </div>
          <p className="mx-auto mt-1 max-w-md text-ui-sm text-foreground-subtle">
            {intl.formatMessage({ id: "remoteSync.empty.description" })}
          </p>
        </div>
      ) : (
        <div
          data-testid="remote-sync-device-list"
          className="overflow-hidden rounded-xl bg-surface"
        >
          {devices.map((device) => (
            <DeviceRow key={device.sourceServerId} device={device} />
          ))}
        </div>
      )}
    </div>
  );
}

function DeviceRow({ device }: { device: DataSyncDeviceRow }) {
  const { intl } = useZCodeIntl();
  return (
    <div
      data-testid={`remote-sync-device-${device.sourceServerId}`}
      data-source-server-id={device.sourceServerId}
      data-device-state={device.connection}
      className="space-y-3 px-4 py-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-ui-base font-medium text-foreground">{device.name}</div>
          <div className="mt-0.5 break-words text-ui-sm text-remote-foreground-muted">
            {device.description}
          </div>
        </div>
        <ConnectionBadge connection={device.connection} />
      </div>
      {device.profiles.length > 0 ? (
        <ul data-testid="remote-sync-device-profiles" className="space-y-1.5">
          {device.profiles.map((profile) => (
            <li
              key={profile.profileId}
              data-testid={`remote-sync-profile-${profile.profileId}`}
              data-profile-state={profile.lifecycleState}
              className="flex items-center gap-2 text-ui-sm text-remote-foreground-muted"
            >
              <span className="font-mono">{profile.transport}</span>
              <span className="break-words">{profile.targetLabel}</span>
              {profile.isPreferred ? (
                <span className="text-foreground-subtle">
                  {intl.formatMessage({ id: "remoteSync.profile.preferred" })}
                </span>
              ) : null}
              {profile.lifecycleState === "retired" ? (
                <span className="text-foreground-subtle">
                  {intl.formatMessage({ id: "remoteSync.profile.retired" })}
                </span>
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

function ConnectionBadge({
  connection,
}: {
  connection: "online" | "connecting" | "disconnected";
}) {
  const { intl } = useZCodeIntl();
  // No live transport: every device derives as disconnected. The dot + label are honest.
  const labelId =
    connection === "online"
      ? "remoteSync.device.status.online"
      : connection === "connecting"
        ? "remoteSync.device.status.connecting"
        : "remoteSync.device.status.offline";
  return (
    <div
      data-testid="remote-sync-device-connection"
      className="flex items-center gap-1.5 text-ui-sm text-remote-foreground-muted"
    >
      <span className="size-1.5 shrink-0 rounded-full bg-current" aria-hidden="true" />
      <span data-testid="remote-sync-device-status">{intl.formatMessage({ id: labelId })}</span>
    </div>
  );
}
