import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { serverStatusSchema, type ServerStatus } from "../contracts.js";
import type { ServerLayout } from "./paths.js";

/**
 * Bridge to the Rust supervisor CLI (`nc-code-server-cli`).
 *
 * The lifecycle (lock, control endpoint, core supervision, release pointers)
 * lives in Rust; this module only resolves the binary, runs one subcommand and
 * parses its last JSON line. It replaces `ipc/controlClient.ts`.
 */

function executableName(): string {
  return process.platform === "win32" ? "zcode-server-cli.exe" : "zcode-server-cli";
}

export function resolveRustCliPath(): string {
  const exe = executableName();
  const candidates = [
    process.env["ZCODE_RUST_CLI_PATH"]?.trim(),
    join(dirname(fileURLToPath(import.meta.url)), exe),
    join(process.cwd(), "native", "target", "release", exe),
    join(process.cwd(), "native", "target", "debug", exe),
  ].filter((candidate): candidate is string => Boolean(candidate));
  const found = candidates.find((candidate) => existsSync(candidate));
  if (!found) {
    throw new Error(
      `Rust server CLI not found (looked for ${exe}); build nc-code-server-cli or set ZCODE_RUST_CLI_PATH`,
    );
  }
  return found;
}

function runRustCli(
  layout: ServerLayout,
  args: readonly string[],
  timeoutMs = 20_000,
): Promise<string> {
  return new Promise<string>((resolve, reject) => {
    const child = spawn(resolveRustCliPath(), [...args, "--server-root", layout.serverRoot], {
      env: {
        ...process.env,
        ZCODE_DATA_BASE_DIR: layout.dataBaseDir,
      },
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
    });
    let stdoutText = "";
    let stderrText = "";
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error("Rust server CLI request timed out"));
    }, timeoutMs);
    child.stdout.on("data", (chunk: Buffer) => {
      stdoutText += chunk.toString();
    });
    child.stderr.on("data", (chunk: Buffer) => {
      stderrText += chunk.toString();
    });
    child.once("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.once("close", (code) => {
      clearTimeout(timer);
      if (code === 0) resolve(stdoutText);
      else reject(new Error(stderrText.trim() || `Rust server CLI exited with code ${code}`));
    });
  });
}

function parseLastJson(text: string): unknown {
  const lines = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  for (let index = lines.length - 1; index >= 0; index -= 1) {
    try {
      return JSON.parse(lines[index]!) as unknown;
    } catch {
      // not a JSON line
    }
  }
  return undefined;
}

function controlArgs(command: string, extra: Record<string, unknown>): string[] {
  if (command === "apply-update" && extra["force"] === true) return [command, "--force"];
  if (command === "confirm-uninstall") {
    return [command, "--confirmation", String(extra["confirmation"] ?? "")];
  }
  return [command];
}

export async function requestRustControl(
  layout: ServerLayout,
  command: string,
  extra: Record<string, unknown> = {},
): Promise<unknown> {
  const timeoutMs = command === "apply-update" ? 95_000 : 20_000;
  const output = await runRustCli(layout, controlArgs(command, extra), timeoutMs);
  return parseLastJson(output);
}

/** Run a `service` subcommand (register/unregister/legacy-check). */
export async function requestRustService(
  layout: ServerLayout,
  args: readonly string[],
  timeoutMs = 60_000,
): Promise<unknown> {
  return parseLastJson(await runRustCli(layout, ["service", ...args], timeoutMs));
}

/** Run a Rust CLI subcommand with inherited stdio (prompts/output/exit code). */
export function runRustCliInteractive(
  layout: ServerLayout,
  args: readonly string[],
): Promise<number> {
  return new Promise<number>((resolve, reject) => {
    const child = spawn(resolveRustCliPath(), [...args, "--server-root", layout.serverRoot], {
      env: {
        ...process.env,
        ZCODE_DATA_BASE_DIR: layout.dataBaseDir,
      },
      stdio: "inherit",
      windowsHide: true,
    });
    child.once("error", reject);
    child.once("exit", (code, signal) => resolve(code ?? (signal ? 1 : 0)));
  });
}

export async function readRustControlStatus(layout: ServerLayout): Promise<ServerStatus | null> {
  try {
    const output = await runRustCli(layout, ["status"], 10_000);
    const parsed = parseLastJson(output);
    const result = serverStatusSchema.safeParse(parsed);
    return result.success ? result.data : null;
  } catch {
    return null;
  }
}
