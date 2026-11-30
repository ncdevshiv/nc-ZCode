import test from "node:test";

import assert from "node:assert/strict";

import type { SourceServerManagementSnapshot } from "@zcode/shared";
import { buildDataSyncDeviceRows, formatProfileTargetLabel } from "../src/data-sync/deviceRows.js";

function sshProfile(
  profileId: string,
  sourceServerId: string,
  overrides: Partial<
    Extract<
      SourceServerManagementSnapshot["profiles"][number]["target"],
      { kind: "ssh" }
    >
  > = {},
) {
  return {
    profileId,
    sourceServerId,
    transport: "ssh" as const,
    target: {
      kind: "ssh" as const,
      host: "192.168.1.20",
      username: "zhipu",
      port: 22,
      ...overrides,
    },
    createdAt: 1_700_000_000_000,
    lifecycleState: "active" as const,
  };
}

function snapshot(
  overrides: Partial<SourceServerManagementSnapshot> = {},
): SourceServerManagementSnapshot {
  return {
    generation: 1,
    profiles: [],
    servers: [],
    workspaceHistory: [],
    states: [],
    failedPathCount: 0,
    abandonedPathCount: 0,
    migrationCounts: [],
    ...overrides,
  };
}

test("null / empty snapshot yields no device rows", () => {
  assert.deepEqual(buildDataSyncDeviceRows(null), []);
  assert.deepEqual(buildDataSyncDeviceRows(undefined), []);
  assert.deepEqual(buildDataSyncDeviceRows(snapshot()), []);
});

test("an installed server with an active profile becomes a device row", () => {
  const snap = snapshot({
    servers: [
      {
        sourceServerId: "srv-1",
        displayName: "GPU box",
        preferredProfileId: "profile-1",
        installState: "installed",
        declaredWorkspaces: [],
      },
    ],
    profiles: [sshProfile("profile-1", "srv-1")],
  });
  const rows = buildDataSyncDeviceRows(snap);
  assert.equal(rows.length, 1);
  assert.equal(rows[0].sourceServerId, "srv-1");
  assert.equal(rows[0].name, "GPU box");
  // description = transport · target
  assert.equal(rows[0].description, "ssh · zhipu@192.168.1.20:22");
  // No live transport: every device derives as disconnected.
  assert.equal(rows[0].connection, "disconnected");
  assert.equal(rows[0].profileId, "profile-1");
  assert.equal(rows[0].profiles.length, 1);
  assert.equal(rows[0].profiles[0].targetLabel, "zhipu@192.168.1.20:22");
  assert.equal(rows[0].profiles[0].isPreferred, true);
});

test("uninstalled servers and servers without active profiles are excluded", () => {
  const snap = snapshot({
    servers: [
      {
        sourceServerId: "srv-uninstalled",
        displayName: "off",
        installState: "uninstalled",
        declaredWorkspaces: [],
      },
      {
        sourceServerId: "srv-retired-only",
        displayName: "retired",
        installState: "installed",
        declaredWorkspaces: [],
      },
    ],
    profiles: [
      { ...sshProfile("profile-r", "srv-retired-only"), lifecycleState: "retired" as const },
    ],
  });
  // Both are filtered out: one uninstalled, one has only a retired profile.
  assert.deepEqual(buildDataSyncDeviceRows(snap), []);
});

test("the preferred profile is chosen as primary, else the first active", () => {
  const snap = snapshot({
    servers: [
      {
        sourceServerId: "srv-1",
        displayName: "box",
        preferredProfileId: "profile-2",
        installState: "installed",
        declaredWorkspaces: [],
      },
    ],
    profiles: [
      sshProfile("profile-1", "srv-1", { host: "10.0.0.1", username: "a", port: undefined }),
      sshProfile("profile-2", "srv-1", { host: "10.0.0.2", username: "b", port: undefined }),
    ],
  });
  const rows = buildDataSyncDeviceRows(snap);
  assert.equal(rows[0].profileId, "profile-2");
  assert.equal(rows[0].description, "ssh · b@10.0.0.2");
  // Both profiles are listed under the device; only profile-2 is preferred.
  assert.equal(rows[0].profiles.length, 2);
  assert.equal(rows[0].profiles[0].isPreferred, false);
  assert.equal(rows[0].profiles[1].isPreferred, true);
});

test("formatProfileTargetLabel renders ssh / wsl / docker targets", () => {
  const base = { profileId: "p", sourceServerId: "s", createdAt: 0 };
  assert.equal(
    formatProfileTargetLabel({
      ...base,
      transport: "ssh",
      lifecycleState: "active",
      target: { kind: "ssh", host: "h", username: "u" },
    }),
    "u@h",
  );
  assert.equal(
    formatProfileTargetLabel({
      ...base,
      transport: "wsl",
      lifecycleState: "active",
      target: { kind: "wsl", distro: "Ubuntu" },
    }),
    "Ubuntu",
  );
  assert.equal(
    formatProfileTargetLabel({
      ...base,
      transport: "docker",
      lifecycleState: "active",
      target: { kind: "docker", container: "dev" },
    }),
    "dev",
  );
});
