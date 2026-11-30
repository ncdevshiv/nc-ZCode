export interface RemoteSyncWriteAccessResult {
  ok: boolean;
  path: string;
  error?: string;
}

/** 每次推送结束后写入本机的设备同步状态。 */
export type DeviceSyncResult = "success" | "partial" | "failed";

export interface DeviceSyncState {
  lastSyncAt: number;
  lastResult: DeviceSyncResult;
}

/**
 * 用户配置同步通道（`user-config-sync`）按 category 区分的分类：子智能体、命令、钩子共用这一个通道。
 * 新分类在这里追加 id，并在 UserConfigSyncPayloadMap 登记 payload 类型。
 */
export type UserConfigSyncCategory = "subagents" | "commands" | "hooks";

// ============================================================================
// SSH 远程源服务器存储（`source-server` 通道）—— 本地持久化层。
// 这是 reference `packages/shared/src/source-server/contracts.ts` 的可移植核心：
// 设备记录 + 连接配置档案 + 工作区历史 + getSnapshot 投影。连接/部署/迁移（需要
// 活的 SSH 传输层）不在本存储内；派生的 connection-state / migration 计数因此为空。
// ============================================================================

/** 连接配置档案的传输目标，按 `kind` 区分（对应 `sourceServerProfileTargetSchema`）。 */
export type SourceServerProfileTarget =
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

/** 连接配置档案的传输类型（与 target.kind 对应）。 */
export type SourceServerTransport = "ssh" | "wsl" | "docker";

/** 保存的连接配置档案（对应 `connectionProfileSchema`）。 */
export interface SourceServerConnectionProfile {
  profileId: string;
  sourceServerId?: string;
  displayName?: string;
  transport: SourceServerTransport;
  target: SourceServerProfileTarget;
  lastConnectedAt?: number;
  lastConnectError?: string;
  createdAt: number;
  lifecycleState: "active" | "retired";
  retiredReason?: string;
  retiredAt?: number;
}

/** 工作区打开历史条目（对应 `sourceServerWorkspaceHistoryEntrySchema`），供迁移建议使用。 */
export interface SourceServerWorkspaceHistoryEntry {
  workspacePath: string;
  workspaceIdentity?: string;
  legacyWorkspaceIdentity?: string;
  profileId: string;
  sourceServerId?: string;
  lastOpenedAt: number;
}

/** 远程源服务器设备记录（对应 `sourceServerRecordSchema`）。 */
export interface SourceServerRecord {
  sourceServerId: string;
  displayName: string;
  osUser?: string;
  hostname?: string;
  lastSeenVersion?: string;
  lastOnlineAt?: number;
  preferredProfileId?: string;
  installState: "installed" | "uninstalled";
  declaredWorkspaces: Array<{ workspacePath: string; workspaceIdentity?: string; label?: string }>;
}

/**
 * `source-server` 通道 `getSnapshot` 的返回投影（对应 `sourceServerManagementSnapshotSchema`）。
 * `states` / `failedPathCount` / `abandonedPathCount` / `migrationCounts` 由活的连接/迁移引擎
 * 派生，在仅有本地存储时为空。
 */
export interface SourceServerManagementSnapshot {
  generation: number;
  profiles: SourceServerConnectionProfile[];
  servers: SourceServerRecord[];
  workspaceHistory: SourceServerWorkspaceHistoryEntry[];
  states: unknown[];
  failedPathCount: number;
  abandonedPathCount: number;
  migrationCounts: unknown[];
}
