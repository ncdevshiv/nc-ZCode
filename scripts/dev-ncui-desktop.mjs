// Opt-in launcher for the NC-UI desktop runtime.
//
// Tauri stays the default: this script is only invoked by `dev:desktop:ncui`
// and `build:desktop:ncui`. The staleness check covers the backend crates and
// the read-only NC-UI crates as well as the host crate, so a change to any of
// them rebuilds the binary instead of serving an old embedded backend.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, readdirSync, statSync } from "node:fs";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const buildOnly = process.argv.includes("--build-only");
const profile = buildOnly ? "release" : "debug";
const binaryName = `zcode-ncui-shell${process.platform === "win32" ? ".exe" : ""}`;
const binary = join(repoRoot, "native", "target", profile, binaryName);

function log(message) {
  process.stderr.write(`[ncui-desktop] ${message}\n`);
}

function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: options.cwd ?? repoRoot,
    stdio: "inherit",
    shell: process.platform === "win32" && command === "bun",
  });
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(" ")} exited with ${result.status}`);
  }
}

function newestUnder(root, extensions) {
  let newest = 0;
  const pending = [root];
  while (pending.length > 0) {
    const current = pending.pop();
    if (!existsSync(current)) continue;
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      if (entry.name === "target" || entry.name === "node_modules" || entry.name === ".git") {
        continue;
      }
      const path = join(current, entry.name);
      if (entry.isDirectory()) {
        pending.push(path);
      } else if (extensions.has(extname(entry.name))) {
        newest = Math.max(newest, statSync(path).mtimeMs);
      }
    }
  }
  return newest;
}

function webDistIsStale() {
  const index = join(repoRoot, "packages", "web", "dist", "index.html");
  if (!existsSync(index)) return true;
  const builtAt = statSync(index).mtimeMs;
  return newestUnder(join(repoRoot, "packages", "web", "src"), new Set([".ts", ".tsx", ".css"])) > builtAt;
}

function shellIsStale() {
  if (!existsSync(binary)) return true;
  const builtAt = statSync(binary).mtimeMs;
  const sources = new Set([".rs", ".toml", ".json"]);
  const roots = [
    join(repoRoot, "native", "crates", "nc-code-ncui-shell"),
    join(repoRoot, "native", "crates", "nc-code-app"),
    join(repoRoot, "native", "crates", "nc-code-server"),
    join(repoRoot, "native", "crates", "nc-code-service-core"),
    join(repoRoot, "native", "crates", "nc-code-services-agent"),
    join(repoRoot, "native", "crates", "nc-code-orchestrator"),
    join(repoRoot, "native", "crates", "nc-code-host"),
    resolve(repoRoot, "..", "nc-ui", "crates", "ncui-runtime"),
    resolve(repoRoot, "..", "nc-ui", "crates", "ncui-app"),
    resolve(repoRoot, "..", "nc-ui", "crates", "ncui-core"),
    resolve(repoRoot, "..", "nc-ui", "crates", "ncui-webview"),
    resolve(repoRoot, "..", "nc-ui", "crates", "ncui-webview-wry"),
    resolve(repoRoot, "..", "nc-ui", "crates", "ncui-native"),
  ];
  return roots.some((root) => newestUnder(root, sources) > builtAt);
}

function main() {
  if (webDistIsStale()) {
    log("building the web frontend");
    run("bun", ["run", "--filter", "@zcode/web", "build"]);
  } else {
    log("reusing the current web frontend build");
  }

  if (shellIsStale()) {
    log(`building the host (${profile})`);
    const args = ["build", "--manifest-path", "native/Cargo.toml", "-p", "nc-code-ncui-shell"];
    if (buildOnly) args.push("--release");
    run("cargo", args);
  } else {
    log(`reusing ${binary}`);
  }

  if (buildOnly) {
    log(`built ${binary}`);
    return;
  }
  log(`launching ${binary}`);
  const child = spawn(binary, [], { stdio: "inherit", cwd: repoRoot });
  child.on("exit", (code, signal) => {
    if (signal) process.kill(process.pid, signal);
    else process.exitCode = code ?? 0;
  });
}

try {
  main();
} catch (error) {
  log(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
}
