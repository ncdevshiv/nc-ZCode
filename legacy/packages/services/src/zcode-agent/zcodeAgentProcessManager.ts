import { resolveZCodeAgentSpawnCwd } from "#src/zcode-agent/zcodeAgentSpawnCwd.js";
import type { ZCodeAgentStorageStartupSnapshot } from "#src/zcode-agent/zcodeAgent.js";
/* eslint-disable max-lines -- zcodeAgentProcessManager é›†ä¸­ç»´æŠ¤ agent å­è¿›ç¨‹å¯åŠ¨ã€å¤ç”¨ã€è¶…æ—¶å›žæ”¶å’Œ runtime identityï¼Œæ‹†åˆ†ä¼šæ‰©å¤§è¿›ç¨‹ç”Ÿå‘½å‘¨æœŸçŠ¶æ€åŒæ­¥é¢ */
import { spawn } from "node:child_process";
import type { ChildProcessWithoutNullStreams } from "node:child_process";
import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { Emitter } from "@zcode/rpc";
import {
  parseZCodeProcessDiagnostic,
  ZCODE_AGENT_LIFECYCLE_LOG_MARKER,
  ZCODE_PROCESS_DIAGNOSTIC_NAME_MAX_CHARS,
  ZCODE_PROCESS_DIAGNOSTIC_MESSAGE_MAX_CHARS,
  ZCODE_PROCESS_DIAGNOSTIC_STACK_MAX_CHARS,
} from "@zcode/shared/process-diagnostic";
import {
  ZCODE_AGENT_RUNTIME,
  ZCODE_AGENT_PROVIDER,
  ZCODE_RUNTIME_ENV_KEY,
  resolveWorkspaceKey,
  resolveZCodeRuntimeEnv,
  sanitizeZCodeRuntimeEnv,
} from "@zcode/shared";
import {
  findZCodeAgentRuntimeBinary,
  findZCodeAgentRuntimeNodeBundle,
} from "../runtime-tools/providerRuntimeResolver.js";
import { isEffectiveDevelopmentNodeEnv } from "#src/runtime-tools/nodeEnv.js";
import { createServiceLogger } from "#src/logger/serviceLogger.js";
import { ZCodeProtocolClient } from "./zcodeProtocolClient.js";
import { ZCodeStdioTransport } from "./zcodeStdioTransport.js";
import { readZCodeStdioTapDevState } from "./zcodeStdioTapDevConfig.js";
import type { ZCodeAgentPresentationSurface } from "./zcodeAgentPresentationSurface.js";
import { shouldSpawnInDetachedProcessGroup } from "../process/processTreeTerminator.js";
import type { RuntimeProcessLifecycleReporter } from "../process/runtimeProcessLifecycle.js";
import { buildAgentWorkspaceIdentityEnv } from "../runtime-tools/agentProxyEnv.js";

export interface ZCodeAgentCommand {
  /** æœ¬åœ°é…å¥— CLI bundle çš„å­˜å‚¨ä¸“ç”¨ Worker å…¥å£ï¼›è¿œç«¯/è‡ªå®šä¹‰å‘½ä»¤ä¸æŽ¨æ–­èƒ½åŠ›ã€‚ */
  storagePreparationEntry?: string;
  /** æœ¬æ¬¡éƒ¨ç½²çš„ Agent æ”¯æŒè¿ç§»å‰çš„å¯åŠ¨é€šçŸ¥ï¼›æ—§è‡ªå®šä¹‰å‘½ä»¤ä¿æŒåŽŸåè®®ã€‚ */
  supportsStorageStartup?: boolean;
  command: string;
  args?: string[];
  cwd?: string;
  env?: Record<string, string>;
}

export interface ZCodeAgentCommandResolverContext {
  presentationSurface?: ZCodeAgentPresentationSurface;
  workspacePath: string;
  workspaceIdentity?: string;
  workspaceKey: string;
}

export type ZCodeAgentCommandResolver = (
  context: ZCodeAgentCommandResolverContext,
) => Promise<ZCodeAgentCommand | null> | ZCodeAgentCommand | null;

export interface ZCodeAgentProcessManagerOptions {
  commandResolver?: ZCodeAgentCommandResolver;
  presentationSurface?: ZCodeAgentPresentationSurface;
  requestTimeoutMs?: number;
  processLifecycleReporter?: RuntimeProcessLifecycleReporter;
  /**
   * è¿›ç¨‹æ³³é“æ ‡è¯†ã€‚åŒä¸€ workspace çš„ä¸åŒæ³³é“å„èµ°ç‹¬ç«‹ manager å®žä¾‹ï¼›lane ä¼šå†™å…¥
   * runtimeIdentity ä¸Ž spawn/exit æ—¥å¿—ï¼Œä¾¿äºŽæŽ’éšœåŒºåˆ†ã€‚
   * ç¼ºçœä¸º chat ä¸»æ³³é“ï¼Œä¸è¿½åŠ ä»»ä½•æ ‡è®°ã€‚
   */
  lane?: string;
  /**
   * ç©ºé—²å›žæ”¶é˜ˆå€¼ï¼šè¿žæŽ¥ä¸Šæ²¡æœ‰è¯·æ±‚åœ¨é£žæŒç»­è¶…è¿‡è¯¥æ—¶é•¿ï¼Œå°±ä¸»åŠ¨å›žæ”¶æ•´æ£µè¿›ç¨‹æ ‘ï¼Œ
   * ä¸‹æ¬¡ getClient é€æ˜Žé‡æ–°æ‹‰èµ·ã€‚åªç»™ mcp-status è¿™ç±»â€œæŒ‰éœ€æŽ¢æµ‹ã€è¿›ç¨‹å†…æŒ‚ç€ MCP å­è¿›ç¨‹â€
   * çš„æŽ§åˆ¶é¢ lane ä½¿ç”¨ï¼›chat / plugin ç¼ºçœä¸å›žæ”¶ã€‚
   */
  idleTimeoutMs?: number;
  /**
   * ä»…å½“é»˜è®¤è¿›ç¨‹ cwd ç­‰äºŽç›®æ ‡ workspace ä¸”è¯¥ç›®å½•ä¸å¯ç”¨æ—¶ä½¿ç”¨ã€‚
   * ä¸šåŠ¡ workspacePath/workspaceKey ä¸éš cwd å…œåº•æ”¹å˜ã€‚
   */
  spawnFallbackCwd?: string;
  /**
   * æ¯æ¬¡ spawn agent å­è¿›ç¨‹å‰è§£æžçš„é¢å¤–çŽ¯å¢ƒå˜é‡ï¼ˆåœ¨ process.env ä¹‹åŽã€workspace å˜é‡ä¹‹å‰åˆå…¥ï¼‰ã€‚
   * ç”¨äºŽæŠŠè®¾ç½®é¡µçš„ä»£ç†ç­‰é…ç½®æ³¨å…¥å­è¿›ç¨‹ï¼›æŒ‰ spawn æ—¶è¯»å–ï¼Œå¤©ç„¶ã€Œä¸‹æ¬¡å¯åŠ¨ç”Ÿæ•ˆã€ã€‚
   *
   * context æºå¸¦æœ¬æ¬¡ spawn çš„ workspace æ ‡è¯†ä¸‰å…ƒç»„ï¼ˆworkspacePath/workspaceIdentity/workspaceKeyï¼‰ï¼Œ
   * è®© CUA broker å‡­æ®æ³¨å…¥èƒ½æŒ‰ workspace è®°å½• Helper admissionï¼ˆè§ services/node.ts çš„
   * cuaProductHelperWorkspaceRegistryï¼‰ã€‚Helper lifecycle ä¸å†å›žæ”¶æˆ–é‡å¯å·²æœ‰ Agentã€‚
   */
  resolveSpawnEnv?: (context: {
    workspacePath: string;
    workspaceIdentity?: string;
    workspaceKey: string;
  }) => Promise<Record<string, string>> | Record<string, string>;
  /**
   * å¯é€‰çš„å¤–éƒ¨ spawn admission hookã€‚CUA é»˜è®¤è£…é…ä¸å†æ³¨å…¥ Helper recovery gateï¼Œ
   * é¿å… Helper lifecycle é˜»å¡žæˆ–é—´æŽ¥é‡å¯ Agentï¼›ä¿ç•™è¯¥é€šç”¨ hook ä¾›å…¶ä»–äº§å“ç­–ç•¥ä½¿ç”¨ã€‚
   */
  waitForSpawnAdmission?: (context: {
    workspacePath: string;
    workspaceIdentity?: string;
    workspaceKey: string;
    signal?: AbortSignal;
  }) => Promise<void> | void;
}

interface ManagedZCodeAgentProcess {
  client: ZCodeProtocolClient;
  child: ChildProcessWithoutNullStreams;
  cleanupPromise?: Promise<void>;
  exited: boolean;
  firstCleanupReason?: AgentProcessCleanupReason;
  idleTimer?: ReturnType<typeof setTimeout>;
  readyAt?: number;
  readyReported: boolean;
  runtimeIdentity: ZCodeAgentRuntimeIdentity;
  runtimeInstanceId: string;
  spawned: boolean;
  startedAt: number;
  terminationIntent?: AgentProcessTerminationIntent;
  workspace: {
    workspacePath: string;
    workspaceIdentity?: string;
  };
}

type AgentProcessCleanupReason =
  | "idle-timeout"
  | "idle-timeout-retry"
  | "manager-dispose"
  | "manager-dispose-retry"
  | "protocol-close"
  | "request-timeout"
  | "workspace-dispose"
  | "workspace-dispose-retry";

interface AgentProcessTerminationIntent {
  kind: "expected" | "watchdog_recycle";
  reason: Exclude<AgentProcessCleanupReason, "protocol-close">;
  requestedAt: number;
}

const E2E_COVERAGE_PRELOAD_SOURCE = `
const { takeCoverage } = require("node:v8");
const { writeFileSync } = require("node:fs");
const { resolve } = require("node:path");
const coverageDirectory = process.env.NODE_V8_COVERAGE;
let coverageFlushStarted = false;
for (const signal of process.platform === "win32"
  ? ["SIGINT", "SIGTERM"]
  : ["SIGINT", "SIGTERM", "SIGHUP"]) {
  const flushCoverage = () => {
    if (coverageFlushStarted) return;
    coverageFlushStarted = true;
    if (coverageDirectory) {
      writeFileSync(
        resolve(coverageDirectory, \`coverage-signal-\${process.pid}.marker\`),
        signal,
      );
    }
    try {
      takeCoverage();
    } catch (error) {
      if (coverageDirectory) {
        writeFileSync(
          resolve(coverageDirectory, \`coverage-signal-error-\${process.pid}.txt\`),
          error instanceof Error ? error.stack || error.message : String(error),
        );
      }
    }
    if (process.listenerCount(signal) !== 1) return;
    setTimeout(() => {
      process.exit(signal === "SIGINT" ? 130 : signal === "SIGTERM" ? 143 : 129);
    }, 1000);
  };
  process.prependListener(signal, flushCoverage);
}
if (coverageDirectory) {
  writeFileSync(resolve(coverageDirectory, \`coverage-ready-\${process.pid}.marker\`), "");
}
`;

