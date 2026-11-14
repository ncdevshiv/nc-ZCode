/* eslint-disable max-lines -- one bridge owns server spawn, local/remote attachments and lifecycle relay; splitting would duplicate connection state. */
/**
 * Rust channel bridge â€” the window host used by Electron.
 *
 * Runs inside the Electron `utilityProcess` fork. It replaces the TS
 * `host/index.ts` runtime: a Rust `zcode-server` (channel wire over WS) becomes
 * the window host, and this bridge byte-forwards each renderer `MessagePort`
 * to a WebSocket on that server.
 *
 * Cutover contract (spec Â§6):
 * - the local port (`init-local`) bridges to `/ws?client_mode=desktop-continuous`;
 * - every remote attachment bridges to
 *   `/ws?remoteSessionId=â€¦&workspacePath=â€¦&workspaceIdentity=â€¦`, so the server
 *   routes every channel on that connection to the remote host (the Rust
 *   equivalent of the Electron scoped service port);
 * - remote connect/bind/dispose/cancel use `/api/remote/*`;
 * - registry lifecycle (`/api/remote/events`) is relayed to main as
 *   `remote-workspace-connection-log` / `remote-workspace-closed`.
 *
 * No TS host is involved: unknown controls reply with the documented failure
 * shape instead of silently succeeding.
 */

import { spawn, type ChildProcess } from "node:child_process";
import { WebSocket } from "ws";
import {
  buildRemoteWorkspaceIdentity,
  HostMessageTypes,
  HostResponseTypes,
  type RemoteTarget,
} from "@zcode/shared";
import { bridgePort } from "./bridgeForward.js";

const { parentPort } = process;
if (!parentPort) {
  throw new Error("rustChannelBridge requires Electron utilityProcess parentPort");
}

type Logger = { info: (...args: unknown[]) => void; warn: (...args: unknown[]) => void };

type AttachmentScope = {
  kind: "remote";
  remoteSessionId: string;
  workspacePath: string;
  workspaceIdentity: string;
};

const logger: Logger = {
  info: (...args: unknown[]) => console.log("[rust-bridge]", ...args),
  warn: (...args: unknown[]) => console.warn("[rust-bridge]", ...args),
};

let server: { proc: ChildProcess; baseUrl: string } | null = null;
let serverPromise: Promise<string> | null = null;
let serverWorkspace: string | undefined;
let stopped = false;

/* eslint-disable max-lines -- one bridge owns server spawn, local/remote attachments and lifecycle relay; splitting would duplicate connection state. */
/** attachmentId â†’ websocket + the remote session it belongs to. */
const attachments = new Map<string, { ws: WebSocket; remoteSessionId?: string }>();
/* eslint-disable max-lines -- one bridge owns server spawn, local/remote attachments and lifecycle relay; splitting would duplicate connection state. */
/** requestId â†’ abort controller for an in-flight `/api/remote/connect`. */
const pendingConnects = new Map<string, AbortController>();

function post(message: unknown): void {
  try {
    parentPort!.postMessage(message);
  } catch (error) {
    logger.warn("postMessage to main failed", error);
  }
}

function reportLog(level: "info" | "warn" | "error", message: string): void {
  post({ type: HostResponseTypes.Log, level, source: "host", message });
  logger.info(message);
}

function normalizeBaseUrl(addr: string): string {
  const trimmed = addr.trim().replace(/\/+$/, "");
  if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) return trimmed;
  return `http://${trimmed}`;
}

