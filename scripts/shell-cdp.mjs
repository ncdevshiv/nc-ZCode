#!/usr/bin/env node
// Launcher: open the REAL Tauri desktop shell with its WebView2 exposed over CDP so an
// automation client (nc-tools browser / Playwright / agent-browser) can attach, drive
// every control, and screenshot any state for visual confirmation.
//
// Zero Rust changes. WebView2 reads WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, so setting
// --remote-debugging-port=<port> in the shell's environment before spawn exposes CDP on
// loopback. The shell already honors ZCODE_SHELL_PORT (stable app origin, backend.rs:159)
// and ZCODE_WEB_DIST (serve a live dist dir, backend.rs:182), so a frontend fix +
// `vite build` + webview reload shows up WITHOUT a cargo rebuild -- that is what makes the
// analyze->fix->re-verify loop fast.
//
// Security: CDP is bound to loopback only and is enabled ONLY when this debug launcher is
// run. The normal `startprod.ps1 -Shell` path is untouched (it sets none of these vars).

import { spawn } from "node:child_process";
import { existsSync, statSync } from "node:fs";
import { join } from "node:path";
import {
  fail,
  log,
  nativeSourceStamp,
  parseFlags,
  repoRoot,
  run,
  viteEntry,
  webPackageRoot,
} from "./rust-backend.mjs";

const configuration = "release";

// Shell binary + how to build it (mirrors prod-web.mjs launchShell()).
const SHELL_PACKAGE = "nc-code-shell";
const shellBinary = join(
  repoRoot,
  "native",
  "target",
  configuration,
  process.platform === "win32" ? "zcode-shell.exe" : "zcode-shell",
);
const cargoToml = join(repoRoot, "native", "Cargo.toml");

// CDP is the WebView2 debug endpoint. The shell port must match backend.rs
// DEFAULT_SHELL_PORT so the app origin (and therefore localStorage: theme,
// provider-setup dismissal) is stable across launches.
const DEFAULT_CDP_PORT = 9222;
const DEFAULT_SHELL_PORT = 43117;

async function main() {
  if (process.platform !== "win32") {
    // The CDP env var below is a WebView2 (Windows) mechanism; on other platforms the
    // desktop shell uses WebKit/ChromiumGTK which need a different devtools switch.
    fail("shell-cdp targets Windows (WebView2). On other platforms use web mode instead.");
    return;
  }

  const flags = parseFlags(process.argv.slice(2));
  const cdpPort = Number(flags["cdp-port"] ?? DEFAULT_CDP_PORT);
  const shellPort = Number(flags["shell-port"] ?? DEFAULT_SHELL_PORT);
  // Default to the LIVE dist so the fix loop is `vite build` + webview reload, not a
  // full cargo rebuild. Override with --web-dist <path> if needed.
  const webDist = flags["web-dist"]
    ? String(flags["web-dist"])
    : join(repoRoot, "packages", "web", "dist");

  // 1. Frontend dist. The shell serves whatever ZCODE_WEB_DIST points at, so it must exist.
  const distIndex = join(webDist, "index.html");
  if (!existsSync(distIndex)) {
    if (flags["no-build"]) {
      fail(`web bundle missing: ${distIndex} (rerun without --no-build, or run vite build)`);
      return;
    }
    log("web bundle missing; building frontend (vite build)...");
    const code = await run(process.execPath, [viteEntry, "build"], webPackageRoot);
    if (code !== 0) {
      fail(`vite build failed with exit code ${code}`);
      return;
    }
  }

  // 2. Shell binary. Rebuild when native sources OR the frontend dist are newer than the
  //    binary -- the binary stages the frontend at build.rs time, so a CSS-only change
  //    must also count as stale (same reasoning as prod-web.mjs launchShell).
  let stale = true;
  if (existsSync(shellBinary)) {
    const binaryTime = statSync(shellBinary).mtimeMs;
    const frontendStale = existsSync(distIndex) && statSync(distIndex).mtimeMs > binaryTime;
    stale = (await nativeSourceStamp()) > binaryTime || frontendStale;
  }
  if (stale && !flags["no-build"]) {
    log("building the Tauri shell (release)...");
    const code = await run("cargo", [
      "build",
      "--release",
      "--manifest-path",
      cargoToml,
      "-p",
      SHELL_PACKAGE,
    ]);
    if (code !== 0) {
      fail(`cargo build (${SHELL_PACKAGE}) failed: ${code}`);
      return;
    }
  } else if (existsSync(shellBinary)) {
    log(`reusing ${shellBinary}`);
  }
  if (!existsSync(shellBinary)) {
    fail(`shell binary missing: ${shellBinary} (build it or drop --no-build)`);
    return;
  }

  // 3. Expose the webview over CDP and pin a stable origin + live dist. These MUST be in
  //    the shell's environment BEFORE spawn so WebView2 reads the browser args at
  //    environment-creation time (it creates them lazily on first webview).
  const env = {
    ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${cdpPort}`,
    ZCODE_SHELL_PORT: String(shellPort),
    ZCODE_WEB_DIST: webDist,
  };

  const appOrigin = `http://127.0.0.1:${shellPort}`;
  log(`launching ${shellBinary}`);
  log(`  CDP endpoint: http://127.0.0.1:${cdpPort}   <- attach the browser here`);
  log(`  app origin:   ${appOrigin}/`);
  const shell = spawn(shellBinary, [], { stdio: "inherit", env });

  // 4. Wait for the WebView2 CDP endpoint, then print the exact target to attach to.
  try {
    const version = await waitForJson(`http://127.0.0.1:${cdpPort}/json/version`, 90_000);
    const browserWs = version.webSocketDebuggerUrl;
    log("CDP ready.");
    log(`  browser webSocketDebuggerUrl:`);
    log(`    ${browserWs}`);

    const targets = await waitForJson(`http://127.0.0.1:${cdpPort}/json/list`, 20_000).catch(
      () => [],
    );
    const page = (Array.isArray(targets) ? targets : []).find((t) =>
      (t.url || "").startsWith(appOrigin),
    );
    if (page) {
      log(`  main app page: "${page.title}" -> ${page.url}`);
      log(`  attach with cdpUrl: ${page.webSocketDebuggerUrl || browserWs}`);
    } else {
      log(`  (main app page not listed yet; attach with cdpUrl: ${browserWs})`);
    }
  } catch (error) {
    fail(`CDP never became ready on port ${cdpPort}: ${error.message}`);
  }

  // Stay alive for the shell's lifetime so Ctrl+C tears down both.
  await new Promise((resolve) => {
    shell.on("exit", (code) => {
      log(`zcode-shell exited (code ${code})`);
      resolve();
    });
  });
}

// Poll a CDP HTTP endpoint until it answers with JSON.
async function waitForJson(url, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let lastError = "not attempted";
  while (Date.now() < deadline) {
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(3_000) });
      if (!response.ok) lastError = `HTTP ${response.status}`;
      else return await response.json();
    } catch (error) {
      lastError = error instanceof Error ? error.message : String(error);
    }
    await new Promise((sleep) => setTimeout(sleep, 300));
  }
  throw new Error(`${url} never became ready (${lastError})`);
}

await main();
