//! `source-server-workspace` service — the route-independent remote workspace identity,
//! canonical-key resolution, and migration report/retry/abandon surface
//! (backed by the Rust `source-server-workspace` channel,
//! `nc-code-services-source-server-workspace`).
//!
//! The identity is `remote:server:<sourceServerId>:<posixPath>` — stable across route
//! changes (SSH/WSL/docker) because it is keyed on the source server + canonical path, not
//! on how the workspace was reached. `resolveWorkspace` is idempotent: re-resolving a known
//! workspace returns the same canonical key with no merge.

import { ServiceChannels } from "@zcode/shared";
import { createServiceDescriptor } from "../descriptors.js";

/** Input to `resolveWorkspace`. `sourceServerId` is required — the Rust channel builds the
 * stable `remote:server:<id>:<path>` identity from it, so callers never hand-splice it.
 * `legacyRouteHint` / `variants` / `conflictingKeys` drive the legacy-variant merge election. */
export interface SourceServerResolveWorkspaceInput {
  readonly workspacePath: string;
  readonly sourceServerId: string;
  readonly legacyRouteHint?: string;
  readonly variants?: readonly string[];
  readonly conflictingKeys?: readonly string[];
}

/** Result of `resolveWorkspace`. `migrationId` is present only when this resolve triggered a
 * legacy-variant merge (which opens a migration record). */
export interface SourceServerResolveWorkspaceResult {
  readonly canonicalWorkspaceKey: string;
  readonly resolvedIdentity: string;
  readonly mergedKeys: readonly string[];
  readonly migrationId?: string;
}

/** A single migration record in the report. */
export interface SourceServerMigrationReportRow {
  readonly migrationId: string;
  readonly workspacePath: string;
  readonly canonicalKey: string;
  readonly variants: readonly string[];
  readonly status: "active" | "completed" | "failed" | "abandoned" | "abandoned-diverged";
  readonly error?: string;
}

/** The migration report: counts plus one row per known migration. */
export interface SourceServerMigrationReport {
  readonly failedPathCount: number;
  readonly abandonedPathCount: number;
  readonly reports: readonly SourceServerMigrationReportRow[];
}

/** Input to `abandonFailedWorkspace` / `retryWorkspaceMigration` — identifies the migration. */
export interface SourceServerMigrationPathAction {
  readonly migrationId: string;
}

export interface ISourceServerWorkspaceService {
  /** Resolve (or re-resolve) a workspace to its stable canonical key; idempotent for a known
   * workspace. Throws a typed error when a hint is required or an identity conflict occurs. */
  resolveWorkspace(
    input: SourceServerResolveWorkspaceInput,
  ): Promise<SourceServerResolveWorkspaceResult>;
  /** The migration report (counts + rows). Empty when no legacy merge has ever run. */
  getMigrationReport(): Promise<SourceServerMigrationReport>;
  /** Freeze a failed migration: its canonical key becomes the standing alias. */
  abandonFailedWorkspace(action: SourceServerMigrationPathAction): Promise<SourceServerMigrationReport>;
  /** Clear an abandoned/failed freeze so the next resolve can re-merge. */
  retryWorkspaceMigration(action: SourceServerMigrationPathAction): Promise<SourceServerMigrationReport>;
}

export const ISourceServerWorkspaceService = createServiceDescriptor<ISourceServerWorkspaceService>(
  ServiceChannels.SourceServerWorkspace,
);