/* eslint-disable max-lines -- one bridge owns server spawn, local/remote attachments and lifecycle relay; splitting would duplicate connection state. */
/** Spawn the Rust server once per window host and wait for `LISTENING`. */
async function ensureServer(workspacePath?: string): Promise<string> {
  if (server) return server.baseUrl;
  if (serverPromise) return serverPromise;
  if (workspacePath?.trim()) serverWorkspace = workspacePath.trim();

  const binaryPath = process.env["ZCODE_RUST_SERVER_PATH"]?.trim();
  if (!binaryPath) {
    throw new Error(
      "ZCODE_RUST_SERVER_PATH is required: the Rust host is the default window host (set ZCODE_NATIVE_HOST=0 to opt out)",
    );
  }
  const args = ["--host", "127.0.0.1", "--port", "0"];
  if (serverWorkspace) args.push("--workspace", serverWorkspace);
  const dataDir = process.env["ZCODE_RUST_DATA_DIR"]?.trim();
  if (dataDir) args.push("--data-dir", dataDir);

  const proc = spawn(binaryPath, args, {
    stdio: ["ignore", "pipe", "pipe"],
    env: process.env,
    windowsHide: true,
  });
  serverPromise = new Promise<string>((resolveAddr, rejectAddr) => {
    const timer = setTimeout(
      () => rejectAddr(new Error("Rust server did not print LISTENING within 15s")),
      15_000,
    );
    let buffer = "";
    proc.stdout?.on("data", (chunk: Buffer) => {
      buffer += chunk.toString();
      const match = /LISTENING\s+(\S+)/.exec(buffer);
      if (match?.[1]) {
        clearTimeout(timer);
        const baseUrl = normalizeBaseUrl(match[1]);
        reportLog("info", `Rust server listening at ${baseUrl}`);
        void subscribeLifecycle(baseUrl);
        resolveAddr(baseUrl);
      }
    });
    proc.stderr?.on("data", (chunk: Buffer) => {
      reportLog("info", `server stderr: ${chunk.toString().trim()}`);
    });
    proc.on("error", (error) => {
      clearTimeout(timer);
      rejectAddr(error);
    });
    proc.on("exit", (code, signal) => {
      clearTimeout(timer);
      if (server) {
        reportLog("warn", `Rust server exited (code=${code ?? "null"}, signal=${signal ?? "null"})`);
      }
      rejectAddr(new Error(`Rust server exited early (code=${code ?? "null"})`));
    });
  })
    .then((baseUrl) => {
      if (server || stopped) {
        throw new Error("Rust server was disposed while starting");
      }
      server = { proc, baseUrl };
      return baseUrl;
    })
    .catch((error: unknown) => {
      serverPromise = null;
      try {
        proc.kill();
      } catch {
        /* best effort */
      }
      throw error;
    });
  return serverPromise;
}

function localWsUrl(baseUrl: string): string {
  return `${baseUrl.replace(/^http/, "ws")}/ws?client_mode=desktop-continuous`;
}

function scopedWsUrl(baseUrl: string, scope: AttachmentScope): string {
  const params = new URLSearchParams({
    client_mode: "desktop-continuous",
    remoteSessionId: scope.remoteSessionId,
    workspacePath: scope.workspacePath,
    workspaceIdentity: scope.workspaceIdentity,
  });
  return `${baseUrl.replace(/^http/, "ws")}/ws?${params.toString()}`;
}

/* eslint-disable max-lines -- one bridge owns server spawn, local/remote attachments and lifecycle relay; splitting would duplicate connection state. */
/**
 * Open one WS per renderer port and forward bytes verbatim. A failed connection
 * is logged and the port is closed so RPC fails fast instead of hanging.
 */
function openAttachment(
  url: string,
  port: unknown,
  label: string,
  remoteSessionId?: string,
): WebSocket {
  const ws = new WebSocket(url);
  const attachmentId = label;
  attachments.set(attachmentId, { ws, remoteSessionId });
  ws.on("open", () => {
    logger.info(`bridge ws open (${label})`);
    bridgePort(port as never, ws, (message) => {
      const level = message === "bridge ws closed" ? "info" : "warn";
      if (message === "bridge ws closed") {
        attachments.delete(attachmentId);
      }
      reportLog(level, `${message} (${label})`);
    });
  });
  ws.on("error", (error) => reportLog("warn", `bridge ws error (${label}): ${error.message}`));
  return ws;
}

function closeAttachment(attachmentId: string): void {
  const entry = attachments.get(attachmentId);
  if (!entry) return;
  attachments.delete(attachmentId);
  try {
    entry.ws.close();
  } catch {
    /* best effort */
  }
}

function closeAttachmentsForSession(remoteSessionId: string): void {
  for (const [attachmentId, entry] of Array.from(attachments)) {
    if (entry.remoteSessionId === remoteSessionId) closeAttachment(attachmentId);
  }
}