function buildE2EAgentCoverageEnv(env: NodeJS.ProcessEnv = process.env): Record<string, string> {
  const artifactDir = env.ZCODE_E2E_ARTIFACT_DIR?.trim();
  if (env.ZCODE_E2E_COVERAGE !== "1" || !artifactDir) {
    return {};
  }
  const directory = resolve(artifactDir, "coverage", "raw", "cli");
  mkdirSync(directory, { recursive: true });
  const preloadPath = resolve(directory, "zcode-e2e-coverage-preload.cjs");
  // CLI bundle æœªåŽ‹ç¼©æ—¶è§£æžè€—æ—¶å¯èƒ½è¶…è¿‡ E2E çš„æ—©é€€çª—å£ï¼Œæ™®é€š shutdown
  // handler å°šæœªæ³¨å†Œå°±æ”¶åˆ° SIGTERMã€‚ç”¨ NODE_OPTIONS preload åœ¨è§£æž bundle å‰æŽ¥ç®¡è½ç›˜ã€‚
  writeFileSync(preloadPath, E2E_COVERAGE_PRELOAD_SOURCE, "utf8");
  const requireOption = `--require=${JSON.stringify(preloadPath)}`;
  return {
    NODE_OPTIONS: [env.NODE_OPTIONS?.trim(), requireOption].filter(Boolean).join(" "),
    NODE_V8_COVERAGE: directory,
  };
}

/**
 * ï¼ˆCLI é‡è¿žé‡è®¢è¾¹ç•Œï¼‰ï¼šåŒä¸€ workspace çš„ agent è¿›ç¨‹è¢«é‡å»ºï¼ˆè¶…æ—¶å›žæ”¶/å´©æºƒåŽ
 * é¦–ä¸ª getClient é‡æ–°æ‹‰èµ·ï¼‰ã€‚v4 è®¢é˜…ï¼ˆsessions-index/workspace-config/conversationï¼‰
 * éƒ½æ´»åœ¨ CLI è¿›ç¨‹å†…å­˜é‡Œï¼Œè¿›ç¨‹æ¢ä»£å³å¤±æ•ˆâ€”â€”è®¢é˜…æ–¹æ”¶åˆ°æœ¬äº‹ä»¶åŽå¿…é¡»é‡å‘ subscribeã€‚
 */
interface ZCodeAgentRuntimeRestartedEvent {
  workspaceKey: string;
  runtimeIdentity: ZCodeAgentRuntimeIdentity;
}

export interface ZCodeAgentRuntimeLifecycleEvent {
  workspacePath: string;
  workspaceIdentity?: string;
  workspaceKey: string;
  runtimeIdentity: ZCodeAgentRuntimeIdentity;
  state: "available" | "unavailable";
}

interface ZCodeAgentRuntimeIdentity {
  generation: number;
  identity: string;
  processId?: number;
  workspaceKey: string;
  /** è¿›ç¨‹æ³³é“æ ‡è¯†ï¼›chat ä¸»æ³³é“ç¼ºçœä¸ºç©ºã€‚ */
  lane?: string;
}

interface ZCodeAgentSpawnPreflight {
  command: string;
  args: string[];
  requestedCwd: string;
  cwd: string;
  cwdSource: "command" | "workspace" | "workspace-fallback";
  commandPathKind: "absolute" | "path-search";
  commandExists: boolean | null;
  cwdExists: boolean;
}

const serviceLog = createServiceLogger("zcode-agent");

const log = (...args: unknown[]) => serviceLog.info(undefined, ...args);
const warnLog = (...args: unknown[]) => serviceLog.warn(undefined, ...args);
const errorLog = (...args: unknown[]) => serviceLog.error(undefined, ...args);

