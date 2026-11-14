/* eslint-disable max-lines -- CLI Ã¥â€¦Â¥Ã¥ÂÂ£Ã©â€ºâ€ Ã¤Â¸Â­Ã§Â¼â€“Ã¦Å½â€™Ã¥Â­ÂÃ¥â€˜Â½Ã¤Â»Â¤Ã¥Ë†â€ Ã¥Ââ€˜Ã¤Â¸Å½Ã¨Â¿â€ºÃ§Â¨â€¹Ã§Â®Â¡Ã§Ââ€ Ã¯Â¼Å’oxfmt Ã¦ÂÂ¢Ã¨Â¡Å’Ã¥ÂÅ½Ã§â€¢Â¥Ã¨Â¶â€¦ 400 Ã¨Â¡Å’Ã¯Â¼Å’Ã¦â€¹â€ Ã¥Ë†â€ Ã¤Â¼Å¡Ã¥â€°Â²Ã¨Â£â€šÃ§Â¼â€“Ã¦Å½â€™Ã¦ÂµÂÃ§Â¨â€¹Ã£â‚¬â€š */
import { fork, spawn, type ChildProcess } from "node:child_process";
import { access, mkdir, readdir, rm, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { dirname, isAbsolute, join } from "node:path";
import { ZCODE_VERSION } from "@zcode/shared";
import {
  serverStatusSchema,
  type ServerStatus,
} from "./contracts.js";
import {
  readRustControlStatus,
  requestRustControl,
  requestRustService,
  resolveRustCliPath,
  runRustCliInteractive,
} from "./runtime/rustControl.js";
import {
  resolveCanonicalServerLayout,
  resolveServerLayout,
} from "./runtime/paths.js";
import { readPersistedStatus, readPersistedStatusDetailed } from "./runtime/statusSnapshot.js";
import { waitForServerStopped } from "./runtime/shutdownWait.js";
export { readPersistedStatus } from "./runtime/statusSnapshot.js";

export interface CliIO {
  stdout?: { write(value: string): void };
  stderr?: { write(value: string): void };
  confirm?: (prompt: string) => Promise<string>;
  legacyDelegate?: (argv: readonly string[]) => Promise<number>;
}

const stdout = (io: CliIO, value: unknown): void =>
  io.stdout?.write(`${typeof value === "string" ? value : JSON.stringify(value)}\n`);
const stderr = (io: CliIO, value: unknown): void =>
  io.stderr?.write(`${value instanceof Error ? value.message : String(value)}\n`);

export function serviceRegistrationEnabled(env: NodeJS.ProcessEnv = process.env): boolean {
  return env.ZCODE_SERVER_SKIP_SERVICE_REGISTRATION !== "1";
}

export function daemonStartupMode(env: NodeJS.ProcessEnv = process.env): "service" | "fallback" {
  return serviceRegistrationEnabled(env) ? "service" : "fallback";
}

export function isRegisteredServiceEntry(args: readonly string[]): boolean {
  return args.includes("--service-entry");
}

export const SERVER_SERVICE_ARGS = ["serve", "--supervisor"] as const;

export function shouldRegisterService(
  daemonRequested: boolean,
  supervisorProcess: boolean,
): boolean {
  return daemonRequested && !supervisorProcess;
}

export async function runServerCli(
  argv: readonly string[],
  io: CliIO = {},
): Promise<number> {
  const json = argv.includes("--json");
  try {
    const parsed = parseServerCliArguments(argv);
    const command = parsed.argv[0];
    if (!command) {
      return await (io.legacyDelegate?.(parsed.argv) ?? delegateLegacyCli(parsed.argv, io));
    }
    // Ã¥ÂÅ’Ã¤Â¸â‚¬Ã§â€°Â©Ã§Ââ€  data-root Ã§Å¡â€žÃ§Â¬Â¦Ã¥ÂÂ·Ã©â€œÂ¾Ã¦Å½Â¥Ã¥Ë†Â«Ã¥ÂÂÃ¤Â¼Å¡Ã¦Â´Â¾Ã§â€Å¸Ã¤Â¸ÂÃ¥ÂÅ’ control endpoint Ã¥â€™Å’ OS service
    // identityÃ£â‚¬â€šÃ§â€Å¸Ã¥â€˜Â½Ã¥â€˜Â¨Ã¦Å“Å¸Ã¥â€˜Â½Ã¤Â»Â¤Ã§Â»Å¸Ã¤Â¸â‚¬Ã¥Å“Â¨ IO Ã¥â€°ÂÃ¦â€Â¶Ã¦â€¢â€º rootÃ¯Â¼Å’Ã©ÂÂ¿Ã¥â€¦ÂÃ§Â¬Â¬Ã¤ÂºÅ’Ã¤Â¸Âª Supervisor Ã§Â»â€¢Ã¨Â¿â€¡Ã¦Å½Â¢Ã¦Âµâ€¹Ã©â€¡ÂÃ¥Â¤ÂÃ¦Â³Â¨Ã¥â€ Å’Ã£â‚¬â€š
    const layout = ["serve", "status", "stop", "restart", "update", "uninstall"].includes(command)
      ? await resolveCanonicalServerLayout(parsed.layout.serverRoot)
      : parsed.layout;
    switch (command) {
      case "serve":
        return await runServe(parsed.argv.slice(1), io, json, layout);
      case "status":
      case "stop":
      case "restart":
        return await runControl(command, io, json, {}, layout);
      case "update":
        return await runRustCliInteractive(layout, [
          "update",
          ...(parsed.argv.includes("--force") ? ["--force"] : []),
          ...(json ? ["--json"] : []),
        ]);
      case "uninstall": {
        // Keep the TS confirmation surface (injectable for tests), then hand the
        // deletion to Rust with the confirmation already satisfied.
        const first = await (io.confirm?.("Type DELETE to uninstall ZCode Server: ") ??
          Promise.resolve(""));
        if (first !== "DELETE") throw new Error("Uninstall cancelled");
        const second = await (io.confirm?.("Type DELETE again to confirm: ") ??
          Promise.resolve(""));
        if (second !== "DELETE") throw new Error("Uninstall cancelled");
        return await runRustCliInteractive(layout, [
          "uninstall",
          "--confirmation",
          "DELETE",
          ...(json ? ["--json"] : []),
        ]);
      }
      default:
        return await (io.legacyDelegate?.(parsed.argv) ?? delegateLegacyCli(parsed.argv, io));
    }
  } catch (error: unknown) {
    if (json)
      stdout(io, { ok: false, error: error instanceof Error ? error.message : String(error) });
    else stderr(io, error);
    return 1;
  }
}

function parseServerCliArguments(argv: readonly string[]): {
  argv: readonly string[];
  layout: ReturnType<typeof resolveServerLayout>;
} {
  const rootOptionIndexes = argv.flatMap((value, index) =>
    value === "--server-root" ? [index] : [],
  );
  if (rootOptionIndexes.length > 1) throw new Error("--server-root may only be specified once");
  const rootOptionIndex = rootOptionIndexes[0];
  if (rootOptionIndex === undefined) return { argv, layout: resolveServerLayout() };
  const serverRoot = argv[rootOptionIndex + 1];
  if (!serverRoot) throw new Error("--server-root requires an absolute path");
  if (!isAbsolute(serverRoot)) throw new Error("--server-root must be an absolute path");
  return {
    argv: argv.filter(
      (_value, index) => index !== rootOptionIndex && index !== rootOptionIndex + 1,
    ),
    layout: resolveServerLayout(serverRoot),
  };
}

async function runServe(
  args: readonly string[],
  io: CliIO,
  json: boolean,
  layout: ReturnType<typeof resolveServerLayout>,
): Promise<number> {
  const daemonRequested = args.includes("--daemon");
  const supervisorProcess = args.includes("--supervisor");
  if (shouldRegisterService(daemonRequested, supervisorProcess)) {
    const startupMode = daemonStartupMode();
    const legacyCheck =
      startupMode === "service"
        ? ((await requestRustService(layout, ["legacy-check"])) as
            | { present?: boolean }
            | undefined)
        : undefined;
    const legacyIdentityMigration = startupMode === "service" && legacyCheck?.present === true;
    const existing = await readControlStatus(layout, 500);
    if (existing && (existing.state === "ready" || existing.state === "starting")) {
      if ((existing.serviceRegistered && !legacyIdentityMigration) || startupMode === "fallback") {
        if (json) stdout(io, existing);
        else
          stdout(
            io,
            `ZCode Server ${existing.state} at ${existing.host ?? ""}:${existing.port ?? ""}`,
          );
        return 0;
      }
      if (existing.runningTaskCount > 0) {
        throw new Error(
          `Cannot replace fallback daemon while ${existing.runningTaskCount} task(s) are running; stop the server first`,
        );
      }
      // Ã¦â€”Â§ fallback Ã¤Â¼Å¡Ã¦Å’ÂÃ¦Å“â€° data-root lockÃ¯Â¼Å’Ã§â€ºÂ´Ã¦Å½Â¥Ã¦Â³Â¨Ã¥â€ Å’Ã¥Â¹Â¶Ã¥ÂÂ¯Ã¥Å Â¨ OS service Ã¥ÂÂªÃ¨Æ’Â½
      // Ã¦â€¹â€°Ã¨ÂµÂ·Ã¤Â¸â‚¬Ã¤Â¸ÂªÃ§Â«â€¹Ã¥ÂÂ³Ã©â€ÂÃ¥â€ Â²Ã§ÂªÂÃ§Å¡â€ž SupervisorÃ£â‚¬â€šÃ§Â©ÂºÃ©â€”Â²Ã¦â€”Â¶Ã¥â€¦Ë†Ã¦â€Â¶Ã¥ÂÂ£ fallbackÃ¯Â¼Å’Ã¥â€ ÂÃ©â€¡ÂÃ¨Â¯â€¢Ã§Å“Å¸Ã¥Â®Å¾Ã¦Â³Â¨Ã¥â€ Å’Ã£â‚¬â€š
      const persistedBeforeStop = await readPersistedStatusDetailed(layout);
      if (persistedBeforeStop.state === "invalid" || persistedBeforeStop.state === "unreadable") {
        throw new Error("Cannot verify fallback Server status before migration");
      }
      const stopBaselineUpdatedAt = persistedBeforeStop.status?.updatedAt ?? 0;
      await requestRustControl(layout, "stop");
      await waitForServerStopped(layout, stopBaselineUpdatedAt, true);
    }
    const baselineUpdatedAt = (await readPersistedStatus(layout))?.updatedAt ?? 0;
    let serviceStarted = false;
    let childEarlyExit: { code: number | null; signal: NodeJS.Signals | null } | undefined;
    if (startupMode === "service") {
      await requestRustService(layout, [
        "register",
        "--bootstrap-command",
        process.execPath,
        "--bootstrap-entry",
        process.argv[1] ?? fileURLToPath(import.meta.url),
      ]);
      serviceStarted = true;
    }
    if (!serviceStarted) {
      const child = spawn(
        resolveRustCliPath(),
        ["run", "--server-root", layout.serverRoot, "--version", ZCODE_VERSION],
        {
          detached: true,
          stdio: "ignore",
          env: {
            ...process.env,
            ZCODE_DATA_BASE_DIR: layout.dataBaseDir,
          },
          windowsHide: true,
        },
      );
      child.unref();
      child.once("exit", (code, signal) => {
        childEarlyExit = { code, signal };
      });
    }
    const started = await waitForPersistedStatus(
      layout,
      "ready",
      baselineUpdatedAt,
      () => {
        if (childEarlyExit) {
          throw new Error(
            `ZCode Server daemon exited before ready (code=${childEarlyExit.code ?? "null"} signal=${childEarlyExit.signal ?? "none"}); check ${layout.statusFile} for details`,
          );
        }
      },
      serviceStarted,
    );
    if (json) stdout(io, started);
    else stdout(io, `ZCode Server ${started.state} at ${started.host ?? ""}:${started.port ?? ""}`);
    process.stdin.pause();
    process.stdin.destroy();
    return 0;
  }
  const serviceRegistered = supervisorProcess && isRegisteredServiceEntry(args);
  const child = spawn(
    resolveRustCliPath(),
    [
      "run",
      "--server-root",
      layout.serverRoot,
      "--version",
      ZCODE_VERSION,
      ...(serviceRegistered ? ["--service-registered"] : []),
    ],
    {
      env: { ...process.env, ZCODE_DATA_BASE_DIR: layout.dataBaseDir },
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
    },
  );
  child.stderr?.on("data", (chunk: Buffer) => process.stderr.write(chunk));
  const status = await waitForRustReady(child);
  if (json) stdout(io, status);
  else stdout(io, `ZCode Server ${status.state} at ${status.host ?? ""}:${status.port ?? ""}`);
  await new Promise<void>((resolve) => {
    if (child.exitCode !== null) {
      resolve();
      return;
    }
    child.once("exit", () => resolve());
    if (!serviceRegistered) {
      const finish = () => {
        try {
          child.kill("SIGTERM");
        } catch {
          // already exited
        }
      };
      process.once("SIGINT", finish);
      process.once("SIGTERM", finish);
    }
  });
  return child.exitCode ?? 0;
}

/** Wait for the Rust supervisor's ready line, forwarding any other output. */
function waitForRustReady(child: ChildProcess): Promise<ServerStatus> {
  return new Promise<ServerStatus>((resolve, reject) => {
    let buffer = "";
    let settled = false;
    const timer = setTimeout(() => {
      if (settled) return;
      settled = true;
      try {
        child.kill();
      } catch {
        // already exited
      }
      reject(new Error("Timed out waiting for Server Core ready"));
    }, 20_000);
    child.stdout?.on("data", (chunk: Buffer) => {
      buffer += chunk.toString();
      let newline = buffer.indexOf("\n");
      while (newline >= 0) {
        const line = buffer.slice(0, newline).trim();
        buffer = buffer.slice(newline + 1);
        newline = buffer.indexOf("\n");
        if (line.startsWith("ZCODE-READY ")) {
          try {
            const parsed = serverStatusSchema.parse(
              JSON.parse(line.slice("ZCODE-READY ".length)),
            );
            settled = true;
            clearTimeout(timer);
            resolve(parsed);
          } catch (error) {
            settled = true;
            clearTimeout(timer);
            reject(error);
          }
        } else if (line) {
          process.stdout.write(`${line}\n`);
        }
      }
    });
    child.once("exit", (code, signal) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      reject(
        new Error(
          `ZCode Server exited before ready (code=${code ?? "null"} signal=${signal ?? "none"}); check the supervisor log for details`,
        ),
      );
    });
  });
}