/* eslint-disable max-lines -- one bridge owns server spawn, local/remote attachments and lifecycle relay; splitting would duplicate connection state. */
/** Relay registry lifecycle (`/api/remote/events`) to the main process. */
async function subscribeLifecycle(baseUrl: string): Promise<void> {
  while (!stopped) {
    try {
      const response = await fetch(`${baseUrl}/api/remote/events`, {
        headers: { accept: "text/event-stream" },
      });
      if (!response.ok || !response.body) {
        throw new Error(`lifecycle stream failed (HTTP ${response.status})`);
      }
      const reader = response.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        let boundary = buffer.indexOf("\n\n");
        while (boundary >= 0) {
          const frame = buffer.slice(0, boundary);
          buffer = buffer.slice(boundary + 2);
          dispatchLifecycleFrame(frame);
          boundary = buffer.indexOf("\n\n");
        }
      }
    } catch (error) {
      if (stopped) return;
      logger.warn("lifecycle stream ended", error);
    }
    if (stopped) return;
    await new Promise((resolve) => setTimeout(resolve, 1_000));
  }
}

function dispatchLifecycleFrame(frame: string): void {
  let event = "message";
  const data: string[] = [];
  for (const line of frame.split(/\r?\n/)) {
    if (line.startsWith("event:")) event = line.slice("event:".length).trim();
    else if (line.startsWith("data:")) data.push(line.slice("data:".length).trim());
  }
  if (data.length === 0) return;
  let payload: Record<string, unknown>;
  try {
    payload = JSON.parse(data.join("\n")) as Record<string, unknown>;
  } catch {
    return;
  }
  const body = (payload["payload"] ?? {}) as Record<string, unknown>;
  if (event === "session-closed") {
    const remoteSessionId = typeof body["sessionId"] === "string" ? body["sessionId"] : "";
    if (!remoteSessionId) return;
    closeAttachmentsForSession(remoteSessionId);
    post({
      type: HostResponseTypes.RemoteWorkspaceClosed,
      remoteSessionId,
      reason: "connection-closed",
      exitCode: typeof body["exitCode"] === "number" ? body["exitCode"] : null,
      signal: typeof body["signal"] === "string" ? body["signal"] : null,
      error: "The remote workspace host exited.",
    });
    return;
  }
  if (event === "connection-log") {
    const requestId = typeof body["requestId"] === "string" ? body["requestId"] : "";
    const message = typeof body["message"] === "string" ? body["message"] : "";
    const level =
      body["level"] === "warn" || body["level"] === "error" ? body["level"] : "info";
    if (!requestId) {
      // No request to correlate: keep it in the host log, not the renderer's
      // per-connect progress surface (whose schema requires a requestId).
      reportLog(level, message);
      return;
    }
    post({
      type: HostResponseTypes.RemoteWorkspaceConnectionLog,
      requestId,
      level,
      message,
    });
  }
}

async function connectRemote(msg: Record<string, unknown>): Promise<void> {
  const requestId = typeof msg["requestId"] === "string" ? msg["requestId"] : "";
  if (!requestId) {
    reportLog("warn", "ConnectRemoteWorkspace without requestId");
    return;
  }
  const target = msg["target"] as RemoteTarget | undefined;
  if (!target || typeof target !== "object") {
    post({
      type: HostResponseTypes.RemoteWorkspaceConnectFailed,
      requestId,
      error: "ConnectRemoteWorkspace requires a target",
    });
    return;
  }
  const workspacePath =
    typeof msg["workspacePath"] === "string" && msg["workspacePath"].trim()
      ? msg["workspacePath"].trim()
      : "/";
  const workspaceIdentity =
    typeof msg["workspaceIdentity"] === "string" && msg["workspaceIdentity"].trim()
      ? msg["workspaceIdentity"].trim()
      : buildRemoteWorkspaceIdentity(workspacePath, target);
  const controller = new AbortController();
  pendingConnects.set(requestId, controller);
  try {
    const baseUrl = await ensureServer(workspacePath);
    const response = await fetch(`${baseUrl}/api/remote/connect`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      signal: controller.signal,
      body: JSON.stringify({ requestId, target, workspacePath, workspaceIdentity }),
    });
    const body = (await response.json()) as {
      remoteSessionId?: string;
      generation?: number;
      error?: string;
    };
    if (!response.ok || !body.remoteSessionId) {
      post({
        type: HostResponseTypes.RemoteWorkspaceConnectFailed,
        requestId,
        error: body.error ?? `Rust remote connect failed (HTTP ${response.status})`,
      });
      return;
    }
    post({
      type: HostResponseTypes.RemoteWorkspaceConnected,
      requestId,
      descriptor: {
        remoteSessionId: body.remoteSessionId,
        target,
        workspacePath,
        workspaceIdentity,
        generation: body.generation ?? 1,
      },
    });
  } catch (error) {
    if (controller.signal.aborted) {
      post({
        type: HostResponseTypes.RemoteWorkspaceConnectFailed,
        requestId,
        error: "connect cancelled",
      });
      return;
    }
    post({
      type: HostResponseTypes.RemoteWorkspaceConnectFailed,
      requestId,
      error: error instanceof Error ? error.message : String(error),
    });
  } finally {
    pendingConnects.delete(requestId);
  }
}

