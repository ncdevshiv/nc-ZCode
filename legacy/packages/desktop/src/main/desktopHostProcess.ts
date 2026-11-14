import { ingestToolExecResource } from "./desktopResourceTelemetry.js";
import { ingestMcpResourceSamples } from "./processResourceMcpTelemetrySource.js";
/* eslint-disable max-lines -- host process Ã§Â»Å¸Ã¤Â¸â‚¬Ã¥Â¤â€žÃ§Ââ€  mainÃ¢â€ â€host Ã§â€Å¸Ã¥â€˜Â½Ã¥â€˜Â¨Ã¦Å“Å¸Ã£â‚¬ÂÃ¦â€”Â¥Ã¥Â¿â€”Ã£â‚¬ÂZCode AgentÃ¯Â¼Å’Ã¦â€¹â€ Ã¥Ë†â€ Ã¥â€°ÂÃ¥â€¦Ë†Ã¤Â¿ÂÃ¦Å’ÂÃ¨Â·Â¨Ã¨Â¿â€ºÃ§Â¨â€¹Ã¦Â¶Ë†Ã¦ÂÂ¯Ã¦â€Â¶Ã¥ÂÂ£Ã£â‚¬â€š */
import { bindDatabaseStartupRelay } from "./databaseStartupRelay.js";
import { randomUUID } from "node:crypto";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { isRustHostEnabled, resolveRustServerPath } from "./rustHostSpawn.js";
import {
  app,
  BrowserWindow,
  MessageChannelMain,
  utilityProcess as electronUtilityProcess,
} from "electron";
import type { MessagePortMain, UtilityProcess as ElectronUtilityProcess } from "electron";
import {
  type HostAgentProcessErrorResponse,
  type HostAgentProcessExceptionResponse,
  type HostAgentProcessExitedResponse,
  type HostAgentProcessReadyResponse,
  type HostAgentProcessSpawnedResponse,
  type HostCuaOperationStateResponse,
  type HostMcpTelemetryResponse,
  type HostSessionCreateTelemetryResponse,
  type TaskRealtimeHostDeliveryKind,
  formatZCodeHostProcessName,
  HostMessageTypes,
  HostResponseTypes,
  hostResponseMessageSchema,
  InternalChannels,
  LAUNCH_MARKS_QUERY_KEY,
  RUNTIME_ZCODE_DEBUG,
  serializeLaunchMarks,
  type RemoteTarget,
  type WorkspacePurpose,
  ZCODE_DESKTOP_CONTEXT_PROMPT_ENABLED_ENV,
} from "@zcode/shared";
import { getMainLaunchPartialMarks } from "./desktopLaunchMarks.js";
import { BroadcastHub } from "./broadcastHub.js";
import type { TaskRealtimeBus } from "./taskRealtimeBus.js";
import { createHostLogRelay } from "./hostLogRelay.js";
import {
  registerHostAgentProcess,
  registerHostProcess,
  unregisterHostAgentProcess,
  unregisterHostProcess,
} from "./resourceManagerWindow.js";
import { resolveHostResourceUsageResult } from "./resourceManagerHostSampling.js";
import {
  buildHostProcessEnv,
  hostModulePath,
  resolveBundledGlmBinaryPath,
} from "./desktopRuntimeEnv.js";
import { ingestHostNetworkObservations } from "./desktopNetworkTelemetry.js";
import { ingestCliResourceSample } from "./processResourceCliSource.js";
import { ingestHostSelfResourceSample } from "./processResourceSelfHeapSource.js";
import { createFeedbackLogArchiveFromExportLogs } from "./exportLogs.js";
import { buildHostE2ECoverageEnv } from "./e2eCoverage.js";

export interface WindowBootstrapOptions {
  restoreSession?: boolean;
  supportsSettings?: boolean;
  initialWorkspacePath?: string;
  initialWorkspacePurpose?: WorkspacePurpose;
  unavailableWorkspacePath?: string;
  windowKind?: "main" | "update-status";
  locale?: string;
}

export interface HostInitMessage {
  type: typeof HostMessageTypes.InitLocal;
  hostId?: string;
  databaseStartupId?: string;
  deliveryKind?: TaskRealtimeHostDeliveryKind;
  deviceMid?: string;
  feedbackApiBase?: string;
  workspacePath?: string;
  workspaceIdentity?: string;
  agentWarmupTargets?: Array<{
    workspacePath: string;
    workspaceIdentity?: string;
  }>;
  agentSpawnFallbackCwd?: string;
  /** Main Ã¨Â§Â£Ã¦Å¾ÂÃ¥ÂÅ½Ã§Å¡â€ž ZCode Built-in Provider Config Ã¨Â·Â¯Ã¥Â¾â€žÃ¯Â¼â€ºHost/Services Ã¤Â¸ÂÃ¦â€žÅ¸Ã§Å¸Â¥ Electron Ã¥Â®â€°Ã¨Â£â€¦Ã¥Â¸Æ’Ã¥Â±â‚¬Ã£â‚¬â€š */
  zcodeBuiltinProviderConfigFilePath: string;
  /** Main Ã¦ÂÂÃ¥â€°ÂÃ¥Â¼â€šÃ¦Â­Â¥Ã©â€¡â€¡Ã©â€ºâ€ Ã¥Â¹Â¶Ã¨Â¿â€¡Ã¦Â»Â¤Ã§Å¡â€žÃ¦Å“Â¬Ã¦Å“Âº runtime Ã§Å½Â¯Ã¥Â¢Æ’Ã¯Â¼â€ºÃ¥ÂÂªÃ¥â€¦ÂÃ¨Â®Â¸Ã¤Â¼Â Ã§Â»â„¢ InitLocalÃ£â‚¬â€š */
  runtimeProcessEnvPatch?: Record<string, string>;
}

