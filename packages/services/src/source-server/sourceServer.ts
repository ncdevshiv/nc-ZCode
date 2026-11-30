//! `source-server` service — the local source-server + connection-profile store
//! (backed by the Rust `source-server` channel, `nc-code-services-source-server`).
//!
//! This is the portable local-persistence surface only: `getSnapshot` + CRUD. The
//! remote-execution methods (connect/deploy/migrate) are intentionally NOT on this
//! facade — they need a live SSH/WSL/docker transport nc-code does not have, and the
//! Rust channel rejects them with a typed `SourceServerRemoteTransportNotAvailable`.
//! Keeping them off the typed facade means the renderer cannot even call a method that
//! would fake success.

import { ServiceChannels } from "@zcode/shared";
import { createServiceDescriptor } from "../descriptors.js";
import type { SourceServerManagementSnapshot } from "@zcode/shared";

/** Re-exported from shared so the UI and the Rust store agree on the wire shape. */
export type {
  SourceServerProfileTarget,
  SourceServerTransport,
  SourceServerConnectionProfile,
  SourceServerWorkspaceHistoryEntry,
  SourceServerRecord,
  SourceServerManagementSnapshot,
} from "@zcode/shared";

/** `addProfile` input: transport + discriminated target (+ optional existing server). */
export interface SourceServerAddProfileInput {
  readonly transport: "ssh" | "wsl" | "docker";
  readonly target: SourceServerProfileTargetInput;
  readonly displayName?: string;
  readonly sourceServerId?: string;
}

/** Discriminated target as accepted by `addProfile` (mirrors the Rust `ProfileTarget`). */
export type SourceServerProfileTargetInput =
  | {
      kind: "ssh";
      host: string;
      port?: number;
      username: string;
      sshConfigAlias?: string;
      privateKeyPath?: string;
    }
  | { kind: "wsl"; distro?: string; user?: string }
  | { kind: "docker"; container: string };

export interface ISourceServerManagementService {
  /** The UI-facing projection (`sourceServerManagementSnapshotSchema`). */
  getSnapshot(): Promise<SourceServerManagementSnapshot>;
  /** Add a connection profile; with no `sourceServerId` it introduces a new device. */
  addProfile(input: SourceServerAddProfileInput): Promise<SourceServerManagementSnapshot>;
  /** Soft-retire a profile (no longer active, identity preserved). */
  retireProfile(input: { profileId: string }): Promise<SourceServerManagementSnapshot>;
  /** Hard-remove a device and cascade to its profiles + workspace history. */
  removeSourceServer(input: {
    sourceServerId: string;
  }): Promise<{ removedProfiles: string[] }>;
  setPreferredProfile(input: {
    sourceServerId: string;
    profileId: string;
  }): Promise<SourceServerManagementSnapshot>;
  recordWorkspaceOpen(input: {
    workspacePath: string;
    profileId: string;
    sourceServerId?: string;
    workspaceIdentity?: string;
  }): Promise<SourceServerManagementSnapshot>;
}

export const ISourceServerManagementService = createServiceDescriptor<ISourceServerManagementService>(
  ServiceChannels.SourceServer,
);