async function disposeRemote(remoteSessionId: string): Promise<void> {
  closeAttachmentsForSession(remoteSessionId);
  if (!server) return;
  try {
    await fetch(`${server.baseUrl}/api/remote/dispose`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ remoteSessionId }),
    });
  } catch (error) {
    reportLog("warn", `remote dispose failed (${remoteSessionId}): ${String(error)}`);
  }
}

async function bindRemoteContext(msg: Record<string, unknown>): Promise<void> {
  const remoteSessionId =
    typeof msg["remoteSessionId"] === "string" ? msg["remoteSessionId"] : "";
  const workspacePath = typeof msg["workspacePath"] === "string" ? msg["workspacePath"] : "";
  const workspaceIdentity =
    typeof msg["workspaceIdentity"] === "string" ? msg["workspaceIdentity"] : "";
  if (!remoteSessionId || !workspacePath || !workspaceIdentity) return;
  if (!server) return;
  try {
    await fetch(`${server.baseUrl}/api/remote/bind`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ remoteSessionId, workspacePath, workspaceIdentity }),
    });
  } catch (error) {
    reportLog("warn", `remote bind failed (${remoteSessionId}): ${String(error)}`);
  }
}

function onMessage(event: {
  data: (Record<string, unknown> & { type?: string }) | undefined;
  ports?: unknown[];
}): void {
  const msg = event.data;
  if (!msg || typeof msg !== "object") return;
  const type = msg["type"];

  if (type === HostMessageTypes.Dispose) {
    stopped = true;
    for (const attachmentId of Array.from(attachments.keys())) closeAttachment(attachmentId);
    for (const controller of pendingConnects.values()) controller.abort();
    pendingConnects.clear();
    // Dispose remote children through the registry before killing the server;
    // a raw process kill does not reap grandchildren (wsl.exe / docker exec).
    const baseUrl = server?.baseUrl;
    const proc = server?.proc;
    server = null;
    void (async () => {
      if (baseUrl) {
        try {
          const response = await fetch(`${baseUrl}/api/remote/sessions`);
          if (response.ok) {
            const sessions = (await response.json()) as Array<{ remoteSessionId?: string }>;
            for (const entry of sessions) {
              if (!entry.remoteSessionId) continue;
              await fetch(`${baseUrl}/api/remote/dispose`, {
                method: "POST",
                headers: { "content-type": "application/json" },
                body: JSON.stringify({ remoteSessionId: entry.remoteSessionId }),
              }).catch(() => undefined);
            }
          }
        } catch {
          /* server already gone */
        }
      }
      try {
        proc?.kill();
      } catch {
        /* best effort */
      }
    })();
    return;
  }

  if (type === HostMessageTypes.InitLocal) {
    const workspacePath =
      (typeof msg["workspacePath"] === "string" ? msg["workspacePath"] : undefined) ??
      (typeof msg["agentSpawnFallbackCwd"] === "string" ? msg["agentSpawnFallbackCwd"] : undefined);
    // Main resolves per-user runtime env (PATH/tool overrides) asynchronously and
    // sends it with init-local. The TS host applied it to agent spawns; the Rust
    // server inherits process.env, so apply it here before the first spawn.
    const patch = msg["runtimeProcessEnvPatch"];
    if (patch && typeof patch === "object") {
      let applied = 0;
      for (const [key, value] of Object.entries(patch as Record<string, unknown>)) {
        if (typeof value !== "string") continue;
        if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) continue;
        process.env[key] = value;
        applied += 1;
      }
      if (applied > 0) reportLog("info", `applied ${applied} runtime env entries`);
    }
    const port = event.ports?.[0];
    const startupId =
      typeof msg["databaseStartupId"] === "string" ? msg["databaseStartupId"] : undefined;
    void ensureServer(workspacePath)
      .then((baseUrl) => {
        // The Rust store is synchronous: once the server is listening, storage is
        // ready. The Electron renderer waits for this state (and otherwise marks a
        // 30s startup timeout), so emit the same contract the TS host produced.
        if (startupId) {
          const now = Date.now();
          post({
            type: HostResponseTypes.DatabaseStartupState,
            state: {
              schemaVersion: 1,
              startupId,
              attemptId: `${startupId}-ready`,
              sequence: 0,
              startedAt: now,
              updatedAt: now,
              phase: "ready",
              databasePhase: "ready",
              migration: { kind: "none", executedCount: 0, committedCount: 0 },
              finalDatabase: true,
              disk: [],
            },
          });
        }
        if (port) {
          openAttachment(localWsUrl(baseUrl), port, "local", undefined);
        }
      })
      .catch((error: unknown) => {
        reportLog(
          "error",
          `Rust host failed to start: ${error instanceof Error ? error.message : String(error)}`,
        );
        post({
          type: HostResponseTypes.Log,
          level: "error",
          source: "host",
          message: `Rust host unavailable: ${error instanceof Error ? error.message : String(error)}`,
        });
      });
    return;
  }

  if (type === HostMessageTypes.AttachServicePort) {
    const attachmentId = typeof msg["attachmentId"] === "string" ? msg["attachmentId"] : "";
    const scope = msg["scope"] as Record<string, unknown> | undefined;
    const port = event.ports?.[0];
    if (!attachmentId || !scope || !port) {
      reportLog("warn", "attach-service-port missing attachmentId/scope/port");
      return;
    }
    if (scope["kind"] !== "remote") {
      // Local scoped ports are not used by the Rust bridge; the local window
      // port is created once by init-local.
      reportLog("warn", `unsupported service-port scope (${String(scope["kind"])})`);
      return;
    }
    const remoteSessionId =
      typeof scope["remoteSessionId"] === "string" ? scope["remoteSessionId"] : "";
    const workspacePath =
      typeof scope["workspacePath"] === "string" ? scope["workspacePath"] : "";
    const workspaceIdentity =
      typeof scope["workspaceIdentity"] === "string" ? scope["workspaceIdentity"] : "";
    if (!remoteSessionId || !workspacePath || !workspaceIdentity) {
      reportLog("warn", "remote attach missing its scope fields");
      return;
    }
    void ensureServer(workspacePath)
      .then((baseUrl) =>
        openAttachment(
          scopedWsUrl(baseUrl, {
            kind: "remote",
            remoteSessionId,
            workspacePath,
            workspaceIdentity,
          }),
          port,
          attachmentId,
          remoteSessionId,
        ),
      )
      .catch((error: unknown) => {
        reportLog(
          "warn",
          `remote attach failed (${attachmentId}): ${error instanceof Error ? error.message : String(error)}`,
        );
      });
    return;
  }

  if (type === HostMessageTypes.DetachServicePort) {
    const attachmentId = typeof msg["attachmentId"] === "string" ? msg["attachmentId"] : "";
    if (attachmentId) closeAttachment(attachmentId);
    return;
  }

  if (type === HostMessageTypes.ConnectRemoteWorkspace) {
    void connectRemote(msg);
    return;
  }

  if (type === HostMessageTypes.CancelRemoteWorkspaceConnect) {
    const requestId = typeof msg["requestId"] === "string" ? msg["requestId"] : "";
    const controller = requestId ? pendingConnects.get(requestId) : undefined;
    controller?.abort();
    return;
  }

  if (type === HostMessageTypes.DisposeRemoteWorkspaceSession) {
    const remoteSessionId =
      typeof msg["remoteSessionId"] === "string" ? msg["remoteSessionId"] : "";
    if (remoteSessionId) void disposeRemote(remoteSessionId);
    return;
  }

  if (type === HostMessageTypes.BindRemoteWorkspaceContext) {
    void bindRemoteContext(msg);
    return;
  }
}

parentPort.on("message", onMessage);