interface SpawnHostProcessOptions {
  internalChannel?: typeof InternalChannels.ServicePort | typeof InternalChannels.ScopedServicePort;
  internalPayload?: unknown;
  registerBroadcast?: boolean;
  taskRealtime?: {
    workspaceKeys: Iterable<string>;
    deliveryKind?: TaskRealtimeHostDeliveryKind;
    onHostId?: (hostId: string) => void;
  };
  onPortReady?: (port: MessagePortMain) => void;
  /** Ã¥â€¦Â±Ã¤ÂºÂ« SSH/WSL Host Ã¥Ë†ÂÃ¥Â§â€¹Ã¥Å’â€“Ã¦â€”Â¶Ã¤Â¸ÂÃ¥Ë†â€ºÃ¥Â»ÂºÃ§â€°Â¹Ã¦Â®Å Ã§Å¡â€žÃ©Â¦â€“Ã¤Â¸Âª workspace RPC portÃ£â‚¬â€š */
  attachInitialServicePort?: boolean;
}

const exitedHostProcesses = new WeakSet<ElectronUtilityProcess>();
const disposingHostProcesses = new Set<ElectronUtilityProcess>();

export function listDisposingHostProcesses(): ElectronUtilityProcess[] {
  return Array.from(disposingHostProcesses);
}

export function loadWindow(
  win: BrowserWindow,
  page: "index" | "login" = "index",
  bootstrap?: WindowBootstrapOptions,
): Promise<void> {
  const query = Object.fromEntries(
    Object.entries({
      restoreSession:
        bootstrap?.restoreSession == null ? undefined : String(bootstrap.restoreSession),
      supportsSettings:
        bootstrap?.supportsSettings == null ? undefined : String(bootstrap.supportsSettings),
      initialWorkspacePath: bootstrap?.initialWorkspacePath,
      initialWorkspacePurpose: bootstrap?.initialWorkspacePurpose,
      unavailableWorkspacePath: bootstrap?.unavailableWorkspacePath,
      windowKind: bootstrap?.windowKind,
      locale: bootstrap?.locale,
    }).filter((entry): entry is [string, string] => entry[1] != null),
  );

  if (page === "index") {
    const partial = getMainLaunchPartialMarks();
    query[LAUNCH_MARKS_QUERY_KEY] = serializeLaunchMarks({
      ...partial,
      loadUrl: Date.now(), // T3
    });
  }

  // Ã§â€Å¸Ã¤ÂºÂ§Ã¥Å’â€¦Ã¤Â¸ÂÃ¨Æ’Â½Ã¤Â¿Â¡Ã¤Â»Â»Ã§Â»Â§Ã¦â€°Â¿Ã§Å½Â¯Ã¥Â¢Æ’Ã¤Â¸Â­Ã§Å¡â€žÃ¥Â¼â‚¬Ã¥Ââ€˜Ã¦Å“ÂÃ¥Å Â¡Ã¥â„¢Â¨Ã¥Å“Â°Ã¥Ââ‚¬Ã¯Â¼Å’Ã¥ÂÂ¦Ã¥Ë†â„¢Ã¤Â¼Å¡Ã¨Â¢Â«Ã¦Å“Â¬Ã¦Å“ÂºÃ¥Â¼â‚¬Ã¥Ââ€˜Ã¤Â¼Å¡Ã¨Â¯ÂÃ¥Å Â«Ã¦Å’ÂÃ¤Â¸ÂºÃ§Â©ÂºÃ§â„¢Â½Ã©Â¡ÂµÃ£â‚¬â€š
  if (!app.isPackaged && process.env["ELECTRON_RENDERER_URL"]) {
    const base = process.env["ELECTRON_RENDERER_URL"];
    const url = new URL(page === "login" ? `${base}/login.html` : base);
    for (const [key, value] of Object.entries(query)) {
      url.searchParams.set(key, value);
    }
    return win.loadURL(url.toString());
  } else {
    return win.loadFile(join(import.meta.dirname, `../renderer/${page}.html`), {
      query,
    });
  }
}

