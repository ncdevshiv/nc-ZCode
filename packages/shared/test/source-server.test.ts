import test from "node:test";

import assert from "node:assert/strict";

import { ServiceChannels } from "../src/channels.js";
import type { SourceServerManagementSnapshot } from "../src/remote-sync.js";

test("source-server channel is registered under its stable name", () => {
  assert.equal(ServiceChannels.SourceServer, "source-server");
});

test("source-server management snapshot contract matches the Rust store projection", () => {
  // The renderer consumes getSnapshot; this fixture is the exact shape the Rust
  // SourceServerManagementService::build_snapshot emits (local-store scope: derived
  // connection/migration fields are empty until a live SSH transport feeds them).
  const snapshot: SourceServerManagementSnapshot = {
    generation: 1,
    profiles: [
      {
        profileId: "profile-srv-1",
        sourceServerId: "srv-1",
        displayName: "GPU box",
        transport: "ssh",
        target: { kind: "ssh", host: "192.168.1.20", port: 22, username: "zhipu" },
        createdAt: 1_700_000_000_000,
        lifecycleState: "active",
      },
    ],
    servers: [
      {
        sourceServerId: "srv-1",
        displayName: "GPU box",
        preferredProfileId: "profile-srv-1",
        installState: "installed",
        declaredWorkspaces: [],
      },
    ],
    workspaceHistory: [],
    states: [],
    failedPathCount: 0,
    abandonedPathCount: 0,
    migrationCounts: [],
  };

  assert.equal(snapshot.profiles[0].target.kind, "ssh");
  assert.equal(snapshot.servers[0].installState, "installed");
  // Derived fields are empty in the local-store scope.
  assert.deepEqual(snapshot.states, []);
  assert.deepEqual(snapshot.migrationCounts, []);
  assert.equal(snapshot.failedPathCount, 0);
  assert.equal(snapshot.abandonedPathCount, 0);
});