async function runControl(
  command: string,
  io: CliIO,
  json: boolean,
  extra: Record<string, unknown> = {},
  layout = resolveServerLayout(),
): Promise<number> {
  // The Rust supervisor owns status/stop/update control now; its CLI also
  // implements the persisted-status fallback for status/stop.
  const result = await requestRustControl(layout, command, extra);
  if (json) stdout(io, result);
  else stdout(io, result ?? "ok");
  return 0;
}

async function waitForPersistedStatus(
  layout: ReturnType<typeof resolveServerLayout>,
  expectedState: "ready" | "stopped",
  minUpdatedAt = 0,
  assertStillWaiting?: () => void,
  expectedServiceRegistered?: boolean,
): Promise<ServerStatus> {
  const deadline = Date.now() + 10_000;
  while (Date.now() < deadline) {
    const status = await readPersistedStatus(layout);
    if (
      status?.state === expectedState &&
      status.updatedAt > minUpdatedAt &&
      (expectedServiceRegistered === undefined ||
        status.serviceRegistered === expectedServiceRegistered)
    )
      return status;
    assertStillWaiting?.();
    await new Promise<void>((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`Timed out waiting for Server ${expectedState}`);
}

async function readControlStatus(
  layout: ReturnType<typeof resolveServerLayout>,
  _timeoutMs: number,
): Promise<ServerStatus | null> {
  return await readRustControlStatus(layout);
}

async function delegateLegacyCli(argv: readonly string[], io: CliIO): Promise<number> {
  const candidate =
    process.env.ZCODE_LEGACY_CLI_ENTRY?.trim() ||
    join(dirname(fileURLToPath(import.meta.url)), "zcode.cjs");
  try {
    await access(candidate);
  } catch {
    stdout(io, argv.length ? `Unknown command: ${argv[0]}` : "ZCode TUI");
    return argv.length ? 1 : 0;
  }
  const child = fork(candidate, [...argv], { stdio: "inherit" });
  return await new Promise<number>((resolve) => child.once("exit", (code) => resolve(code ?? 1)));
}
