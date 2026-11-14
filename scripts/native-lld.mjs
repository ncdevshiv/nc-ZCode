#!/usr/bin/env node
// Opt-in rust-lld setup for Windows-MSVC.
//
// Rust ships `rust-lld.exe` with the toolchain. lld selects its driver from
// argv[0], so copying it to `lld-link.exe` gives the COFF/MSVC driver. Cargo is
// then pointed at the copy with CARGO_TARGET_<TRIPLE>_LINKER.
//
// This is opt-in because a globally hard-coded linker path would break machines
// without the same toolchain layout. `native:test:ci --lld` and
// `native:test:timings --lld` use it explicitly.
//
// Spec: specs/native-test-architecture.md

import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, statSync } from "node:fs";
import { join } from "node:path";

function rustcValue(args, label) {
  const result = spawnSync("rustc", args, { encoding: "utf8" });
  if (result.status !== 0) {
    throw new Error(`rustc ${label} failed: ${(result.stderr || "").trim()}`);
  }
  return result.stdout.trim();
}

export function setupLld(env, repoRoot) {
  if (process.platform !== "win32") {
    console.warn("[native-lld] --lld is only supported on Windows; ignoring.");
    return env;
  }

  const host = /^host:\s*(\S+)$/m.exec(rustcValue(["-vV"], "host"))?.[1];
  if (!host) throw new Error("could not read the rustc host triple");
  if (!host.includes("windows-msvc")) {
    console.warn(`[native-lld] host ${host} is not Windows-MSVC; ignoring.`);
    return env;
  }

  const key = `CARGO_TARGET_${host.toUpperCase().replaceAll("-", "_")}_LINKER`;
  if (env[key]) return env;

  const sysroot = rustcValue(["--print", "sysroot"], "sysroot");
  const rustLld = join(sysroot, "lib", "rustlib", host, "bin", "rust-lld.exe");
  if (!existsSync(rustLld)) {
    throw new Error(`rust-lld not found at ${rustLld}; update the Rust toolchain or omit --lld`);
  }

  const toolsDir = join(repoRoot, "native", "target", "tools");
  mkdirSync(toolsDir, { recursive: true });
  const lldLink = join(toolsDir, "lld-link.exe");

  if (!existsSync(lldLink) || statSync(lldLink).size !== statSync(rustLld).size) {
    copyFileSync(rustLld, lldLink);
  }

  env[key] = lldLink;
  console.log(`[native-lld] ${key}=${lldLink}`);
  return env;
}
