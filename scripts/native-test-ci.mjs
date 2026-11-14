#!/usr/bin/env node
// CI-oriented native test runner.
//
// Differences from the local tiers:
//   - CARGO_INCREMENTAL=0, matching .cargo/config.toml's CI policy.
//   - On Windows-MSVC, adds `-C link-arg=/DEBUG:NONE` so test binaries do not
//     emit PDBs. `[profile.test] debug = 0` alone still leaves a minimal PDB
//     (measured 2.9-3.1 MB per tiny test target); /DEBUG:NONE removes it.
//
// Usage:
//   node scripts/native-test-ci.mjs [--profile fast] [--package <name>]... [-- <nextest args>]
//
// Spec: specs/native-test-architecture.md

import { spawnSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { setupLld } from "./native-lld.mjs";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const manifestPath = join(repoRoot, "native", "Cargo.toml");

const HELP = `Usage: node scripts/native-test-ci.mjs [options] [-- <nextest args>]

Options:
  --profile <name>    nextest profile to run (default: fast).
  --package <name>    Run only this package; may be repeated.
  --lld               Use the toolchain's rust-lld as lld-link (Windows-MSVC).
  -h, --help          Show this message.

Without --package the whole workspace is selected.`;

function parseArgs(argv) {
  let profile = "fast";
  let lld = false;
  const packages = [];
  const extra = [];

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--profile") {
      profile = argv[++i];
      if (!profile) throw new Error("--profile requires a name");
    } else if (arg.startsWith("--profile=")) {
      profile = arg.slice("--profile=".length);
    } else if (arg === "--package") {
      const name = argv[++i];
      if (!name) throw new Error("--package requires a name");
      packages.push(name);
    } else if (arg.startsWith("--package=")) {
      packages.push(arg.slice("--package=".length));
    } else if (arg === "--lld") {
      lld = true;
    } else if (arg === "--help" || arg === "-h") {
      console.log(HELP);
      process.exit(0);
    } else if (arg === "--") {
      extra.push(...argv.slice(i + 1));
      break;
    } else {
      throw new Error(`unknown argument: ${arg}`);
    }
  }

  return { profile, packages, lld, extra };
}

function ensureNextest(env) {
  const result = spawnSync("cargo", ["nextest", "--version"], {
    cwd: repoRoot,
    encoding: "utf8",
    env,
  });
  if (result.status !== 0) {
    throw new Error("cargo-nextest is not installed. Run: cargo install cargo-nextest --locked");
  }
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const env = { ...process.env, CARGO_INCREMENTAL: "0" };

  if (process.platform === "win32") {
    const flag = "-C link-arg=/DEBUG:NONE";
    env.RUSTFLAGS = env.RUSTFLAGS ? `${env.RUSTFLAGS} ${flag}` : flag;
  }

  if (options.lld) setupLld(env, repoRoot);

  ensureNextest(env);

  const args = ["nextest", "run", "--manifest-path", manifestPath, "--profile", options.profile];

  if (options.packages.length === 0) {
    args.push("--workspace");
  } else {
    for (const name of options.packages) args.push("-p", name);
  }

  // The external tier is defined by the ignored tests; make the flag part of
  // the runner so a CI invocation cannot accidentally run the whole suite
  // serially through the external profile.
  if (options.profile === "external" && !options.extra.includes("--run-ignored")) {
    args.push("--run-ignored", "only");
  }

  args.push(...options.extra);

  console.log(
    `[native-test-ci] profile=${options.profile}; CARGO_INCREMENTAL=0; ` +
      (process.platform === "win32" ? "PDB suppression=on" : "PDB suppression=platform-default") +
      (options.lld ? "; linker=lld" : ""),
  );

  const result = spawnSync("cargo", args, { cwd: repoRoot, stdio: "inherit", env });
  if (result.error) {
    throw new Error(`cargo nextest failed to start: ${result.error.message}`);
  }
  process.exit(result.status ?? 1);
}

try {
  main();
} catch (error) {
  console.error(`[native-test-ci] ${error.message}`);
  process.exit(2);
}