const AGENT_STDERR_TAIL_MAX_LINES = 20;
const AGENT_STDERR_LINE_MAX_CHARS = 1_000;
const AGENT_STDERR_SENSITIVE_ASSIGNMENT_PATTERN =
  /(["']?(?:api[-_]?key|authorization|cookie|credential|password|secret|token)["']?\s*[:=]\s*)(?:"[^"]*"|'[^']*'|[^\s,;}]+)/gi;
const AGENT_STDERR_AUTH_SCHEME_PATTERN = /\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+/gi;
const AGENT_STDERR_API_KEY_PATTERN = /\b(sk-)[A-Za-z0-9_-]{16,}\b/gi;

function redactAgentDiagnostic(value: string): string {
  return (
    value
      .replace(AGENT_STDERR_SENSITIVE_ASSIGNMENT_PATTERN, "$1<redacted>")
      .replace(AGENT_STDERR_AUTH_SCHEME_PATTERN, "$1 <redacted>")
      // è£¸ key ä¹Ÿå¿…é¡»åœ¨è·¨è¿›ç¨‹è¯Šæ–­å’Œç”Ÿäº§æ—¥å¿—ä¹‹å‰é®ç›–ã€‚
      .replace(AGENT_STDERR_API_KEY_PATTERN, "$1<redacted>")
  );
}

const debugLog = (...args: unknown[]) => {
  if (!isEffectiveDevelopmentNodeEnv()) {
    return;
  }
  serviceLog.debug(undefined, ...args);
};

function createAgentStderrTail(): {
  append(line: string): void;
  snapshot(): { lineCount: number; tail: string[] };
} {
  const tail: string[] = [];
  let lineCount = 0;

  return {
    append(line) {
      lineCount += 1;
      const redacted = redactAgentDiagnostic(line);
      const bounded =
        redacted.length > AGENT_STDERR_LINE_MAX_CHARS
          ? `${redacted.slice(0, AGENT_STDERR_LINE_MAX_CHARS)}â€¦[truncated]`
          : redacted;
      tail.push(bounded);
      if (tail.length > AGENT_STDERR_TAIL_MAX_LINES) {
        tail.shift();
      }
    },
    snapshot() {
      return { lineCount, tail: [...tail] };
    },
  };
}

function parseArgsJson(raw: string | undefined): string[] | undefined {
  const trimmed = raw?.trim();
  if (!trimmed) {
    return undefined;
  }
  const parsed = JSON.parse(trimmed) as unknown;
  if (!Array.isArray(parsed) || parsed.some((item) => typeof item !== "string")) {
    throw new Error("ZCODE_AGENT_SERVER_ARGS_JSON must be a JSON string array");
  }
  return parsed;
}

function findUpward(relativePath: string): string | null {
  let current = process.cwd();
  while (true) {
    const candidate = join(current, relativePath);
    if (existsSync(candidate)) {
      return candidate;
    }
    const parent = dirname(current);
    if (parent === current) {
      return null;
    }
    current = parent;
  }
}

async function buildZCodeAgentSpawnPreflight(
  command: ZCodeAgentCommand,
  workspacePath: string,
  spawnFallbackCwd?: string,
): Promise<ZCodeAgentSpawnPreflight> {
  const commandPathKind = isAbsolute(command.command) ? "absolute" : "path-search";
  const requestedCwd = command.cwd ?? workspacePath;
  const {
    cwd,
    usedFallback: shouldUseWorkspaceFallback,
    cwdExists,
  } = await resolveZCodeAgentSpawnCwd({ requestedCwd, workspacePath, spawnFallbackCwd });
  return {
    command: command.command,
    args: command.args ?? [],
    requestedCwd,
    cwd,
    cwdSource: shouldUseWorkspaceFallback
      ? "workspace-fallback"
      : command.cwd === undefined
        ? "workspace"
        : "command",
    commandPathKind,
    // Node spawn çš„ ENOENT æ—¢å¯èƒ½æ¥è‡ª command ç¼ºå¤±ï¼Œä¹Ÿå¯èƒ½æ¥è‡ª cwd ç¼ºå¤±ã€‚
    // ç”Ÿäº§æ—¥å¿—åœ¨ spawn å‰åŒæ—¶è®°å½•ä¸¤è€…å¯è§æ€§ï¼Œé¿å…æŠŠå·¥ä½œåŒºè·¯å¾„ä¸¢å¤±è¯¯åˆ¤æˆè‡ªåŠ¨æ›´æ–°ä¸¢ binaryã€‚
    commandExists: commandPathKind === "absolute" ? existsSync(command.command) : null,
    cwdExists,
  };
}

/**
 * Rust zcode-host è§£æžå™¨ï¼ˆS3 cutover çš„ TS ä¾§åˆ‡ç¼ï¼‰ã€‚
 *
 * å¼€å…³ï¼š`ZCODE_NATIVE_HOST`ï¼ˆ`1`/`on`/`true` å¼€å¯ï¼›`off`/`0` æ˜¾å¼å…³é—­ï¼›ç¼ºçœå…³é—­
 * = TS Agent è·¯å¾„ï¼Œé›¶è¡Œä¸ºå˜åŒ–ï¼‰ã€‚**per-workspace**ï¼šresolver çš„è¾“å…¥å«
 * workspacePath/workspaceIdentityï¼Œæ ‡è®°å†™è¿› envï¼Œéšå­è¿›ç¨‹è¿›å…¥ hostï¼ŒTS host ä¸Ž
 * Rust host ä¸ä¼šåŒæ—¶æ‹¥æœ‰åŒä¸€ workspaceï¼ˆAGENTS.md çš„ strangler è§„åˆ™ï¼‰ã€‚
 *
 * æ‰¾ä¸åˆ°äºŒè¿›åˆ¶ / flag å…³ â†’ è¿”å›ž nullï¼Œè°ƒç”¨æ–¹ç»§ç»­èµ° TS resolver é“¾ã€‚æ˜¾å¼å¼€å¯
 * ä½†äºŒè¿›åˆ¶ç¼ºå¤±æ—¶æŠ›é”™ï¼ˆè¯•éªŒä¸é™é»˜å›žé€€æˆ JSï¼Œä¸Ž bytecode åˆ†æ”¯åŒçºªå¾‹ï¼‰ã€‚
 */
function resolveNativeZCodeHostCommand(
  context: ZCodeAgentCommandResolverContext,
): ZCodeAgentCommand | null {
  const flag = process.env.ZCODE_NATIVE_HOST?.trim().toLowerCase();
  const enabled = flag === "1" || flag === "on" || flag === "true";
  const explicitlyOff = flag === "off" || flag === "0" || flag === "false";
  if (!enabled || explicitlyOff) {
    return null;
  }
  const binary = findNativeZCodeHostBinary();
  if (!binary) {
    throw new Error(
      "ZCODE_NATIVE_HOST å·²å¼€å¯ä½†æœªæ‰¾åˆ° zcode-host äºŒè¿›åˆ¶ï¼›è¯·å…ˆè¿è¡Œ cargo build --manifest-path native/Cargo.toml -p nc-code-host --bin zcode-host æˆ–è®¾ç½® ZCODE_NATIVE_HOST_BINARY",
    );
  }
  const dataDir = join(
    process.env.ZCODE_DATA_BASE_DIR?.trim() || join(homedir(), ".zcode"),
    "native-host",
  );
  return {
    command: binary,
    args: ["--workspace", context.workspacePath, "--data-dir", dataDir],
    cwd: context.workspacePath,
    // workspaceIdentity ä¸Ž SWITCH æ ‡è®°ä¸€å¹¶é€ä¼ ï¼šRust host ä¾§æŒ‰ identity éš”ç¦»
    // ï¼ˆzcode-core::identity_keyï¼‰ï¼Œä¸Ž TS host çš„èº«ä»½è¯­ä¹‰ä¸€è‡´ã€‚
    env: {
      ZCODE_NATIVE_HOST: "1",
      ZCODE_WORKSPACE_IDENTITY: context.workspaceIdentity ?? "",
    },
  };
}

function findNativeZCodeHostBinary(): string | null {
  const explicit = process.env.ZCODE_NATIVE_HOST_BINARY?.trim();
  if (explicit && existsSync(explicit)) {
    return explicit;
  }
  const suffix = process.platform === "win32" ? ".exe" : "";
  // resourcesPath åªåœ¨ Electron è¿è¡Œæ—¶å­˜åœ¨ï¼ˆhost è·‘åœ¨ utility process ä¸­ï¼‰ã€‚
  const resourcesPath =
    typeof (process as NodeJS.Process & { resourcesPath?: string }).resourcesPath === "string"
      ? (process as NodeJS.Process & { resourcesPath: string }).resourcesPath
      : undefined;
  const candidates = [
    ...(process.env.ZCODE_SIDECAR_DIR
      ? [join(process.env.ZCODE_SIDECAR_DIR, `zcode-host${suffix}`)]
      : []),
    resourcesPath ? join(resourcesPath, "tools", "native-host", `zcode-host${suffix}`) : null,
    findUpward(`native/target/release/zcode-host${suffix}`),
    findUpward(`native/target/debug/zcode-host${suffix}`),
  ];
  return (
    candidates.find(
      (candidate): candidate is string => typeof candidate === "string" && existsSync(candidate),
    ) ?? null
  );
}

function resolveBundledWorkspaceZCodeAgentCommand(
  context: ZCodeAgentCommandResolverContext,
): ZCodeAgentCommand | null {
  const distEntrypoint = findUpward("apps/zcode-cli/packages/cli/dist/zcode.cjs");
  if (distEntrypoint) {
    const useBytecode =
      process.versions.electron && process.env.ZCODE_DESKTOP_AGENT_BYTECODE === "1";
    const entrypoint = useBytecode
      ? join(dirname(distEntrypoint), "zcode.bytecode.cjs")
      : distEntrypoint;
    // æ­¤åŒæ­¥ command resolver æ²¿ç”¨æ—¢æœ‰ existsSync å¥‘çº¦ï¼›æ˜¾å¼è¯•éªŒä¸èƒ½é™é»˜å›žé€€æˆ JSã€‚
    if (useBytecode && !existsSync(entrypoint)) {
      throw new Error("æ¡Œé¢ Agent å­—èŠ‚ç å…¥å£ç¼ºå¤±ï¼Œè¯·è¿è¡Œ bun run build:desktop-agent:bytecode");
    }
    return {
      command: process.execPath,
      args: [entrypoint, "app-server", "--stdio"],
      // Worker ä¸Ž Electron Node å­è¿›ç¨‹çš„ V8 snapshot å¯ä¸åŒï¼›ä¸´æ—¶å­˜å‚¨å‡†å¤‡ç»§ç»­ç”¨ JSã€‚
      storagePreparationEntry: distEntrypoint,
      cwd: context.workspacePath,
      // æ¡Œé¢ç«¯ host è¿è¡Œåœ¨ Electron utility process ä¸­ï¼Œprocess.execPath æŒ‡å‘ Electron Helperã€‚
      // è¿™é‡Œæ˜¾å¼å¯ç”¨ Node è¿è¡Œæ¨¡å¼ï¼Œé¿å…å†…ç½® zcode-agent è¢«å½“æˆ Electron/Chromium å­è¿›ç¨‹å¯åŠ¨å¹¶å¡åœ¨ GPU åˆå§‹åŒ–ã€‚
      env: { ELECTRON_RUN_AS_NODE: "1" },
    };
  }

  const sourceEntrypoint = findUpward("apps/zcode-cli/packages/cli/src/main.ts");
  const tsxEntrypoint = findUpward("node_modules/.bin/tsx");
  if (!sourceEntrypoint || !tsxEntrypoint) {
    return null;
  }
  return {
    command: tsxEntrypoint,
    args: [sourceEntrypoint, "app-server", "--stdio"],
    cwd: context.workspacePath,
  };
}

function resolveDeployedZCodeAgentBinaryCommand(
  context: ZCodeAgentCommandResolverContext,
): ZCodeAgentCommand | null {
  // æ—§ resolver åªè¯†åˆ« ZCODE_AGENT_SERVER_COMMAND env å’Œ monorepo æºç æ ‘ã€‚
  // SSH è¿œç«¯æŠŠ zcode-server.cjs å•æ–‡ä»¶éƒ¨ç½²åˆ° ~/.zcode/server/ï¼Œå®¿ä¸»è¿›ç¨‹çš„ cwd ä¸åœ¨ä»“åº“å†…ã€
  // env ä¹Ÿä¸ä¼šè¢« ssh exec ç»§æ‰¿ï¼Œå³ä½¿ zcode-agent å·²ç»éƒ¨ç½²åˆ° ~/.zcode/server/agents/glm/ï¼Œ
  // resolver ä¹Ÿæ‰¾ä¸åˆ°ï¼Œç¬¬ä¸€æ¬¡ getClient å°±æŠ› "ZCode agent server command is not configured"ã€‚
  // è¿™é‡Œå¤ç”¨ findZCodeAgentRuntimeBinary çš„å€™é€‰é“¾ï¼ˆå« GLM_BINARY_PATH envã€
  // packagedResourcesPathã€~/.zcode/server/agents/glmã€bundled-agents ç­‰ï¼‰ï¼Œ
  // æŠŠå·²éƒ¨ç½²çš„åŽŸç”Ÿ binary å½“æˆæœ€ç»ˆå…œåº•ï¼Œè¿œç«¯/æ¡Œé¢æ‰“åŒ…å½¢æ€éƒ½èƒ½å‘½ä¸­ã€‚
  const binaryPath = findZCodeAgentRuntimeBinary();
  if (!binaryPath) {
    return null;
  }
  return {
    command: binaryPath,
    args: ZCODE_AGENT_RUNTIME.spawnArgs,
    cwd: context.workspacePath,
  };
}

function resolveElectronRuntimeZCodeAgentCommand(
  context: ZCodeAgentCommandResolverContext,
): ZCodeAgentCommand | null {
  // æ¡Œé¢æ‰“åŒ…æ€ï¼šhost è·‘åœ¨ Electron utility process é‡Œï¼Œprocess.execPath æŒ‡å‘ Electron Helperï¼Œ
  // å®ƒå†…ç½®çš„ Node runtime ä¸Ž zcode-cli ç›®æ ‡ç‰ˆæœ¬ä¸€è‡´ï¼ˆElectron 41 = Node 24.xï¼‰ã€‚
  // è¿™é‡Œç›´æŽ¥ç”¨ app è‡ªå¸¦çš„ Electron Node æ‰§è¡Œæ‰“è¿› resources/glm çš„ zcode.cjsï¼Œ
  // ä¸å†éšåŒ…å†…ç½®ä¸€ä»½ç‹¬ç«‹ Node äºŒè¿›åˆ¶ï¼ˆä½“ç§¯ä»Ž ~180MB é™åˆ° ~16MBï¼Œä¸”è·¨å¹³å°åŒä¸€ä»½ JSï¼‰ã€‚
  // ç”¨ process.versions.electron ä½œä¸ºé—¸é—¨ï¼šè¿œç«¯ SSH/WSL host ç”±ç³»ç»Ÿ Node è¿è¡Œã€æ²¡æœ‰ electronï¼Œ
  // ä¼šè·³è¿‡è¿™é‡Œç»§ç»­èµ°åŽŸç”ŸäºŒè¿›åˆ¶å…œåº•ï¼Œæ¡Œé¢/è¿œç«¯ä¸¤æ¡é“¾è·¯äº’ä¸å½±å“ã€‚
  if (!process.versions.electron) {
    return null;
  }
  const bundlePath = findZCodeAgentRuntimeNodeBundle();
  if (!bundlePath) {
    return null;
  }
  return {
    command: process.execPath,
    args: [bundlePath, ...ZCODE_AGENT_RUNTIME.spawnArgs],
    storagePreparationEntry: bundlePath,
    cwd: context.workspacePath,
    // å…³é”®ï¼šå¿…é¡»ä»¥çº¯ Node æ¨¡å¼å¯åŠ¨ï¼Œå¦åˆ™å­è¿›ç¨‹ä¼šè¢«å½“æˆ Electron/Chromium å­è¿›ç¨‹å¡åœ¨ GPU åˆå§‹åŒ–ã€‚
    env: { ELECTRON_RUN_AS_NODE: "1" },
  };
}

export function resolveDefaultZCodeAgentCommand(
  context: ZCodeAgentCommandResolverContext,
): ZCodeAgentCommand | null {
  // é¡ºåºï¼šnative host å¼€å…³ï¼ˆper-workspace strangler åˆ‡ç¼ï¼‰â†’ env æ˜¾å¼è¦†ç›– â†’
  // monorepo dev æºç /dist â†’ æ¡Œé¢æ‰“åŒ…æ€ Electron Node runtime â†’ å·²éƒ¨ç½² native binaryã€‚
  const nativeHost = resolveNativeZCodeHostCommand(context);
  if (nativeHost) {
    return applyPresentationSurfaceToCommand(nativeHost, context.presentationSurface);
  }
  const command = process.env.ZCODE_AGENT_SERVER_COMMAND?.trim();
  if (command) {
    return applyPresentationSurfaceToCommand(
      {
        command,
        args: parseArgsJson(process.env.ZCODE_AGENT_SERVER_ARGS_JSON) ?? ["app-server", "--stdio"],
        cwd: process.env.ZCODE_AGENT_SERVER_CWD?.trim() || context.workspacePath,
      },
      context.presentationSurface,
    );
  }

  // é¡ºåºï¼šenv æ˜¾å¼è¦†ç›– â†’ monorepo dev æºç /distï¼ˆdev æ”¹æºç ç«‹åˆ»ç”Ÿæ•ˆï¼Œä¸ä¼šè¢«è¿œç«¯åŽ†å²è£…çš„ native binary
  // æŠ¢å…ˆåŒ¹é…ï¼‰â†’ æ¡Œé¢æ‰“åŒ…æ€ Electron Node runtime è·‘ zcode.cjs â†’ å·²éƒ¨ç½² native binaryï¼ˆè¿œç«¯ SSH å…œåº•ï¼‰ã€‚
  const bundled =
    resolveBundledWorkspaceZCodeAgentCommand(context) ??
    resolveElectronRuntimeZCodeAgentCommand(context);
  return applyPresentationSurfaceToCommand(
    bundled
      ? { ...bundled, supportsStorageStartup: true }
      : resolveDeployedZCodeAgentBinaryCommand(context),
    context.presentationSurface,
  );
}

function applyPresentationSurfaceToCommand(
  command: ZCodeAgentCommand | null,
  presentationSurface: ZCodeAgentCommandResolverContext["presentationSurface"],
): ZCodeAgentCommand | null {
  if (!command || presentationSurface !== "desktop") {
    return command;
  }

  const commandArgs = command.args ?? [];
  const args: string[] = [];
  for (let index = 0; index < commandArgs.length; index += 1) {
    const arg = commandArgs[index]!;
    if (arg === "--surface") {
      const nextArg = commandArgs[index + 1];
      // Bug åŽŸå› ï¼šæ—§é€»è¾‘æ— æ¡ä»¶æ¶ˆè´¹ä¸‹ä¸€ä¸ª tokenï¼Œå­¤ç«‹çš„ --surface ä¼šæŠŠåŽç»­
      // --stdio ç­‰ option ä¸€å¹¶åžæŽ‰ï¼Œå¯¼è‡´è‡ªå®šä¹‰ Agent å‘½ä»¤å¤±åŽ»åè®®å¯åŠ¨å‚æ•°ã€‚
      // åªæœ‰æ˜Žç¡®çš„éž option value æ‰å±žäºŽ --surfaceï¼›å…¶ä»– option ç»§ç»­èµ°åŽŸå‚æ•°é“¾è·¯ã€‚
      if (nextArg !== undefined && !nextArg.startsWith("-")) {
        index += 1;
      }
      continue;
    }
    if (arg.startsWith("--surface=")) {
      continue;
    }
    args.push(arg);
  }

  return {
    ...command,
    args: [...args, "--surface", "desktop"],
  };
}

function wrapZCodeAgentCommandWithStdioTapDevProxy(
  command: ZCodeAgentCommand,
  workspaceKey: string,
): ZCodeAgentCommand {
  const tapState = readZCodeStdioTapDevState();
  if (!tapState.enabled) {
    return command;
  }

  const tapScript = findUpward("scripts/dev/zcode-stdio-tap.mjs");
  if (!tapScript) {
    debugLog("ZCode stdio tap proxy enabled but script not found");
    return command;
  }

  // å¼€å‘æ€ raw stdio å¸§æ•°æ®é‡å’Œæ¶ˆæ¯æµåŒçº§ï¼Œä¸èƒ½æ‰“è¿›æ™®é€š info æ—¥å¿—ã€‚
  // è¿™é‡Œåªåœ¨æ˜¾å¼å¼€å…³æ‰“å¼€æ—¶ç”¨æ—è·¯ proxy å†™ç›˜ï¼Œç”Ÿäº§æž„å»ºå’Œé»˜è®¤å¼€å‘è·¯å¾„éƒ½ä¸å—å½±å“ã€‚
  return {
    supportsStorageStartup: command.supportsStorageStartup,
    command: process.execPath,
    args: [
      tapScript,
      "--workspace-key",
      workspaceKey,
      "--log-dir",
      tapState.logDir,
      "--",
      command.command,
      ...(command.args ?? []),
    ],
    cwd: command.cwd,
    env: {
      ...command.env,
      ELECTRON_RUN_AS_NODE: "1",
    },
  };
}

export class ZCodeAgentProcessManager {
  private readonly processesByWorkspaceKey = new Map<string, ManagedZCodeAgentProcess>();
  private readonly ownedProcesses = new Set<ManagedZCodeAgentProcess>();
  private readonly startingByWorkspaceKey = new Map<string, Promise<ZCodeProtocolClient>>();
  private readonly restartGenerationByWorkspaceKey = new Map<string, number>();
  private readonly runtimeGenerationByWorkspaceKey = new Map<string, number>();
  private readonly availableRuntimeIdentityByWorkspaceKey = new Map<string, string>();
  private readonly startAdmissionAbortControllersByWorkspaceKey = new Map<
    string,
    Set<AbortController>
  >();
  private readonly storageStartupEmitter = new Emitter<{
    workspaceKey: string;
    snapshot: ZCodeAgentStorageStartupSnapshot;
  }>();
  readonly onStorageStartupChanged = this.storageStartupEmitter.event;

  getStorageStartupState(params: {
    workspacePath: string;
    workspaceIdentity?: string;
  }): ZCodeAgentStorageStartupSnapshot | null {
    const managed = this.processesByWorkspaceKey.get(resolveWorkspaceKey(params));
    return managed
      ? {
          generation: managed.runtimeIdentity.generation,
          state: managed.client.storageStartup.snapshot ?? null,
        }
      : null;
  }

  private readonly commandResolver: ZCodeAgentCommandResolver;
  private readonly presentationSurface: ZCodeAgentProcessManagerOptions["presentationSurface"];
  private readonly requestTimeoutMs: number | undefined;
  private readonly processLifecycleReporter: RuntimeProcessLifecycleReporter | undefined;
  private readonly resolveSpawnEnv: ZCodeAgentProcessManagerOptions["resolveSpawnEnv"];
  private readonly waitForSpawnAdmission: ZCodeAgentProcessManagerOptions["waitForSpawnAdmission"];
  private readonly spawnFallbackCwd: string | undefined;
  private readonly lane: string | undefined;
  private readonly idleTimeoutMs: number | undefined;
  private readonly runtimeRestartedEmitter = new Emitter<ZCodeAgentRuntimeRestartedEvent>();
  private readonly runtimeLifecycleEmitter = new Emitter<ZCodeAgentRuntimeLifecycleEvent>();
  private disposeAllInFlight: Promise<void> | undefined;
  private disposed = false;

  /** è¿›ç¨‹æ¢ä»£é€šçŸ¥ï¼ˆgeneration>1 æ—¶è§¦å‘ï¼‰ï¼›v4 è®¢é˜…æ–¹æ®æ­¤é‡è®¢ï¼Œè§ ZCodeAgentRuntimeRestartedEventã€‚ */
  readonly onRuntimeRestarted = this.runtimeRestartedEmitter.event;
  /** è¿›ç¨‹çœŸå®ž spawn åŽ availableï¼Œå½“å‰ protocol client å…³é—­åŽ unavailableã€‚ */
  readonly onRuntimeLifecycle = this.runtimeLifecycleEmitter.event;

  constructor(options?: ZCodeAgentProcessManagerOptions) {
    this.commandResolver = options?.commandResolver ?? resolveDefaultZCodeAgentCommand;
    this.presentationSurface = options?.presentationSurface;
    this.requestTimeoutMs = options?.requestTimeoutMs;
    this.processLifecycleReporter = options?.processLifecycleReporter;
    this.resolveSpawnEnv = options?.resolveSpawnEnv;
    this.waitForSpawnAdmission = options?.waitForSpawnAdmission;
    this.spawnFallbackCwd = options?.spawnFallbackCwd;
    this.lane = options?.lane?.trim() || undefined;
    this.idleTimeoutMs =
      options?.idleTimeoutMs && options.idleTimeoutMs > 0 ? options.idleTimeoutMs : undefined;
  }

  private reportProcessLifecycle(
    callback: (reporter: RuntimeProcessLifecycleReporter) => void,
  ): void {
    const reporter = this.processLifecycleReporter;
    if (!reporter) {
      return;
    }

    try {
      callback(reporter);
    } catch (error) {
      // è¿›ç¨‹ç”Ÿå‘½å‘¨æœŸä¸ŠæŠ¥æ˜¯æ—è·¯è§‚æµ‹ï¼Œä¸´æ—¶å¤±è´¥ä¸å¾—é˜»æ–­ agent å¯åŠ¨æˆ–å›žæ”¶ã€‚
      warnLog("ZCode agent process lifecycle reporter failed", error);
    }
  }

  private clearIdleTimer(managed: ManagedZCodeAgentProcess): void {
    if (managed.idleTimer) {
      clearTimeout(managed.idleTimer);
      delete managed.idleTimer;
    }
  }

  /**
   * ç©ºé—²å›žæ”¶ï¼šæ¯æ¬¡åœ¨é£žè¯·æ±‚å½’é›¶å°±é‡ç½®è®¡æ—¶ï¼›åˆ°ç‚¹æ—¶è‹¥ä»æ— è¯·æ±‚åœ¨é£žä¸”è¯¥è¿›ç¨‹ä»æ˜¯å½“å‰æ´»è·ƒå®žä¾‹ï¼Œ
   * ä¸»åŠ¨å›žæ”¶æ•´æ£µè¿›ç¨‹æ ‘ï¼ˆå«æŒ‚åœ¨å…¶ä¸‹çš„ MCP å­è¿›ç¨‹ï¼‰ã€‚å½’å› ä¸º expected/idle-timeoutï¼Œ
   * ä¸ä¼šè¢«ç›‘æŽ§å½“ä½œå´©æºƒã€‚åˆ°ç‚¹æ—¶æœ‰æ–°è¯·æ±‚åœ¨é£žåˆ™ä»€ä¹ˆéƒ½ä¸åšï¼Œç­‰ä¸‹ä¸€æ¬¡å½’é›¶é‡æ–°è®¡æ—¶ã€‚
   */
  private scheduleIdleReclaim(workspaceKey: string, managed: ManagedZCodeAgentProcess): void {
    if (!this.idleTimeoutMs || this.disposed || managed.exited) {
      return;
    }
    this.clearIdleTimer(managed);
    const timer = setTimeout(() => {
      delete managed.idleTimer;
      if (this.disposed || managed.exited) {
        return;
      }
      if (this.processesByWorkspaceKey.get(workspaceKey) !== managed) {
        return;
      }
      // è‡ªå®šä¹‰ Agent çš„æ—§å¯åŠ¨è¯·æ±‚å¯èƒ½å…ˆç»“æ¸…ï¼Œå†ç»§ç»­æ•°æ®åº“å‡†å¤‡ï¼›æ— åœ¨é£ž RPC ä¸ä»£è¡¨è¿ç§»ç©ºé—²ã€‚
      if (
        managed.client.pendingOperationRequestCount > 0 ||
        managed.client.storageStartup.isWaiting
      ) {
        return;
      }
      log("ZCode agent process idle timeout; reclaiming", {
        workspaceKey,
        pid: managed.child.pid,
        runtimeIdentity: managed.runtimeIdentity.identity,
        idleTimeoutMs: this.idleTimeoutMs,
      });
      this.processesByWorkspaceKey.delete(workspaceKey);
      this.reportRuntimeUnavailable(managed);
      void this.cleanupManagedProcessWithRetry(
        managed,
        "idle-timeout",
        "idle-timeout-retry",
        "idle timeout",
      ).catch(() => undefined);
    }, this.idleTimeoutMs);
    // ç©ºé—²è®¡æ—¶å™¨ä¸èƒ½æŠŠ host è¿›ç¨‹é’‰åœ¨äº‹ä»¶å¾ªçŽ¯é‡Œã€‚
    timer.unref?.();
    managed.idleTimer = timer;
  }

  private recordTerminationIntent(
    managed: ManagedZCodeAgentProcess,
    reason: AgentProcessCleanupReason,
  ): void {
    if (managed.firstCleanupReason) {
      return;
    }
    managed.firstCleanupReason = reason;
    if (reason === "protocol-close") {
      return;
    }
    // protocol close å¯èƒ½æ˜¯ Agent å´©æºƒçš„ç»“æžœï¼Œåªæœ‰ Host ä¸»åŠ¨å‘èµ·çš„å›žæ”¶
    // æ‰èƒ½å»ºç«‹é€€å‡ºæ„å›¾ã€‚é¦–æ¬¡ cleanup åŽŸå› æ˜¯æ ¹å› äº‹å®žï¼ŒåŽç»­ app quit ç­‰å¹‚ç­‰å›žæ”¶ä¸èƒ½
    // æŠŠå·²ç»å‘ç”Ÿçš„å¼‚å¸¸ protocol close æ”¹å†™æˆ expectedã€‚
    managed.terminationIntent = {
      kind: reason === "request-timeout" ? "watchdog_recycle" : "expected",
      reason,
      requestedAt: Date.now(),
    };
  }

  private reportRuntimeUnavailable(managed: ManagedZCodeAgentProcess): void {
    const workspaceKey = managed.runtimeIdentity.workspaceKey;
    if (
      this.availableRuntimeIdentityByWorkspaceKey.get(workspaceKey) !==
      managed.runtimeIdentity.identity
    ) {
      return;
    }
    this.availableRuntimeIdentityByWorkspaceKey.delete(workspaceKey);
    this.runtimeLifecycleEmitter.fire({
      workspacePath: managed.workspace.workspacePath,
      ...(managed.workspace.workspaceIdentity
        ? { workspaceIdentity: managed.workspace.workspaceIdentity }
        : {}),
      workspaceKey,
      runtimeIdentity: managed.runtimeIdentity,
      state: "unavailable",
    });
  }

  private reportRuntimeReady(managed: ManagedZCodeAgentProcess): void {
    if (
      !managed.spawned ||
      managed.exited ||
      managed.readyReported ||
      managed.readyAt == null ||
      typeof managed.child.pid !== "number"
    ) {
      return;
    }
    managed.readyReported = true;
    this.reportProcessLifecycle((reporter) =>
      reporter.onReady?.({
        pid: managed.child.pid!,
        provider: ZCODE_AGENT_PROVIDER,
        ...(this.lane ? { lane: this.lane } : {}),
        workspacePath: managed.workspace.workspacePath,
        readyAt: managed.readyAt!,
        startupDurationMs: Math.max(0, managed.readyAt! - managed.startedAt),
        runtimeGeneration: managed.runtimeIdentity.generation,
        runtimeInstanceId: managed.runtimeInstanceId,
      }),
    );
  }

  private cleanupManagedProcess(
    managed: ManagedZCodeAgentProcess,
    reason: AgentProcessCleanupReason,
    options: { reportError?: boolean } = {},
  ): Promise<void> {
    this.recordTerminationIntent(managed, reason);
    this.clearIdleTimer(managed);
    if (managed.cleanupPromise) {
      return managed.cleanupPromise;
    }

    // protocol close åªä¼šä½¿ client ä¸å†å¯å¤ç”¨ï¼Œä¸ä»£è¡¨å®ƒå¯¹åº”çš„
    // OS è¿›ç¨‹å·²é€€å‡ºã€‚å°†å›žæ”¶ Promise ç»‘åœ¨ managed process ä¸Šï¼Œtimeoutã€restart å’Œ
    // app quit å¯ä»¥å…±ç”¨åŒä¸€æ¬¡å¹‚ç­‰å›žæ”¶ï¼ŒHost ä¹Ÿä¸ä¼šä¸¢å¤±å·²é€€ä¼‘è¿›ç¨‹çš„æ‰€æœ‰æƒã€‚
    let cleanupCompleted = false;
    const cleanupPromise = managed.client
      .disposeAndWait()
      .then(() => {
        cleanupCompleted = true;
        log("ZCode agent process cleanup completed", {
          workspaceKey: managed.runtimeIdentity.workspaceKey,
          pid: managed.child.pid,
          runtimeIdentity: managed.runtimeIdentity.identity,
          reason,
        });
      })
      .finally(() => {
        if (managed.cleanupPromise === cleanupPromise) {
          delete managed.cleanupPromise;
        }
        if (cleanupCompleted) {
          this.ownedProcesses.delete(managed);
        }
      });
    managed.cleanupPromise = cleanupPromise;
    if (options.reportError !== false) {
      void cleanupPromise.catch((error) => {
        errorLog("ZCode agent process cleanup failed", {
          workspaceKey: managed.runtimeIdentity.workspaceKey,
          pid: managed.child.pid,
          runtimeIdentity: managed.runtimeIdentity.identity,
          reason,
          error,
        });
      });
    }
    return cleanupPromise;
  }

  private async cleanupManagedProcessForShutdown(managed: ManagedZCodeAgentProcess): Promise<void> {
    await this.cleanupManagedProcessWithRetry(
      managed,
      "manager-dispose",
      "manager-dispose-retry",
      "manager dispose",
    );
  }

  private async cleanupManagedProcessWithRetry(
    managed: ManagedZCodeAgentProcess,
    reason: AgentProcessCleanupReason,
    retryReason: AgentProcessCleanupReason,
    retryScope: string,
  ): Promise<void> {
    try {
      // é¦–æ¬¡ cleanup çš„è¿›ç¨‹æ ‘/exit è§‚å¯Ÿå¯èƒ½åªæ˜¯ä¸­é—´æ€ï¼›åœ¨ retry æˆåŠŸæ—¶ï¼Œ
      // é¦–æ¬¡ rejection ä¸åº”æå‰å‡çº§ä¸ºç”Ÿäº§ error å‘Šè­¦ã€‚æœ€ç»ˆå¤±è´¥ä»ç”±æœ¬æ–¹æ³•ç»Ÿä¸€ä¸ŠæŠ¥ä¸€æ¬¡ã€‚
      await this.cleanupManagedProcess(managed, reason, { reportError: false });
    } catch (firstError) {
      // Windows è¿›ç¨‹è¡¨æŸ¥è¯¢/exit äº‹ä»¶å¯èƒ½çŸ­æš‚è½åŽï¼Œé¦–æ¬¡ cleanup ä¼šè¯¯æŠ¥ root
      // æ®‹ç•™ã€‚restart/app quit éƒ½ä¸èƒ½æŠŠè¿™ç§ä¸­é—´æ€æš´éœ²ç»™è°ƒç”¨æ–¹ï¼Œéœ€é‡è¯•ä¸€æ¬¡å¹¶å¤ç”¨
      // transport å†…éƒ¨å¿«ç…§ï¼›çœŸå®žæ®‹ç•™ä¼šåœ¨ç¬¬äºŒæ¬¡ cleanup ç»§ç»­æŠ›å‡ºã€‚
      const cleanupError = firstError as NodeJS.ErrnoException;
      warnLog(`ZCode agent process cleanup retrying during ${retryScope}`, {
        workspaceKey: managed.runtimeIdentity.workspaceKey,
        pid: managed.child.pid,
        runtimeIdentity: managed.runtimeIdentity.identity,
        cleanupStage: reason,
        errorName: firstError instanceof Error ? firstError.name || "Error" : "UnknownError",
        ...(typeof cleanupError.code === "string" ? { errorCode: cleanupError.code } : {}),
        error: firstError,
      });
      try {
        await this.cleanupManagedProcess(managed, retryReason, { reportError: false });
      } catch (finalError) {
        errorLog("ZCode agent process cleanup failed", {
          workspaceKey: managed.runtimeIdentity.workspaceKey,
          pid: managed.child.pid,
          runtimeIdentity: managed.runtimeIdentity.identity,
          reason: retryReason,
          retryScope,
          error: finalError,
        });
        throw finalError;
      }
    }
  }

  async getClient(params: {
    workspacePath: string;
    workspaceIdentity?: string;
  }): Promise<ZCodeProtocolClient> {
    if (this.disposed) {
      throw new Error("ZCode agent process manager is disposed.");
    }
    const workspaceKey = resolveWorkspaceKey(params);
    const existing = this.processesByWorkspaceKey.get(workspaceKey);
    if (existing && !existing.child.killed) {
      return existing.client;
    }

    const starting = this.startingByWorkspaceKey.get(workspaceKey);
    if (starting) {
      const waitStartedAt = Date.now();
      log("ZCode agent process start already in progress", {
        workspaceKey,
      });
      const client = await starting;
      log("ZCode agent process start wait completed", {
        workspaceKey,
        durationMs: Date.now() - waitStartedAt,
      });
      return client;
    }

    // agent å¯åŠ¨å‰ç½®åŽï¼Œhost warmup å’Œ UI é¦–æ¬¡ readWorkspacePresentation/sendPrompt
    // å¯èƒ½åŒæ—¶è¿›å…¥ getClientã€‚è¿™é‡ŒæŒ‰ workspaceKey æ”¶æ•›å¯åŠ¨ä¸­çš„ promiseï¼Œé¿å…åŒä¸€å·¥ä½œåŒºé‡å¤ spawnã€‚
    const startGeneration = this.restartGenerationByWorkspaceKey.get(workspaceKey) ?? 0;
    const admissionAbortController = new AbortController();
    let controllers = this.startAdmissionAbortControllersByWorkspaceKey.get(workspaceKey);
    if (!controllers) {
      controllers = new Set<AbortController>();
      this.startAdmissionAbortControllersByWorkspaceKey.set(workspaceKey, controllers);
    }
    controllers.add(admissionAbortController);
    const startPromise = this.startClient(
      params,
      workspaceKey,
      startGeneration,
      admissionAbortController.signal,
    );
    this.startingByWorkspaceKey.set(workspaceKey, startPromise);
    try {
      return await startPromise;
    } finally {
      controllers.delete(admissionAbortController);
      if (controllers.size === 0) {
        this.startAdmissionAbortControllersByWorkspaceKey.delete(workspaceKey);
      }
      if (this.startingByWorkspaceKey.get(workspaceKey) === startPromise) {
        this.startingByWorkspaceKey.delete(workspaceKey);
      }
    }
  }

  /**
   * åªè¯»å–å·²ç»ç™»è®°çš„ runtime clientï¼›è¢«åŠ¨ observer ä½¿ç”¨æœ¬å…¥å£é¿å… getClient çš„éšå¼ spawnã€‚
   */
  getExistingClient(params: {
    workspacePath: string;
    workspaceIdentity?: string;
  }): ZCodeProtocolClient | undefined {
    const managed = this.processesByWorkspaceKey.get(resolveWorkspaceKey(params));
    return managed && !managed.child.killed ? managed.client : undefined;
  }

  /** èµ„æºç®¡ç†å™¨ï¼šå½“å‰ä»å­˜æ´»çš„å—ç®¡ runtimeï¼ˆpid + workspace + clientï¼‰ */
  listManagedProcesses(): Array<{
    pid: number;
    workspacePath: string;
    workspaceIdentity?: string;
    lane?: string;
    client: ZCodeProtocolClient;
  }> {
    const result: Array<{
      pid: number;
      workspacePath: string;
      workspaceIdentity?: string;
      lane?: string;
      client: ZCodeProtocolClient;
    }> = [];
    for (const managed of this.processesByWorkspaceKey.values()) {
      if (managed.exited || managed.child.killed || typeof managed.child.pid !== "number") continue;
      result.push({
        pid: managed.child.pid,
        workspacePath: managed.workspace.workspacePath,
        ...(managed.workspace.workspaceIdentity
          ? { workspaceIdentity: managed.workspace.workspaceIdentity }
          : {}),
        ...(this.lane ? { lane: this.lane } : {}),
        client: managed.client,
      });
    }
    return result;
  }

  /** Agent service é¦–æ¬¡é€šè¿‡ provider/model é—¨ç¦åŽè°ƒç”¨ï¼›åŒä¸€ runtime åªä¸ŠæŠ¥ä¸€æ¬¡ã€‚ */
  markReady(
    params: { workspacePath: string; workspaceIdentity?: string },
    client: ZCodeProtocolClient,
  ): void {
    const managed = this.processesByWorkspaceKey.get(resolveWorkspaceKey(params));
    if (!managed || managed.client !== client || managed.readyAt != null || managed.exited) {
      return;
    }
    managed.readyAt = Date.now();
    // getClient å¯èƒ½æ—©äºŽ ChildProcess çš„å¼‚æ­¥ spawn äº‹ä»¶è¿”å›žï¼Œä¹Ÿå¯èƒ½åœ¨ await æœŸé—´
    // è¢«æ–° runtime æ›¿æ¢ã€‚åªç»™è¿”å›žè¯¥ entry çš„è¿›ç¨‹æ ‡ readyï¼Œå¹¶ç”± spawn å›žè°ƒä¿è¯ start â†’ ready é¡ºåºã€‚
    this.reportRuntimeReady(managed);
  }

  private async startClient(
    params: {
      workspacePath: string;
      workspaceIdentity?: string;
    },
    workspaceKey: string,
    startGeneration: number,
    admissionSignal: AbortSignal,
  ): Promise<ZCodeProtocolClient> {
    const startStartedAt = Date.now();
    const resolveCommandStartedAt = Date.now();
    const command = await this.commandResolver({
      ...params,
      ...(this.presentationSurface ? { presentationSurface: this.presentationSurface } : {}),
      workspaceKey,
    });
    const resolveCommandDurationMs = Date.now() - resolveCommandStartedAt;
    if (!command) {
      throw new Error(
        "ZCode agent server command is not configured. Set ZCODE_AGENT_SERVER_COMMAND before integration.",
      );
    }
    if (admissionSignal.aborted) {
      throw admissionSignal.reason ?? new Error("ZCode agent process start was cancelled.");
    }
    const effectiveCommand = wrapZCodeAgentCommandWithStdioTapDevProxy(command, workspaceKey);
    log("ZCode agent command resolved", {
      workspaceKey,
      command: command.command,
      effectiveCommand: effectiveCommand.command,
      resolveCommandDurationMs,
    });

    // Helper recovery å¯èƒ½åœ¨ command resolve æœŸé—´å¼€å§‹ï¼›å…ˆç­‰å¾…ä¸€æ¬¡ï¼Œç¡®ä¿ env è§£æžä½¿ç”¨
    // recovery åŽçš„ broker å‡­æ®ï¼Œè€Œä¸æ˜¯æŠŠæ—§çŠ¶æ€å¸¦åˆ° spawn è¾¹ç•Œã€‚
    await this.waitForSpawnAdmission?.({ ...params, workspaceKey, signal: admissionSignal });

    // è®¾ç½®é¡µä»£ç†ç­‰è¿è¡Œæ—¶ env åœ¨ process.env ä¹‹åŽåˆå…¥ï¼ˆè¦†ç›–ç»§æ‰¿çš„åŒå shell å˜é‡ï¼‰ï¼Œ
    // ä½†ä»è®© command.envï¼ˆéƒ¨ç½²ç‰¹å®šï¼‰ä¿æŒæœ€é«˜ä¼˜å…ˆçº§ã€‚
    const spawnEnv = (await this.resolveSpawnEnv?.({ ...params, workspaceKey })) ?? {};
    if (this.disposed) {
      // app æ­£åœ¨å…³é—­æ—¶ï¼Œå¯åŠ¨ä¸­çš„ warmup å¯èƒ½åˆšå®Œæˆ command/env resolveã€‚
      // è¿™æ—¶ç»§ç»­ spawn ä¼šç»•è¿‡ disposeAllAndWait çš„å¿«ç…§ï¼Œé‡æ–°åˆ¶é€ ä¸€ä¸ªæ— äººæ‰˜ç®¡çš„ agent è¿›ç¨‹ã€‚
      throw new Error("ZCode agent process manager is disposed.");
    }
    if ((this.restartGenerationByWorkspaceKey.get(workspaceKey) ?? 0) !== startGeneration) {
      // åˆ‡æ¨¡åž‹ä¼šé‡å¯å•ä¸ª workspaceã€‚æ—§å¯åŠ¨è¯·æ±‚å¦‚æžœåœ¨é‡å¯åŽæ‰æ¢å¤ï¼Œ
      // ä¸èƒ½ç»§ç»­ spawn å¹¶å†™å›žè¿›ç¨‹æ± ï¼Œå¦åˆ™æ–°é…ç½®ä¼šè¢«æ—§ agent è¦†ç›–ã€‚
      throw new Error("ZCode agent process start was cancelled.");
    }
    // cwd æŽ¢æµ‹ä¹Ÿè®©å‡ºäº‹ä»¶å¾ªçŽ¯ï¼Œå¿…é¡»æ”¾åœ¨æœ€ç»ˆ admission ä¸Žé”€æ¯/ä»£é™…æ£€æŸ¥ä¹‹å‰ã€‚
    const spawnPreflight = await buildZCodeAgentSpawnPreflight(
      effectiveCommand,
      params.workspacePath,
      this.spawnFallbackCwd,
    );
    admissionSignal.throwIfAborted();
    // env resolve æœ¬èº«æ˜¯å¼‚æ­¥çš„ï¼Œæ¢å¤å±éšœå¯èƒ½åœ¨è¿™æ®µæ—¶é—´é‡æ–°å…³é—­ï¼›å¿…é¡»åœ¨ spawn å‰
    // å†ç­‰å¾…å¹¶å¤æŸ¥ä»£é™…ï¼Œä¸èƒ½åªä¾èµ–ç¬¬ä¸€æ¬¡ admissionã€‚
    await this.waitForSpawnAdmission?.({ ...params, workspaceKey, signal: admissionSignal });
    if (this.disposed) {
      throw new Error("ZCode agent process manager is disposed.");
    }
    if ((this.restartGenerationByWorkspaceKey.get(workspaceKey) ?? 0) !== startGeneration) {
      throw new Error("ZCode agent process start was cancelled.");
    }
    // app ä»¥æœ¬åœ°å¼€å‘æ–¹å¼å¯åŠ¨æ—¶ï¼Œè®© agent å­è¿›ç¨‹ä¹Ÿå¸¦ä¸Š ZCODE_RUNTIME_ENV=developmentï¼›
    // ä¸å†ä¼  NODE_ENVï¼Œé¿å…ç”¨æˆ· shell/runtime å˜é‡å½±å“ ZCode è¿è¡Œæ¨¡å¼æˆ–æ³„æ¼åˆ° Bash å·¥å…·ã€‚
    const runtimeEnv = resolveZCodeRuntimeEnv(process.env);
    log("ZCode agent spawn preflight", {
      workspaceKey,
      spawnPreflight,
    });
    const spawnRequestedAt = Date.now();
    const child = spawn(effectiveCommand.command, spawnPreflight.args, {
      cwd: spawnPreflight.cwd,
      // agent å¯èƒ½å†æ´¾ç”Ÿå®žé™… runtime/MCP å­è¿›ç¨‹ã€‚POSIX ä¸‹è®© wrapper è¿›å…¥ç‹¬ç«‹è¿›ç¨‹ç»„ï¼Œ
      // å…³é—­æ—¶æ‰èƒ½æŒ‰è¿›ç¨‹æ ‘æ•´ä½“å›žæ”¶ï¼›Windows ä¿æŒéž detachedï¼Œäº¤ç»™ taskkill /T å¤„ç†ã€‚
      detached: shouldSpawnInDetachedProcessGroup(),
      env: {
        ...sanitizeZCodeRuntimeEnv(process.env),
        [ZCODE_RUNTIME_ENV_KEY]: runtimeEnv,
        ...spawnEnv,
        ...effectiveCommand.env,
        // èº«ä»½/éš”ç¦»è¯­ä¹‰ä½¿ç”¨ workspaceIdentityï¼›cwd ç»§ç»­ä½¿ç”¨ workspacePathã€‚
        ...buildAgentWorkspaceIdentityEnv(params.workspaceIdentity),
        ...buildE2EAgentCoverageEnv(),
      },
      stdio: ["pipe", "pipe", "pipe"],
    });
    const startedAt = Date.now();
    const stderrTail = createAgentStderrTail();
    const transport = new ZCodeStdioTransport(child, {
      onStderrLine: (line) => {
        const diagnostic = parseZCodeProcessDiagnostic(line);
        if (diagnostic && typeof child.pid === "number") {
          // æ ¹å› ï¼šåªä¿å­˜ exit tail ä¼šæ¼æŽ‰å­˜æ´» runtime çš„å¼‚å¸¸ï¼›æ­¤æ—è·¯ä¸ä¾èµ– debug å¼€å…³ã€‚
          // èº«ä»½ç»‘å®šåˆ›å»ºæ—¶çš„ childï¼Œä¸èƒ½æŸ¥å½“å‰ workspaceï¼Œé¿å…é‡å¯åŽçš„è¿Ÿåˆ°äº‹ä»¶ä¸²è¿›ç¨‹ã€‚
          this.reportProcessLifecycle((reporter) =>
            reporter.onException?.({
              pid: child.pid!,
              provider: ZCODE_AGENT_PROVIDER,
              ...(this.lane ? { lane: this.lane } : {}),
              workspacePath: params.workspacePath,
              runtimeGeneration,
              runtimeInstanceId,
              diagnostic: {
                ...diagnostic,
                // è„±æ•å ä½ç¬¦å¯èƒ½æ¯”åŽŸæ–‡é•¿ï¼Œå¿…é¡»å†æ¬¡é™é•¿ï¼Œé¿å… IPC schema æ‹’ç»åˆæ³•å¼‚å¸¸ã€‚
                name: redactAgentDiagnostic(diagnostic.name).slice(
                  0,
                  ZCODE_PROCESS_DIAGNOSTIC_NAME_MAX_CHARS,
                ),
                message: redactAgentDiagnostic(diagnostic.message).slice(
                  0,
                  ZCODE_PROCESS_DIAGNOSTIC_MESSAGE_MAX_CHARS,
                ),
                ...(diagnostic.stack !== undefined
                  ? {
                      stack: redactAgentDiagnostic(diagnostic.stack).slice(
                        0,
                        ZCODE_PROCESS_DIAGNOSTIC_STACK_MAX_CHARS,
                      ),
                    }
                  : {}),
              },
            }),
          );
          return;
        }
        stderrTail.append(line);
        debugLog(line);
      },
      ownedProcessStartedAtMs: spawnRequestedAt,
      // POSIX ä¸‹ child ç”±æœ¬ manager ä»¥ detached=true å¯åŠ¨ï¼Œpid åŒæ—¶å°±æ˜¯ Host
      // æ‹¥æœ‰çš„ç‹¬ç«‹ PGIDï¼›å¼‚å¸¸ root exit åŽ cleanup ä»å¯æŒ‰ç»„å›žæ”¶åŒç»„åŽä»£ã€‚
      ...(process.platform !== "win32" && child.pid ? { ownedProcessGroupId: child.pid } : {}),
    });
    const client = new ZCodeProtocolClient(transport, {
      requireStorageStartup: effectiveCommand.supportsStorageStartup,
      requestTimeoutMs: this.requestTimeoutMs,
    });
    // Agent è¿›ç¨‹é‡å¯åŽï¼ŒHost ä»éœ€è¦ runtime identity åŒºåˆ†æ–°æ—§è®¢é˜…å’Œè¿è¡Œå‘½ä»¤ã€‚
    // Provider Registry ç”±æ–° Worker ä»Žæ‰€å±ž Environment çš„ Config é‡å»ºï¼Œä¸å†ç”± UI é‡æ–°ä¸‹å‘ã€‚
    const runtimeGeneration = (this.runtimeGenerationByWorkspaceKey.get(workspaceKey) ?? 0) + 1;
    this.runtimeGenerationByWorkspaceKey.set(workspaceKey, runtimeGeneration);
    // ç”Ÿå‘½å‘¨æœŸäº‹ä»¶å…³è”åªéœ€è¦æœ¬æ¬¡ runtime çš„ä¸é€æ˜Žèº«ä»½ï¼Œä¸èƒ½å¤ç”¨åŒ…å« workspaceKey çš„åè®® identityã€‚
    const runtimeInstanceId = `agent-${randomUUID()}`;
    const runtimeIdentity: ZCodeAgentRuntimeIdentity = {
      generation: runtimeGeneration,
      identity: this.lane
        ? `${workspaceKey}:${runtimeGeneration}:${child.pid ?? "unknown"}:${this.lane}`
        : `${workspaceKey}:${runtimeGeneration}:${child.pid ?? "unknown"}`,
      ...(typeof child.pid === "number" ? { processId: child.pid } : {}),
      ...(this.lane ? { lane: this.lane } : {}),
      workspaceKey,
    };
    const managed: ManagedZCodeAgentProcess = {
      child,
      client,
      exited: false,
      readyReported: false,
      runtimeIdentity,
      runtimeInstanceId,
      spawned: false,
      startedAt,
      workspace: {
        workspacePath: params.workspacePath,
        ...(params.workspaceIdentity ? { workspaceIdentity: params.workspaceIdentity } : {}),
      },
    };
    this.processesByWorkspaceKey.set(workspaceKey, managed);
    this.ownedProcesses.add(managed);
    const publishStorage = () => {
      if (this.processesByWorkspaceKey.get(workspaceKey) !== managed) return;
      if (client.storageStartup.isWaiting) this.clearIdleTimer(managed);
      else if (
        client.storageStartup.snapshot?.phase === "ready" &&
        client.pendingOperationRequestCount === 0
      ) {
        this.scheduleIdleReclaim(workspaceKey, managed);
      }
      this.storageStartupEmitter.fire({
        workspaceKey,
        snapshot: { generation: runtimeGeneration, state: client.storageStartup.snapshot ?? null },
      });
    };
    client.storageStartup.onDidChange(publishStorage);
    publishStorage();
    if (this.idleTimeoutMs) {
      client.onPendingRequestsDrained(() => this.scheduleIdleReclaim(workspaceKey, managed));
    }
    child.once("spawn", () => {
      managed.spawned = true;
      // Node spawn() ä¼šå…ˆè¿”å›ž ChildProcessï¼Œå†å¼‚æ­¥æŠ¥å‘Š cwd/command ENOENTã€‚
      // æ—§ä»£ç åœ¨ç¡®è®¤ spawn æˆåŠŸå‰å°±å‘å¸ƒ runtimeRestartedï¼Œè®¢é˜…æ–¹éšå³é‡è¿žå¹¶å†æ¬¡è§¦å‘
      // å¯åŠ¨ï¼Œæœ€ç»ˆå½¢æˆå¤±è´¥å¯åŠ¨ -> å‡é‡å¯ -> é‡è¿žçš„è‡ªæ¿€é£Žæš´ã€‚åªæœ‰ spawn äº‹ä»¶æ‰è¡¨ç¤º
      // æ–° CLI è¿è¡Œæ—¶çœŸå®žå­˜åœ¨ï¼Œå¯ä»¥å®‰å…¨é€šçŸ¥ v4 è®¢é˜…æ–¹é‡è®¢ã€‚
      if (runtimeGeneration > 1 && this.processesByWorkspaceKey.get(workspaceKey) === managed) {
        this.runtimeRestartedEmitter.fire({ workspaceKey, runtimeIdentity });
      }
      if (this.processesByWorkspaceKey.get(workspaceKey) === managed) {
        this.availableRuntimeIdentityByWorkspaceKey.set(workspaceKey, runtimeIdentity.identity);
        this.runtimeLifecycleEmitter.fire({
          workspacePath: params.workspacePath,
          ...(params.workspaceIdentity ? { workspaceIdentity: params.workspaceIdentity } : {}),
          workspaceKey,
          runtimeIdentity,
          state: "available",
        });
      }
      if (typeof child.pid === "number") {
        this.reportProcessLifecycle((reporter) =>
          reporter.onSpawn({
            pid: child.pid!,
            provider: ZCODE_AGENT_PROVIDER,
            ...(this.lane ? { lane: this.lane } : {}),
            workspacePath: params.workspacePath,
            command: effectiveCommand.command,
            args: effectiveCommand.args ?? [],
            startedAt,
            runtimeGeneration,
            runtimeInstanceId,
          }),
        );
      }
      this.reportRuntimeReady(managed);
      log("ZCode agent process started", {
        workspaceKey,
        command: effectiveCommand.command,
        cwd: spawnPreflight.cwd,
        pid: child.pid,
        durationMs: Date.now() - startStartedAt,
      });
    });
    child.once("error", (error) => {
      errorLog(
        `ZCode agent process error${this.processLifecycleReporter?.onError ? ` ${ZCODE_AGENT_LIFECYCLE_LOG_MARKER}` : ""}`,
        {
          workspaceKey,
          pid: child.pid,
          runtimeIdentity: runtimeIdentity.identity,
          errorName: error.name,
          errorMessage: error.message,
          errorStack: error.stack,
          spawnPreflight,
        },
      );
      const errno = error as NodeJS.ErrnoException;
      this.reportProcessLifecycle((reporter) =>
        reporter.onError?.({
          pid: typeof child.pid === "number" ? child.pid : null,
          provider: ZCODE_AGENT_PROVIDER,
          ...(this.lane ? { lane: this.lane } : {}),
          workspacePath: params.workspacePath,
          command: effectiveCommand.command,
          args: effectiveCommand.args ?? [],
          errorName: error.name || "Error",
          ...(typeof errno.code === "string" ? { errorCode: errno.code } : {}),
          errorMessage: error.message,
          ...(error.stack ? { errorStack: error.stack } : {}),
          runtimeGeneration,
          runtimeInstanceId,
          occurredAt: Date.now(),
        }),
      );
      if (child.pid == null) {
        this.ownedProcesses.delete(managed);
      }
    });
    child.once("exit", async (code, signal) => {
      managed.exited = true;
      this.clearIdleTimer(managed);
      const endedAt = Date.now();
      const terminationKind = managed.terminationIntent?.kind ?? "unexpected";
      // åè®®è§£æž/stream æ•…éšœä¼šå…ˆè§¦å‘ protocol-closeï¼Œå†ç”± Host ç”¨ SIGTERM
      // å›žæ”¶ä»å­˜æ´»çš„è¿›ç¨‹ã€‚è‹¥åªé€ä¼ ä¸»åŠ¨ termination intentï¼Œdesktop åªèƒ½çœ‹åˆ°æœ€ç»ˆä¿¡å·ï¼Œ
      // æ— æ³•åŒºåˆ†åè®®æ•…éšœä¸Žå—æŽ§é€€å‡ºï¼›ä¿ç•™é¦–æ¬¡ cleanup åŽŸå› ä½œä¸ºç»“æž„åŒ–æ ¹å› ã€‚
      const terminationReason = managed.terminationIntent?.reason ?? managed.firstCleanupReason;
      // åè®®å·²ç«‹å³å¤±æ•ˆï¼Œä½† exit å…ˆäºŽ stderr EOFï¼›ä¿ç•™æ—§ runtime é—­åŒ…èº«ä»½æ”¶é½æœ€åŽè¯Šæ–­ã€‚
      await transport.waitForStderrDrain();
      const stderr = stderrTail.snapshot();
      const exitContext = {
        workspaceKey,
        pid: child.pid,
        runtimeIdentity: runtimeIdentity.identity,
        code,
        signal,
        terminationKind,
        terminationReason,
      };
      // ä¹‹å‰æ—¥å¿—åªæœ‰æ–°çš„ "process started"ï¼Œç¼ºå°‘æ—§ pid çš„é€€å‡ºè½¨è¿¹ã€‚
      // agent native crash åŽ UI åªä¼šçœ‹åˆ° protocol close/Session is not activeï¼Œæ— æ³•åˆ¤æ–­æ˜¯å´©æºƒè¿˜æ˜¯ä¸»åŠ¨é‡å¯ã€‚
      log("ZCode agent process exited", exitContext);
      if (terminationKind === "unexpected") {
        // Agent é¡¶å±‚å¼‚å¸¸åªå†™ stderr å¹¶ä»¥éžé›¶ code é€€å‡ºï¼›stderr è¿‡åŽ»ä»…èµ°å¼€å‘æ€
        // debugï¼Œç”Ÿäº§æ—¥å¿—åªå‰© code=1ï¼Œæ— æ³•è¿˜åŽŸå¼‚å¸¸ã€‚ä¸èƒ½åªæŒ‰éžé›¶ code åˆ¤æ–­ï¼šsignal crash
        // å’Œé•¿æœŸè¿è¡Œçš„ Agent è‡ªè¡Œ exit 0 åŒæ ·æ˜¯éžé¢„æœŸé€€å‡ºã€‚
        // å·²æœ‰ç‹¬ç«‹ç”Ÿå‘½å‘¨æœŸäº‹ä»¶ï¼Œæ˜¾å¼æ ‡è®°åŒ…è£…æ—¥å¿—ï¼Œé¿å… Electron å°†å…¶å†è®¡ä¸º JS å¼‚å¸¸ã€‚
        errorLog(
          `ZCode agent process exited unexpectedly${this.processLifecycleReporter ? ` ${ZCODE_AGENT_LIFECYCLE_LOG_MARKER}` : ""}`,
          {
            ...exitContext,
            stderr,
          },
        );
      }
      if (typeof child.pid === "number") {
        this.reportProcessLifecycle((reporter) =>
          reporter.onExit({
            pid: child.pid!,
            provider: ZCODE_AGENT_PROVIDER,
            ...(this.lane ? { lane: this.lane } : {}),
            workspacePath: params.workspacePath,
            exitCode: code,
            signal,
            endedAt,
            terminationKind,
            runtimeReady: managed.readyAt != null,
            ...(terminationReason ? { terminationReason } : {}),
            runtimeGeneration,
            runtimeInstanceId,
            uptimeMs: Math.max(0, endedAt - startedAt),
            stderrLineCount: stderr.lineCount,
            ...(terminationKind === "unexpected" && stderr.tail.length > 0
              ? { stderrTail: stderr.tail }
              : {}),
          }),
        );
      }
    });
    client.onRequestTimeout((event) => {
      if (this.processesByWorkspaceKey.get(workspaceKey) !== managed) {
        return;
      }
      if (event.method === "workspace/cancelGenerateText") {
        warnLog(
          "ZCode agent cancel notification timed out; keeping client (best-effort control plane)",
          {
            workspaceKey,
            method: event.method,
            requestId: event.requestId,
            timeoutMs: event.timeoutMs,
            pid: child.pid,
          },
        );
        return;
      }
      warnLog("ZCode agent request timed out; disposing stale protocol client", {
        workspaceKey,
        method: event.method,
        requestId: event.requestId,
        timeoutMs: event.timeoutMs,
        pid: child.pid,
      });
      this.processesByWorkspaceKey.delete(workspaceKey);
      this.reportRuntimeUnavailable(managed);
      // timeout è¯´æ˜Žåè®®è¯·æ±‚/å“åº”é“¾è·¯å·²ç»ä¸å¯ä¿¡ã€‚æ—§å®žçŽ°åª reject å½“å‰è¯·æ±‚ï¼Œ
      // ä½† child ä»æœª exitï¼ŒåŽç»­åŒ workspace ä¼šç»§ç»­å¤ç”¨å client å¹¶åå¤è¶…æ—¶ã€‚
      // è¿™é‡Œä¸»åŠ¨å›žæ”¶è¿›ç¨‹æ ‘ï¼Œè®©ä¸‹ä¸€æ¬¡ getClient é‡æ–°æ‹‰èµ·å¹²å‡€çš„ app-serverã€‚
      void this.cleanupManagedProcessWithRetry(
        managed,
        "request-timeout",
        "request-timeout",
        "request timeout",
      ).catch(() => undefined);
    });
    client.onClose(() => {
      const wasActiveClient = this.processesByWorkspaceKey.get(workspaceKey) === managed;
      log("ZCode agent protocol client closed", {
        workspaceKey,
        pid: child.pid,
        runtimeIdentity: runtimeIdentity.identity,
        wasActiveClient,
      });
      if (wasActiveClient) {
        this.processesByWorkspaceKey.delete(workspaceKey);
      }
      this.reportRuntimeUnavailable(managed);
      if (this.ownedProcesses.has(managed)) {
        // æ ¹ child çš„ exit ä¸ç­‰äºŽåŒç»„ MCP åŽä»£å·²é€€å‡ºã€‚å³ä½¿ protocol close
        // æ¥è‡ªæ ¹è¿›ç¨‹é€€å‡ºï¼Œä¹Ÿå¿…é¡»æŒ‰åŽŸè¿›ç¨‹ç»„å®Œæˆå¹‚ç­‰å›žæ”¶åŽæ‰èƒ½é‡Šæ”¾ Host æ‰€æœ‰æƒã€‚
        void this.cleanupManagedProcessWithRetry(
          managed,
          "protocol-close",
          "protocol-close",
          "protocol close",
        ).catch(() => undefined);
      }
    });
    return client;
  }

  async getRuntimeIdentity(params: {
    workspacePath: string;
    workspaceIdentity?: string;
  }): Promise<ZCodeAgentRuntimeIdentity> {
    const workspaceKey = resolveWorkspaceKey(params);
    const managed = this.processesByWorkspaceKey.get(workspaceKey);
    // runtime identity æ˜¯æŸ¥è¯¢æŽ¥å£ï¼Œæ—§å®žçŽ°å´å¤ç”¨äº†å¯åŠ¨åž‹ getClientï¼Œ
    // å¯¼è‡´ provider ä¿å­˜ç­‰è¢«åŠ¨æŽ¢æµ‹æŒ‰ workspace æ•°é‡éšå¼ spawn Agent CLIã€‚
    if (!managed || managed.exited || managed.child.killed) {
      throw new Error("ZCode agent runtime identity is unavailable.");
    }
    return managed.runtimeIdentity;
  }

  async canStart(params: {
    workspacePath: string;
    workspaceIdentity?: string;
  }): Promise<{ available: boolean; workspaceKey: string; reason?: string }> {
    const workspaceKey = resolveWorkspaceKey(params);
    try {
      const command = await this.commandResolver({
        ...params,
        ...(this.presentationSurface ? { presentationSurface: this.presentationSurface } : {}),
        workspaceKey,
      });
      return command
        ? { available: true, workspaceKey }
        : {
            available: false,
            workspaceKey,
            reason: "ZCODE_AGENT_SERVER_COMMAND is not configured",
          };
    } catch (error) {
      return {
        available: false,
        workspaceKey,
        reason: error instanceof Error ? error.message : String(error),
      };
    }
  }

  async disposeWorkspace(params: {
    workspacePath: string;
    workspaceIdentity?: string;
  }): Promise<void> {
    const workspaceKey = resolveWorkspaceKey(params);
    this.restartGenerationByWorkspaceKey.set(
      workspaceKey,
      (this.restartGenerationByWorkspaceKey.get(workspaceKey) ?? 0) + 1,
    );
    this.abortPendingStarts(workspaceKey);
    const managed = this.processesByWorkspaceKey.get(workspaceKey);
    this.processesByWorkspaceKey.delete(workspaceKey);
    // dispose ä¸èƒ½æŠŠå°šæœªå®Œæˆçš„ start promise ä»Žè¿½è¸ªè¡¨ä¸­åˆ æŽ‰ã€‚åˆ é™¤ä¼šè®©
    // recovery/UI çš„ä¸‹ä¸€æ¬¡ getClient å†å¼€ä¸€æ¡ spawnï¼Œæ—§ promise éšåŽåˆå¯èƒ½è¶Šè¿‡å¼‚æ­¥
    // resolve å›žå†™è¿›ç¨‹æ± ï¼Œå½¢æˆåŒä¸€ workspace çš„ spawn/dispose é£Žæš´ã€‚ä»£é™…æ£€æŸ¥ä¼šè®©æ—§
    // promise åœ¨çœŸæ­£ spawn å‰å¤±è´¥ï¼Œfinally å†æŒ‰ promise identity æ¸…ç† mapã€‚
    if (managed) {
      // restartWorkspaceProcess åªåº”å›žæ”¶å½“å‰ workspace çš„ agentã€‚
      // ä¸èƒ½å¤ç”¨ disposeAllï¼Œå¦åˆ™ä¼šæŠŠæ•´ä¸ª manager æ ‡è®°ä¸ºå·²å…³é—­ï¼ŒåŽç»­é¦–å‘/é¢„çƒ­æ— æ³•é‡æ–°æ‹‰èµ·ã€‚
      this.reportRuntimeUnavailable(managed);
      await this.cleanupManagedProcessWithRetry(
        managed,
        "workspace-dispose",
        "workspace-dispose-retry",
        "workspace dispose",
      );
    }
  }

  private abortPendingStarts(
    workspaceKey: string,
    reason = new Error("ZCode agent process start was cancelled."),
  ): void {
    const controllers = this.startAdmissionAbortControllersByWorkspaceKey.get(workspaceKey);
    if (!controllers) {
      return;
    }
    for (const controller of controllers) {
      controller.abort(reason);
    }
  }

  private abortAllPendingStarts(
    reason = new Error("ZCode agent process manager is disposed."),
  ): void {
    for (const workspaceKey of this.startAdmissionAbortControllersByWorkspaceKey.keys()) {
      this.abortPendingStarts(workspaceKey, reason);
    }
  }

  disposeAll(): void {
    this.disposed = true;
    this.storageStartupEmitter.dispose();
    this.abortAllPendingStarts();
    for (const managed of this.ownedProcesses) {
      this.recordTerminationIntent(managed, "manager-dispose");
      this.reportRuntimeUnavailable(managed);
      managed.client.dispose();
    }
    this.processesByWorkspaceKey.clear();
    this.startingByWorkspaceKey.clear();
  }

  async disposeAllAndWait(): Promise<void> {
    if (this.disposeAllInFlight) {
      return this.disposeAllInFlight;
    }
    this.disposed = true;
    this.storageStartupEmitter.dispose();
    this.abortAllPendingStarts();

    const managedProcesses = [...this.ownedProcesses];
    for (const managed of managedProcesses) {
      this.reportRuntimeUnavailable(managed);
    }
    this.processesByWorkspaceKey.clear();
    this.startingByWorkspaceKey.clear();

    // app/host é€€å‡ºæ—¶æ—§é€»è¾‘åªåŒæ­¥ dispose clientï¼Œåº•å±‚è¿›ç¨‹æ ‘çš„ SIGKILL å…œåº•
    // ä¾èµ– unref timerï¼Œhost è‡ªå·±é€€å‡ºåŽ timer ä¸ä¼šå†æ‰§è¡Œï¼Œzcode-cli ä¼šæ®‹ç•™ä¸ºå­¤å„¿è¿›ç¨‹ã€‚
    // è¿™é‡Œè®© host å¯ä»¥ç­‰å¾…æ¯ä¸ª workspace çš„ agent è¿›ç¨‹æ ‘å®Œæˆ graceful + force æ¸…ç†ã€‚
    this.disposeAllInFlight = Promise.all(
      managedProcesses.map((managed) => this.cleanupManagedProcessForShutdown(managed)),
    ).then(() => undefined);
    try {
      await this.disposeAllInFlight;
    } finally {
      this.disposeAllInFlight = undefined;
    }
  }
}
