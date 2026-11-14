#!/usr/bin/env node
// Measures the two phases that dominate the native test loop: the test build and
// the selected nextest profile. A cold build is the expensive part; a warm test
// run is usually seconds to a few minutes.
//
// Usage:
//   node scripts/native-test-timings.mjs [--profile fast] [--skip-build] [-- <nextest args>]
//
// Output:
//   build: 123.4s
//   test : 45.6s (profile=fast)
//   total: 169.0s
//   build report: native/target/cargo-timings/cargo-timing-....html
//
// Spec: specs/native-test-architecture.md

import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { setupLld } from "./native-lld.mjs";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const manifestPath = join(repoRoot, "native", "Cargo.toml");
const timingsDir = join(repoRoot, "native", "target", "cargo-timings");

const HELP = `Usage: node scripts/native-test-timings.mjs [options] [-- <nextest args>]

Options:
  --profile <name>   nextest profile to run (default: fast).
  --package <name>   Run only this package; may be repeated.
  --skip-build       Do not rebuild test targets; time the test run only.
  --lld              Use the toolchain's rust-lld as lld-link (Windows-MSVC).
  -h, --help         Show this message.

Without --package the whole workspace is selected. Anything after -- is passed
through to cargo nextest run.`;

function parseArgs(argv) {
  let profile = "fast";
  let skipBuild = false;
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
    } else if (arg === "--skip-build") {
      skipBuild = true;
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

  return { profile, packages, skipBuild, lld, extra };
}

function run(command, args, env) {
  const startedAt = Date.now();
  const result = spawnSync(command, args, { cwd: repoRoot, stdio: "inherit", env });
  const elapsedMs = Date.now() - startedAt;
  if (result.error) {
    throw new Error(`${command} failed to start: ${result.error.message}`);
  }
  return { status: result.status ?? 1, elapsedMs };
}

function formatSeconds(ms) {
  return `${(ms / 1000).toFixed(1)}s`;
}

function newestTimingsReport() {
  if (!existsSync(timingsDir)) return null;
  const files = readdirSync(timingsDir)
    .filter((name) => name.endsWith(".html"))
    .map((name) => {
      const path = join(timingsDir, name);
      return { path, mtimeMs: statSync(path).mtimeMs };
    })
    .sort((a, b) => b.mtimeMs - a.mtimeMs);
  return files[0]?.path ?? null;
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
  const env = { ...process.env };
  if (options.lld) setupLld(env, repoRoot);
  ensureNextest(env);

  let buildMs = 0;
  if (!options.skipBuild) {
    console.log("[native-test-timings] building all test targets...");
    const buildArgs = ["build", "--manifest-path", manifestPath, "--tests", "--timings"];
    if (options.packages.length === 0) {
      buildArgs.push("--workspace");
    } else {
      for (const name of options.packages) buildArgs.push("-p", name);
    }

    const build = run("cargo", buildArgs, env);
    buildMs = build.elapsedMs;
    if (build.status !== 0) process.exit(build.status);
  }

  console.log(`[native-test-timings] running nextest profile "${options.profile}"...`);
  const testArgs = [
    "nextest",
    "run",
    "--manifest-path",
    manifestPath,
    "--profile",
    options.profile,
  ];
  if (options.packages.length === 0) {
    testArgs.push("--workspace");
  } else {
    for (const name of options.packages) testArgs.push("-p", name);
  }
  testArgs.push(...options.extra);

  const test = run("cargo", testArgs, env);

  const report = newestTimingsReport();
  console.log("");
  console.log("[native-test-timings]");
  if (!options.skipBuild) console.log(`  build: ${formatSeconds(buildMs)}`);
  console.log(`  test : ${formatSeconds(test.elapsedMs)} (profile=${options.profile})`);
  console.log(`  total: ${formatSeconds(buildMs + test.elapsedMs)}`);
  if (report) console.log(`  build report: ${report}`);
  console.log("  doctests are not included; run `bun run native:test:doc` separately.");

  process.exit(test.status);
}

try {
  main();
} catch (error) {
  console.error(`[native-test-timings] ${error.message}`);
  process.exit(2);
}