export function spawnHostProcess(
  win: BrowserWindow,
  label: string,
  initMessage: HostInitMessage,
  dependencies: {
    hostProcessLocalEnv: Record<string, string>;
    /** Main Ã¨Â¿â€ºÃ§Â¨â€¹Ã¥Â·Â²Ã¥Â®Å’Ã¦Ë†ÂÃ¦Å“ÂÃ¥Å Â¡Ã§Â«Â¯Ã§ÂÂ°Ã¥ÂºÂ¦Ã¨Â£ÂÃ¥â€ Â³Ã¯Â¼â€ºHost Ã¥ÂÂªÃ¦Â¶Ë†Ã¨Â´Â¹Ã¨Â¿â„¢Ã¤Â¸ÂªÃ¥Â¿Â«Ã§â€¦Â§Ã¯Â¼Å’Ã¤Â¸ÂÃ¨â€¡ÂªÃ¨Â¡Å’Ã¨Â¯Â·Ã¦Â±â€šÃ¦Ë†â€“Ã¥Ë†â€ Ã¦Â¡Â¶Ã£â‚¬â€š */
    desktopContextPromptEnabled?: () => boolean;
    logger: {
      info: (...args: unknown[]) => void;
      warn: (...args: unknown[]) => void;
    };
    broadcastHub: BroadcastHub;
    taskRealtimeBus?: TaskRealtimeBus;
    windowHostProcessMap: Map<number, ElectronUtilityProcess>;
    hostRunningTaskCountMap: Map<ElectronUtilityProcess, number>;
    onWorkspaceRunningTaskCountChanged?: (
      child: ElectronUtilityProcess,
      event: {
        workspacePath: string;
        workspaceIdentity?: string;
        runningTaskCount: number;
      },
    ) => void;
    onAgentProcessExited?: (event: HostAgentProcessExitedResponse) => void;
    onAgentProcessError?: (event: HostAgentProcessErrorResponse) => void;
    onAgentProcessException?: (event: HostAgentProcessExceptionResponse) => void;
    onAgentProcessReady?: (event: HostAgentProcessReadyResponse) => void;
    onAgentProcessSpawned?: (event: HostAgentProcessSpawnedResponse) => void;
    onMcpTelemetry?: (event: HostMcpTelemetryResponse) => void;
    onSessionCreateTelemetry?: (event: HostSessionCreateTelemetryResponse) => void;
    onCuaOperationStateChanged?: (
      source: ElectronUtilityProcess,
      event: HostCuaOperationStateResponse,
    ) => void;
    onCuaOperationStateSourceExited?: (source: ElectronUtilityProcess) => void;
    /** host Ã¢â€ â€™ mainÃ¯Â¼Å¡Ã¥Â®Å¡Ã¦â€”Â¶Ã¤Â»Â»Ã¥Å Â¡Ã¦Â´Â¾Ã¥Ââ€˜Ã§Â»â€œÃ¦Å¾Å“Ã¯Â¼Å’Ã¨Â½Â¬Ã¤ÂºÂ¤Ã§Â»â„¢ cron scheduler Ã§Â»â€œÃ§Â®â€”Ã¨Â°Æ’Ã¥ÂºÂ¦Ã§Å Â¶Ã¦â‚¬ÂÃ¦Å“ÂºÃ£â‚¬â€š */
    onCronRunResult?: (result: {
      runId: string;
      ok: boolean;
      taskId?: string;
      sessionId?: string;
      error?: string;
      failureKind?: "transient" | "permanent";
    }) => void;
    /** host Ã¢â€ â€™ mainÃ¯Â¼Å¡Ã©â€”Â²Ã¦â€”Â¶Ã¤Â»Â»Ã¥Å Â¡Ã¦Â´Â¾Ã¥Ââ€˜Ã§Â»â€œÃ¦Å¾Å“Ã¯Â¼Å’Ã¨Â½Â¬Ã¤ÂºÂ¤Ã§Â»â„¢ scheduler Ã§Â»â€œÃ§Â®â€”Ã¯Â¼Ë†Ã¤Â¸Å½ cron Ã§â€¹Â¬Ã§Â«â€¹Ã¯Â¼â€°Ã£â‚¬â€š */
    onOffPeakRunResult?: (result: {
      offPeakTaskId: string;
      ok: boolean;
      conversationId?: string;
      sessionId?: string;
      error?: string;
      failureKind?: "transient" | "permanent";
    }) => void;
    /** host Ã¤Â¸Â­ manual run Ã¨ÂÂ½Ã¥Âºâ€œÃ¥ÂÅ½Ã¨Â¯Â·Ã¦Â±â€š main Ã§Â«â€¹Ã¥ÂÂ³Ã¥â€Â¤Ã©â€ â€™ schedulerÃ£â‚¬â€š */
    onCronSchedulerWakeRequested?: (automationId: string) => void;
    /** host Ã¤Â¸Â­Ã©â€”Â²Ã¦â€”Â¶Ã¤Â»Â»Ã¥Å Â¡Ã§Â¿Â» schedulable Ã¥ÂÅ½Ã¨Â¯Â·Ã¦Â±â€š main Ã§Â«â€¹Ã¥ÂÂ³Ã¥â€Â¤Ã©â€ â€™ schedulerÃ£â‚¬â€š */
    onOffPeakSchedulerWakeRequested?: (offPeakTaskId?: string) => void;
    // browser-useÃ¯Â¼Å¡main Ã§â€Â¨ WebContentsView+CDP Ã¦â€°Â§Ã¨Â¡Å’Ã¤Â¸â‚¬Ã¦ÂÂ¡Ã¥â€˜Â½Ã¤Â»Â¤Ã£â‚¬â€šÃ¥Â®Å¾Ã§Å½Â°Ã§â€Â±Ã¥Â®Â¿Ã¤Â¸Â»Ã¦Â³Â¨Ã¥â€¦Â¥Ã¯Â¼â€ºÃ§Â¼ÂºÃ§Å“ÂÃ¥Ë†â„¢ backend_unavailableÃ£â‚¬â€š
    handleBrowserExecuteRequest?: (params: {
      win: BrowserWindow;
      requestId: string;
      browserId?: string;
      browserGeneration?: number;
      sessionId: string;
      turnId?: string;
      workspaceKey?: string;
      workspacePath?: string;
      workspaceIdentity?: string;
      remoteSessionId?: string;
      clientMode?: "desktop-continuous" | "web-remote-replayable";
      sessionContext?: "live" | "cached";
      command: unknown;
    }) => Promise<{ ok: boolean; [k: string]: unknown }>;
    /** Host Ã¥Â·Â²Ã¥Â®Å’Ã¦Ë†ÂÃ©â„¢â€žÃ¤Â»Â¶Ã¦Å½Ë†Ã¦ÂÆ’Ã¥ÂÅ½Ã¯Â¼Å’Ã§â€Â± Main Ã¥Â°â€ Ã¦Å“Â¬Ã¥Å“Â°Ã¨Â§â€ Ã©Â¢â€˜ realpath Ã¥Å Â Ã¥â€¦Â¥Ã§Â²Â¾Ã§Â¡Â®Ã¥ÂÂÃ¨Â®Â®Ã¦Å½Ë†Ã¦ÂÆ’Ã©â€ºâ€ Ã¥ÂË†Ã£â‚¬â€š */
    authorizeLocalMediaPreviewPath?: (path: string) => Promise<string>;
  },
  options?: SpawnHostProcessOptions,
): ElectronUtilityProcess {
  const hostId = randomUUID();
  const glmBinaryPath = resolveBundledGlmBinaryPath();
  const execArgv = [
    ...(RUNTIME_ZCODE_DEBUG ? [`--inspect-brk=${RUNTIME_ZCODE_DEBUG}`] : []),
    "--no-warnings",
  ];
  // Cutover (spec §6): the Rust channel bridge
  // (`host/rustChannelBridge.js`, MessagePort ↔ WS byte bridge over a Rust
  // `zcode-server`) is the default window host. The TS host is kept only as an
  // explicit diagnostic fallback when the Rust binary is missing or
  // `ZCODE_NATIVE_HOST=0`.
  const rustServerPath = isRustHostEnabled() ? resolveRustServerPath() : undefined;
  const rustBridgePath = join(dirname(hostModulePath), "rustChannelBridge.js");
  const useRustBridge = Boolean(rustServerPath && existsSync(rustBridgePath));
  const forkPath = useRustBridge ? rustBridgePath : hostModulePath;
  if (isRustHostEnabled()) {
    dependencies.logger.info(
      useRustBridge
        ? `[spawnHostProcess] Rust host selected for (${label}), binary=${rustServerPath}, bridge=${forkPath}`
        : `[spawnHostProcess] Rust host is the default but was not found (server=${rustServerPath ?? "<missing>"}, bridge=${rustBridgePath}); falling back to the TS host. Build native zcode-server or set ZCODE_NATIVE_HOST=0 to silence this.`,
    );
  }
  const child = electronUtilityProcess.fork(forkPath, [], {
    serviceName: formatZCodeHostProcessName(label),
    execArgv,
    env: {
      ...buildHostProcessEnv(dependencies.hostProcessLocalEnv),
      ...buildHostE2ECoverageEnv(),
      ZCODE_PROCESS_LABEL: label,
      ...(rustServerPath ? { ZCODE_RUST_SERVER_PATH: rustServerPath } : {}),
      // macOS-only: the Computer Use Helper launcher runs inside this forked host utilityProcess, whose
      // code-signing identity is a nested Electron helper (NOT dev.zcode.app). Publish THIS (main
      // Electron) process's pid Ã¢â‚¬â€ which IS dev.zcode.app Ã¢â‚¬â€ so helperLauncher passes it as
      // `--launcher-pid` and the Helper's signature/peer verification succeeds instead of
      // health-timing out. Env-name mirror of services' LAUNCHER_PID_ENV. Not set on
      // Windows/Linux (CUA is macOS-only; nothing reads it there) to keep the host env pristine.
      ...(process.platform === "darwin" ? { ZCODE_CUA_LAUNCHER_PID: String(process.pid) } : {}),
      ...(dependencies.desktopContextPromptEnabled
        ? {
            [ZCODE_DESKTOP_CONTEXT_PROMPT_ENABLED_ENV]: dependencies.desktopContextPromptEnabled()
              ? "1"
              : "0",
          }
        : {}),
    },
  });

  dependencies.logger.info(
    `[spawnHostProcess] forked host process for (${label}), pid=${child.pid}`,
  );
  dependencies.logger.info(`[spawnHostProcess] host module path: ${hostModulePath}`);
  dependencies.logger.info(`[spawnHostProcess] glm binary path: ${glmBinaryPath ?? "<not found>"}`);
  dependencies.logger.info(
    `[spawnHostProcess] BIGMODEL_OAUTH_APP_SECRET source: ${process.env.BIGMODEL_OAUTH_APP_SECRET ? "process" : dependencies.hostProcessLocalEnv.BIGMODEL_OAUTH_APP_SECRET ? "dotenv" : "fallback"}`,
  );

  // Ã¨Â¿Å“Ã§Â¨â€¹Ã¨Â¿Å¾Ã¦Å½Â¥Ã¤Â¸Å½Ã¦Å“Â¬Ã¥Å“Â°Ã¦Å“ÂÃ¥Å Â¡Ã¥â€¦Â±Ã¤ÂºÂ« window HostÃ¯Â¼Å’Ã¨Â¿â€ºÃ§Â¨â€¹Ã§ÂºÂ§ stdout Ã¦Â²Â¡Ã¦Å“â€°Ã¨Â¯Â·Ã¦Â±â€šÃ¨ÂºÂ«Ã¤Â»Â½Ã£â‚¬â€š
  // Ã¨Â¿Å¾Ã¦Å½Â¥Ã¨Â¿â€ºÃ¥ÂºÂ¦Ã¦â€Â¹Ã§â€Â± HostResponseTypes.RemoteWorkspaceConnectionLog Ã¦Å’â€° requestId Ã¤Â¸Å Ã¦Å Â¥Ã£â‚¬â€š
  const hostLogRelay = createHostLogRelay(
    label,
    dependencies.logger as Parameters<typeof createHostLogRelay>[1],
  );

  child.stderr?.on("data", (data: Buffer) => {
    hostLogRelay.onStderr(data.toString());
  });
  child.stdout?.on("data", (data: Buffer) => {
    hostLogRelay.onStdout(data.toString());
  });

  const databaseStartupRelay = bindDatabaseStartupRelay(win, child, hostId);
  child.on("message", (message: unknown) => {
    const result = hostResponseMessageSchema.safeParse(message);
    if (!result.success) {
      return;
    }

    if (result.data.type === HostResponseTypes.DatabaseStartupState) {
      databaseStartupRelay.receive(result.data.state);
      return;
    }

    if (result.data.type === HostResponseTypes.Log) {
      hostLogRelay.onStructuredLog(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.NetworkTelemetryBatch) {
      ingestHostNetworkObservations(result.data.observations);
      return;
    }

    // CLI Ã¨â€¡ÂªÃ©â€¡â€¡Ã§Å¡â€ž 60 Ã§Â§â€™Ã¦Â Â·Ã¦Å“Â¬Ã¯Â¼Å¡Ã¦Å’â€° services Ã¦â€°â€œÃ§Å¡â€ž lane Ã¥Â½â€™Ã¥â€¦Â¥ cli_chat / cli_aux Ã¨Â§â€™Ã¨â€°Â²Ã£â‚¬â€š
    if (result.data.type === HostResponseTypes.AgentResourceSample) {
      ingestCliResourceSample(
        result.data.sample,
        result.data.runtimeSurface,
        result.data.environmentKey,
      );
      return;
    }

    // Host Ã¨â€¡ÂªÃ©â€¡â€¡Ã§Å¡â€ž 60 Ã§Â§â€™Ã¦Â Â·Ã¦Å“Â¬Ã¯Â¼Å¡main Ã¥ÂÂªÃ¥Ââ€“ heap Ã¤Â½Å“ host Ã¨Â§â€™Ã¨â€°Â²Ã¤Âºâ€¹Ã¤Â»Â¶Ã§Å¡â€ž heap Ã§Â»Â´Ã¥ÂºÂ¦Ã£â‚¬â€š
    if (result.data.type === HostResponseTypes.HostResourceSample) {
      ingestHostSelfResourceSample(result.data.sample);
      return;
    }

    if (result.data.type === HostResponseTypes.ResourceUsageSnapshotResult) {
      resolveHostResourceUsageResult(label, result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.ToolExecResource) {
      ingestToolExecResource(result.data.sample, result.data.runtimeSurface);
      return;
    }

    if (result.data.type === HostResponseTypes.McpResourceSamples) {
      ingestMcpResourceSamples(
        result.data.samples,
        result.data.runtimeSurface,
        result.data.environmentKey,
      );
      return;
    }

    if (result.data.type === HostResponseTypes.McpTelemetry) {
      dependencies.onMcpTelemetry?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.SessionCreateTelemetry) {
      dependencies.onSessionCreateTelemetry?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.LocalMediaPreviewPathAuthorizeRequest) {
      const request = result.data;
      const authorize = dependencies.authorizeLocalMediaPreviewPath;
      if (!authorize) {
        child.postMessage({
          type: HostMessageTypes.LocalMediaPreviewPathAuthorizeResult,
          requestId: request.requestId,
          ok: false,
          error: "Local media preview path authorization is unavailable.",
        });
        return;
      }
      void authorize(request.path)
        .then((path) => {
          child.postMessage({
            type: HostMessageTypes.LocalMediaPreviewPathAuthorizeResult,
            requestId: request.requestId,
            ok: true,
            path,
          });
        })
        .catch((error) => {
          child.postMessage({
            type: HostMessageTypes.LocalMediaPreviewPathAuthorizeResult,
            requestId: request.requestId,
            ok: false,
            error: error instanceof Error ? error.message : String(error),
          });
        });
      return;
    }

    if (result.data.type === HostResponseTypes.CuaOperationState) {
      // Main Ã¥ÂÂªÃ¦Å â€¢Ã¥Â½Â± Host Ã¥Â·Â²Ã§Â»ÂÃ¥Ë†Â¤Ã¥Â®Å¡Ã§Å¡â€ž turn Ã§Å Â¶Ã¦â‚¬ÂÃ¯Â¼Å’Ã¤Â¸ÂÃ¥Å“Â¨Ã¨Â¿â„¢Ã©â€¡Å’Ã©â€¡ÂÃ¥Â¤ÂÃ¨Â§Â£Ã¦Å¾Â session/tool Ã¤Â¸Å¡Ã¥Å Â¡Ã¤Âºâ€¹Ã¤Â»Â¶Ã£â‚¬â€š
      dependencies.onCuaOperationStateChanged?.(child, result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.FeedbackLogArchiveRequest) {
      const request = result.data;
      void createFeedbackLogArchiveFromExportLogs(request.sourceDir)
        .then((archive) => {
          child.postMessage({
            type: HostMessageTypes.FeedbackLogArchiveResult,
            requestId: request.requestId,
            ok: true,
            path: archive.path,
            size: archive.size,
          });
        })
        .catch((error) => {
          child.postMessage({
            type: HostMessageTypes.FeedbackLogArchiveResult,
            requestId: request.requestId,
            ok: false,
            error: error instanceof Error ? error.message : String(error),
          });
        });
      return;
    }

    if (result.data.type === HostResponseTypes.BrowserExecuteRequest) {
      // browser-useÃ¯Â¼Å¡main Ã§â€Â¨ WebContentsView+CDP Ã¦â€°Â§Ã¨Â¡Å’Ã¥â€˜Â½Ã¤Â»Â¤Ã¯Â¼Ë†handleBrowserExecuteRequestÃ¯Â¼â€°Ã£â‚¬â€š
      // Ã§Â¼ÂºÃ§Å“ÂÃ¥Â®Å¾Ã§Å½Â°Ã¦â€”Â¶Ã¨Â¿â€Ã¥â€ºÅ¾ backend_unavailableÃ¯Â¼Å’Ã¤Â¿ÂÃ¨Â¯ÂÃ©â‚¬Å¡Ã©Ââ€œÃ¦â€°â€œÃ©â‚¬Å¡Ã¤Â½â€ Ã¤Â¸ÂÃ©ËœÂ»Ã¥Â¡Å¾Ã£â‚¬â€š
      const requestId = result.data.requestId;
      const handler = dependencies.handleBrowserExecuteRequest;
      const fallback = {
        ok: false as const,
        error: {
          code: "backend_unavailable",
          message: "browser executor not ready",
        },
        elapsedMs: 0,
      };
      void (
        handler
          ? handler({
              win,
              requestId,
              browserId: result.data.browserId,
              browserGeneration: result.data.browserGeneration,
              sessionId: result.data.sessionId,
              turnId: result.data.turnId,
              workspaceKey: result.data.workspaceKey,
              workspacePath: result.data.workspacePath,
              workspaceIdentity: result.data.workspaceIdentity,
              remoteSessionId: result.data.remoteSessionId,
              clientMode: result.data.clientMode,
              sessionContext: result.data.sessionContext,
              command: result.data.command,
            }).catch((error: unknown) => ({
              ok: false as const,
              error: {
                code: "execution_error",
                message: error instanceof Error ? error.message : String(error),
              },
              elapsedMs: 0,
            }))
          : Promise.resolve(fallback)
      ).then((commandResult) => {
        child.postMessage({
          type: HostMessageTypes.BrowserExecuteResult,
          requestId,
          result: commandResult,
        });
      });
      return;
    }

    if (result.data.type === HostResponseTypes.AgentProcessSpawned) {
      registerHostAgentProcess(label, {
        pid: result.data.pid,
        provider: result.data.provider,
        workspacePath: result.data.workspacePath,
        command: result.data.command,
        args: result.data.args,
        startedAt: result.data.startedAt,
      });
      dependencies.onAgentProcessSpawned?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.AgentProcessReady) {
      dependencies.onAgentProcessReady?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.AgentProcessExited) {
      unregisterHostAgentProcess(label, result.data.pid);
      dependencies.onAgentProcessExited?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.AgentProcessError) {
      dependencies.onAgentProcessError?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.AgentProcessException) {
      dependencies.onAgentProcessException?.(result.data);
      return;
    }

    if (result.data.type === HostResponseTypes.CronRunResult) {
      dependencies.onCronRunResult?.({
        runId: result.data.runId,
        ok: result.data.ok,
        taskId: result.data.taskId,
        sessionId: result.data.sessionId,
        error: result.data.error,
        failureKind: result.data.failureKind,
      });
      return;
    }

    if (result.data.type === HostResponseTypes.OffPeakRunResult) {
      dependencies.onOffPeakRunResult?.({
        offPeakTaskId: result.data.offPeakTaskId,
        ok: result.data.ok,
        conversationId: result.data.conversationId,
        sessionId: result.data.sessionId,
        error: result.data.error,
        failureKind: result.data.failureKind,
      });
      return;
    }

    if (result.data.type === HostResponseTypes.CronSchedulerWakeRequest) {
      dependencies.onCronSchedulerWakeRequested?.(result.data.automationId);
      return;
    }

    if (result.data.type === HostResponseTypes.OffPeakSchedulerWakeRequest) {
      dependencies.onOffPeakSchedulerWakeRequested?.(result.data.offPeakTaskId);
      return;
    }

    if (result.data.type === HostResponseTypes.AgentRunningTaskCountChanged) {
      if (result.data.runningTaskCount > 0) {
        dependencies.hostRunningTaskCountMap.set(child, result.data.runningTaskCount);
      } else {
        dependencies.hostRunningTaskCountMap.delete(child);
      }
      dependencies.logger.info(
        `[app-quit] host running agent sessions updated (${label}) count=${result.data.runningTaskCount}`,
      );
      return;
    }

    if (result.data.type === HostResponseTypes.WorkspaceRunningTaskCountChanged) {
      dependencies.onWorkspaceRunningTaskCountChanged?.(child, {
        workspacePath: result.data.workspacePath,
        workspaceIdentity: result.data.workspaceIdentity,
        runningTaskCount: result.data.runningTaskCount,
      });
      return;
    }
  });

  const shouldAttachRealtimeHost = options?.taskRealtime != null;
  const hostInitMessage: HostInitMessage = shouldAttachRealtimeHost
    ? {
        ...initMessage,
        databaseStartupId: databaseStartupRelay.startupId,
        hostId,
        deliveryKind: options?.taskRealtime?.deliveryKind,
      }
    : { ...initMessage, databaseStartupId: databaseStartupRelay.startupId };

  if (options?.attachInitialServicePort === false) {
    child.postMessage(hostInitMessage);
  } else {
    const { port1, port2 } = new MessageChannelMain();
    child.postMessage(hostInitMessage, [port2]);

    if (options?.onPortReady) {
      options.onPortReady(port1);
    } else {
      win.webContents.postMessage(
        options?.internalChannel ?? InternalChannels.ServicePort,
        options?.internalChannel === InternalChannels.ScopedServicePort
          ? (options.internalPayload ?? null)
          : { databaseStartupId: databaseStartupRelay.startupId },
        [port1],
      );
    }
  }

  const windowId = win.webContents.id;
  const shouldRegisterBroadcast = options?.registerBroadcast ?? true;
  if (shouldRegisterBroadcast) {
    dependencies.broadcastHub.register(windowId, child);
  }

  if (shouldAttachRealtimeHost && dependencies.taskRealtimeBus && options?.taskRealtime) {
    dependencies.taskRealtimeBus.registerHost({
      hostId,
      windowId: win.id,
      child,
      workspaceKeys: options.taskRealtime.workspaceKeys,
      deliveryKind: options.taskRealtime.deliveryKind,
    });
    options.taskRealtime.onHostId?.(hostId);
  }

  registerHostProcess(label, child);

  child.on("exit", (code) => {
    exitedHostProcesses.add(child);
    // Host exit Ã¦ËœÂ¯ fail-hidden Ã¦ÂÆ’Ã¥Â¨ÂÃ¨Â¾Â¹Ã§â€¢Å’Ã¯Â¼â€ºÃ¤Â¸ÂÃ¨Æ’Â½Ã¤Â¾ÂÃ¨Âµâ€“Ã¥ÂÂ³Ã¥Â°â€ Ã©â‚¬â‚¬Ã¥â€¡ÂºÃ§Å¡â€ž Host Ã¥â€ ÂÃ¨Â¡Â¥Ã¥Ââ€˜ inactiveÃ£â‚¬â€š
    dependencies.onCuaOperationStateSourceExited?.(child);
    hostLogRelay.flushRawLogs();
    dependencies.logger.info(`[spawnHostProcess] host process (${label}) exited with code ${code}`);
    dependencies.hostRunningTaskCountMap.delete(child);
    if (shouldRegisterBroadcast) {
      dependencies.broadcastHub.unregister(windowId);
    }
    unregisterHostProcess(label);
    for (const [wcId, process] of dependencies.windowHostProcessMap) {
      if (process === child) {
        dependencies.windowHostProcessMap.delete(wcId);
        break;
      }
    }
  });

  return child;
}

export function disposeHostProcess(
  child: ElectronUtilityProcess,
  label: string,
  disposingHostProcessTimers: WeakMap<ElectronUtilityProcess, ReturnType<typeof setTimeout>>,
  logger: {
    info: (...args: unknown[]) => void;
    warn: (...args: unknown[]) => void;
  },
  forceKillDelayMs = 300,
) {
  if (disposingHostProcessTimers.has(child)) {
    return;
  }
  disposingHostProcesses.add(child);

  logger.info(
    `[disposeHostProcess] disposing host process (${label}), pid=${child.pid ?? "unknown"}`,
  );

  try {
    child.postMessage({ type: HostMessageTypes.Dispose });
  } catch (error) {
    logger.warn(`[disposeHostProcess] failed to post dispose to (${label}):`, error);
  }

  // host Ã¦â€Â¶Ã¥Ë†Â° Dispose Ã¥ÂÅ½Ã©Å“â‚¬Ã¨Â¦ÂÃ§Â­â€°Ã¥Â¾â€¦ agent Ã¨Â¿â€ºÃ§Â¨â€¹Ã¦Â â€˜Ã§Å¡â€ž SIGTERM/SIGKILL Ã¥â€¦Å“Ã¥Âºâ€¢Ã¥Â®Å’Ã¦Ë†ÂÃ£â‚¬â€š
  // Ã¥Â¦â€šÃ¦Å¾Å“ main Ã¤Â»ÂÃ¦Å’â€° 150/300ms Ã¥Â¼ÂºÃ¦Ââ‚¬ hostÃ¯Â¼Å’host Ã¤Â¼Å¡Ã¥â€¦Ë†Ã©â‚¬â‚¬Ã¥â€¡ÂºÃ¯Â¼Å’zcode-cli/app-server Ã¥Â­ÂÃ¨Â¿â€ºÃ§Â¨â€¹Ã¥Â°Â±Ã¥ÂÂ¯Ã¨Æ’Â½Ã¨Â¢Â« init Ã¦Å½Â¥Ã§Â®Â¡Ã¦Ë†ÂÃ¥Â­Â¤Ã¥â€žÂ¿Ã£â‚¬â€š
  const effectiveForceKillDelayMs = Math.max(forceKillDelayMs, 3_500);
  const killTimer = setTimeout(() => {
    disposingHostProcessTimers.delete(child);
    try {
      child.kill();
    } catch (error) {
      logger.warn(`[disposeHostProcess] failed to kill host process (${label}):`, error);
    }
  }, effectiveForceKillDelayMs);

  disposingHostProcessTimers.set(child, killTimer);
  child.once("exit", () => {
    exitedHostProcesses.add(child);
    disposingHostProcesses.delete(child);
    clearTimeout(killTimer);
    disposingHostProcessTimers.delete(child);
  });
}
export function disposeHostProcessAndWait(
  child: ElectronUtilityProcess,
  label: string,
  disposingHostProcessTimers: WeakMap<ElectronUtilityProcess, ReturnType<typeof setTimeout>>,
  logger: {
    info: (...args: unknown[]) => void;
    warn: (...args: unknown[]) => void;
  },
  options: {
    forceKillDelayMs?: number;
    waitTimeoutMs?: number;
  } = {},
): Promise<void> {
  // Electron UtilityProcess Ã¤Â¸ÂÃ¦ËœÂ¯ Node ChildProcessÃ¯Â¼Å’Ã¦Â²Â¡Ã¦Å“â€° exitCode Ã¥Â­â€”Ã¦Â®ÂµÃ£â‚¬â€š
  // Ã¥ÂÂ³Ã©â€Â® Dock Ã©â‚¬â‚¬Ã¥â€¡ÂºÃ¤Â¼Å¡Ã¨ÂµÂ° before-quit -> disposeHostProcessAndWaitÃ¯Â¼â€ºÃ¦â€”Â§Ã¥Ë†Â¤Ã¦â€“Â­Ã¦Å Å Ã¨Â¿ÂÃ¨Â¡Å’Ã¤Â¸Â­Ã§Å¡â€ž host
  // Ã§Å¡â€ž undefined exitCode Ã¥Â½â€œÃ¦Ë†ÂÃ¢â‚¬Å“Ã¥Â·Â²Ã©â‚¬â‚¬Ã¥â€¡ÂºÃ¢â‚¬ÂÃ£â‚¬â€šÃ¨Â¿â„¢Ã©â€¡Å’Ã¦â€Â¹Ã¤Â¸ÂºÃ¨Â®Â°Ã¥Â½â€¢ exit Ã¤Âºâ€¹Ã¤Â»Â¶Ã¯Â¼Å’Ã©ÂÂ¿Ã¥â€¦ÂÃ§Â¬Â¬Ã¤Â¸â‚¬Ã¦Â¬Â¡Ã©â‚¬â‚¬Ã¥â€¡ÂºÃ¦Â¼ÂÃ¥Ââ€˜ DisposeÃ£â‚¬â€š
  if (exitedHostProcesses.has(child)) {
    return Promise.resolve();
  }

  const waitTimeoutMs = Math.max(options.waitTimeoutMs ?? 0, 0);

  return new Promise((resolve) => {
    let settled = false;
    let waitTimeout: ReturnType<typeof setTimeout> | null = null;

    const settle = () => {
      if (settled) {
        return;
      }
      settled = true;
      if (waitTimeout) {
        clearTimeout(waitTimeout);
        waitTimeout = null;
      }
      resolve();
    };

    child.once("exit", () => {
      exitedHostProcesses.add(child);
      settle();
    });

    if (waitTimeoutMs > 0) {
      waitTimeout = setTimeout(() => {
        logger.warn(
          `[disposeHostProcessAndWait] host process exit wait timed out (${label}), pid=${child.pid ?? "unknown"}`,
        );
        settle();
      }, waitTimeoutMs);
      waitTimeout.unref?.();
    }

    disposeHostProcess(child, label, disposingHostProcessTimers, logger, options.forceKillDelayMs);
  });
}
