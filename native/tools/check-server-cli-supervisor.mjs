// Standalone server CLI supervisor E2E.
//
// Proves the shipped Rust `zcode-server-cli` owns the lifecycle:
//   1. `serve --daemon` starts a detached supervisor and prints a ready status;
//   2. `/api/server-status` reports the same pid and a numeric runningTaskCount;
//   3. `status` reads ready, then `stop` stops the core and `status` becomes stopped;
//   4. killing only the supervisor makes the core exit (stdin watchdog).
//
// Usage: node native/tools/check-server-cli-supervisor.mjs
// Env: ZCODE_RUST_CLI_PATH (defaults to native/target/{debug,release}/zcode-server-cli[.exe])
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
const exe = process.platform === "win32" ? "zcode-server-cli.exe" : "zcode-server-cli";
const cli =
  process.env.ZCODE_RUST_CLI_PATH?.trim() ||
  [
    join(repo, "native", "target", "debug", exe),
    join(repo, "native", "target", "release", exe),
  ].find((candidate) => existsSync(candidate));
if (!cli || !existsSync(cli)) {
  console.error(`[server-cli-e2e] missing Rust CLI (${exe}); build nc-code-server-cli`);
  process.exit(2);
}
const rustServer =
  process.env.ZCODE_RUST_SERVER_PATH?.trim() ||
  [
    join(
      repo,
      "native",
      "target",
      "debug",
      process.platform === "win32" ? "zcode-server.exe" : "zcode-server",
    ),
    join(
      repo,
      "native",
      "target",
      "release",
      process.platform === "win32" ? "zcode-server.exe" : "zcode-server",
    ),
  ].find((candidate) => existsSync(candidate));
if (!rustServer || !existsSync(rustServer)) {
  console.error("[server-cli-e2e] Rust server binary not found");
  process.exit(2);
}

const root = mkdtempSync(join(tmpdir(), "zcode-server-cli-e2e-"));
const env = {
  ...process.env,
  ZCODE_RUST_SERVER_PATH: rustServer,
  ZCODE_SERVER_SKIP_SERVICE_REGISTRATION: "1",
};

function runCli(args) {
  return new Promise((resolvePromise, reject) => {
    const child = spawn(cli, [...args, "--server-root", root], { env, windowsHide: true });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => (stdout += String(chunk)));
    child.stderr.on("data", (chunk) => (stderr += String(chunk)));
    child.on("exit", (code) =>
      setTimeout(() => resolvePromise({ code: code ?? 1, stdout, stderr }), 50),
    );
    child.on("error", reject);
  });
}

function parseStatus(text) {
  const line = text
    .split(/\r?\n/)
    .map((value) => value.trim())
    .filter((value) => value.startsWith("{") && value.includes('"protocolVersion"'))
    .pop();
  if (!line) throw new Error(`no ServerStatus JSON in output: ${text}`);
  return JSON.parse(line);
}

function pidAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

const failures = [];
const check = (condition, message) => {
  if (!condition) failures.push(message);
};

let foreground;
try {
  const serve = await runCli(["serve", "--daemon", "--json"]);
  check(serve.code === 0, `serve --daemon exited ${serve.code}: ${serve.stderr}`);
  const ready = parseStatus(serve.stdout);
  check(ready.state === "ready", `serve did not become ready: ${serve.stdout}`);
  if (ready.state === "ready") {
    check(typeof ready.pid === "number" && ready.pid > 0, "ready.pid missing");
    check(ready.host === "127.0.0.1", `unexpected host: ${ready.host}`);
    check(typeof ready.port === "number" && ready.port > 0, "ready.port missing");

    const response = await fetch(`http://${ready.host}:${ready.port}/api/server-status`);
    const status = await response.json();
    check(response.ok, `server-status HTTP ${response.status}`);
    check(status.pid === ready.pid, `server-status pid ${status.pid} != ${ready.pid}`);
    check(status.runningTaskCount === 0, `unexpected runningTaskCount ${status.runningTaskCount}`);

    // The install marker's installationId is the stable /api/server-info identity.
    const install = JSON.parse(readFileSync(join(root, "install.json"), "utf8"));
    const info = await (await fetch(`http://${ready.host}:${ready.port}/api/server-info`)).json();
    check(
      info.serverId === install.installationId,
      `server-info serverId ${info.serverId} != install ${install.installationId}`,
    );

    const cliStatus = await runCli(["status", "--json"]);
    const parsed = parseStatus(cliStatus.stdout);
    check(cliStatus.code === 0, `status exited ${cliStatus.code}: ${cliStatus.stderr}`);
    check(parsed.state === "ready", `status reported ${parsed.state}`);
    check(parsed.pid === ready.pid, `status pid ${parsed.pid} != ${ready.pid}`);

    const stop = await runCli(["stop", "--json"]);
    check(stop.code === 0, `stop exited ${stop.code}: ${stop.stderr}`);
    const stopDeadline = Date.now() + 15_000;
    let stopped;
    while (Date.now() < stopDeadline) {
      await new Promise((resolvePromise) => setTimeout(resolvePromise, 250));
      const current = await runCli(["status", "--json"]);
      try {
        stopped = parseStatus(current.stdout);
        if (stopped.state === "stopped") break;
      } catch {
        // endpoint is between states
      }
    }
    check(
      stopped?.state === "stopped",
      `status did not become stopped: ${JSON.stringify(stopped)}`,
    );
    check(!pidAlive(ready.pid), `Rust server pid ${ready.pid} is still alive after stop`);
  }

  // Supervisor-death orphan protection: kill only the supervisor process.
  const orphanRoot = mkdtempSync(join(tmpdir(), "zcode-server-cli-orphan-"));
  foreground = spawn(cli, ["serve", "--supervisor", "--server-root", orphanRoot, "--json"], {
    env,
    windowsHide: true,
  });
  let stdout = "";
  foreground.stdout.on("data", (chunk) => (stdout += String(chunk)));
  foreground.stderr.on("data", () => undefined);
  let orphanReady;
  const deadline = Date.now() + 40_000;
  while (Date.now() < deadline) {
    await new Promise((resolvePromise) => setTimeout(resolvePromise, 250));
    try {
      orphanReady = parseStatus(stdout);
      if (orphanReady.state === "ready") break;
    } catch {
      // not printed yet
    }
    if (foreground.exitCode !== null) break;
  }
  check(orphanReady?.state === "ready", `orphan scenario did not become ready: ${stdout}`);
  if (orphanReady?.state === "ready") {
    foreground.kill("SIGKILL");
    const exitDeadline = Date.now() + 20_000;
    let exited = false;
    while (Date.now() < exitDeadline) {
      await new Promise((resolvePromise) => setTimeout(resolvePromise, 250));
      if (!pidAlive(orphanReady.pid)) {
        exited = true;
        break;
      }
    }
    check(exited, `Rust server pid ${orphanReady.pid} survived supervisor death`);
  }
  rmSync(orphanRoot, { recursive: true, force: true });
} catch (error) {
  failures.push(String(error));
} finally {
  if (foreground && foreground.exitCode === null) foreground.kill();
  rmSync(root, { recursive: true, force: true });
}

if (failures.length > 0) {
  console.error(`[server-cli-e2e] FAIL (${failures.length})`);
  for (const failure of failures) console.error(`  - ${failure}`);
  process.exit(1);
}
console.log(
  `[server-cli-e2e] PASS: serve --daemon -> ready -> /api/server-status -> status -> stop -> pid gone; supervisor death -> core exits`,
);
