#!/usr/bin/env node
// Affected-package selection for the native workspace.
//
// Maps changed files under native/crates/<crate> to workspace packages, then
// walks the reverse dependency graph so a change to a library also runs the
// tests of every workspace crate that depends on it (including dev-deps).
//
// Any change outside native/, or to workspace-level manifests/config, selects
// every workspace package. The result is therefore safe to use as a fast local
// pre-check, but it does not replace the full release gate.
//
// Usage:
//   node scripts/native-affected.mjs --list
//   node scripts/native-affected.mjs [--base origin/main] [--profile fast] [-- <nextest args>]
//
// Spec: specs/native-test-architecture.md

import { spawnSync } from "node:child_process";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const nativeRoot = join(repoRoot, "native");
const manifestPath = join(nativeRoot, "Cargo.toml");

const HELP = `Usage: node scripts/native-affected.mjs [options] [-- <nextest args>]

Options:
  --base <git-ref>   Also include files changed between <ref> and HEAD.
  --profile <name>   nextest profile to run (default: fast).
  --list             Print the affected package names and exit.
  -h, --help         Show this message.

Anything after -- is passed through to cargo nextest run.`;

function parseArgs(argv) {
  let base = null;
  let profile = "fast";
  let list = false;
  const extra = [];

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--base") {
      base = argv[++i];
      if (!base) throw new Error("--base requires a git ref");
    } else if (arg.startsWith("--base=")) {
      base = arg.slice("--base=".length);
    } else if (arg === "--profile") {
      profile = argv[++i];
      if (!profile) throw new Error("--profile requires a name");
    } else if (arg.startsWith("--profile=")) {
      profile = arg.slice("--profile=".length);
    } else if (arg === "--list") {
      list = true;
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

  return { base, profile, list, extra };
}

function run(command, args, { allowFailure = false } = {}) {
  const result = spawnSync(command, args, {
    cwd: repoRoot,
    encoding: "utf8",
    // `cargo metadata` is several MB for this workspace; the default 1 MB
    // buffer fails with ENOBUFS before JSON.parse is reached.
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error) {
    throw new Error(`${command} failed to start: ${result.error.message}`);
  }
  if (!allowFailure && result.status !== 0) {
    const detail = (result.stderr || result.stdout || "").trim();
    throw new Error(
      `${command} ${args.join(" ")} failed (${result.status})${detail ? `:\n${detail}` : ""}`,
    );
  }
  return result;
}

function gitLines(args, options) {
  const result = run("git", args, options);
  if (result.status !== 0) return [];
  return result.stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

function changedFiles(base) {
  const files = new Set([
    ...gitLines(["diff", "--name-only"]),
    ...gitLines(["diff", "--cached", "--name-only"]),
    ...gitLines(["ls-files", "--others", "--exclude-standard"]),
  ]);
  if (base) {
    for (const file of gitLines(["diff", "--name-only", `${base}...HEAD`])) {
      files.add(file);
    }
  }
  return new Set([...files].map((file) => file.replaceAll("\\", "/")));
}

function isInside(parent, child) {
  const rel = relative(parent, child);
  return rel === "" || (!rel.startsWith("..") && !isAbsolute(rel));
}

function isScratchFile(file) {
  if (file.startsWith("native/target/") || file.startsWith("native/tmp/")) return true;
  return /^native\/[^/]+\.(txt|log|err|out)$/.test(file);
}

function loadWorkspace() {
  const result = run("cargo", [
    "metadata",
    "--manifest-path",
    manifestPath,
    "--format-version",
    "1",
    "--locked",
  ]);
  const metadata = JSON.parse(result.stdout);
  const workspaceIds = new Set(metadata.workspace_members);
  const packages = new Map();

  for (const pkg of metadata.packages) {
    if (!workspaceIds.has(pkg.id)) continue;
    packages.set(pkg.id, {
      id: pkg.id,
      name: pkg.name,
      dir: resolve(dirname(pkg.manifest_path)),
    });
  }

  return { metadata, workspaceIds, packages };
}

function selectPackages(files, workspace) {
  if (files.size === 0) return { names: [], reason: "no changed files" };

  const globalPrefixes = [
    "native/Cargo.toml",
    "native/Cargo.lock",
    "native/.cargo/",
    "native/.config/",
    "native/rust-toolchain",
    "rust-toolchain.toml",
  ];

  const allNames = [...workspace.packages.values()].map((pkg) => pkg.name).sort();
  const selected = new Set();
  let all = false;

  for (const file of files) {
    if (isScratchFile(file)) continue;

    if (globalPrefixes.some((prefix) => file === prefix || file.startsWith(prefix))) {
      all = true;
      break;
    }

    // A change outside native/ can affect shared protocol fixtures or the
    // desktop shell. Be conservative and run the whole native workspace.
    if (!file.startsWith("native/")) {
      all = true;
      break;
    }

    let matched = false;
    for (const pkg of workspace.packages.values()) {
      if (isInside(pkg.dir, resolve(repoRoot, file))) {
        selected.add(pkg.id);
        matched = true;
        break;
      }
    }

    // Native files that are not owned by a crate (fixtures, tools, build
    // scripts) can affect any crate. Select everything rather than guess.
    if (!matched) {
      all = true;
      break;
    }
  }

  if (all) return { names: allNames, reason: "workspace-wide change" };

  // Reverse dependency closure: if A changes, every workspace package that
  // depends on A (normal, build, or dev) must be tested too.
  const reverse = new Map();
  for (const node of workspace.metadata.resolve?.nodes ?? []) {
    for (const dep of node.deps ?? []) {
      if (!reverse.has(dep.pkg)) reverse.set(dep.pkg, new Set());
      reverse.get(dep.pkg).add(node.id);
    }
  }

  const queue = [...selected];
  while (queue.length > 0) {
    const id = queue.pop();
    for (const parent of reverse.get(id) ?? []) {
      if (workspace.workspaceIds.has(parent) && !selected.has(parent)) {
        selected.add(parent);
        queue.push(parent);
      }
    }
  }

  const names = [...selected]
    .map((id) => workspace.packages.get(id)?.name)
    .filter(Boolean)
    .sort();

  return { names, reason: `${selected.size} directly affected package(s)` };
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const files = changedFiles(options.base);

  if (files.size === 0) {
    console.log("[native-affected] no changed files; nothing to run.");
    return;
  }

  const workspace = loadWorkspace();
  const { names, reason } = selectPackages(files, workspace);

  if (names.length === 0) {
    console.log("[native-affected] no affected native packages; nothing to run.");
    return;
  }

  console.log(`[native-affected] ${reason}; ${names.length} package(s): ${names.join(", ")}`);

  if (options.list) return;

  const allSelected = names.length === workspace.packages.size;
  const args = ["nextest", "run", "--manifest-path", manifestPath, "--profile", options.profile];

  if (allSelected) {
    args.push("--workspace");
  } else {
    for (const name of names) args.push("-p", name);
  }

  // A subset can legitimately contain no unit tests (for example a
  // service crate with only integration tests). Treat that as success.
  if (!options.extra.some((arg) => arg === "--no-tests" || arg.startsWith("--no-tests="))) {
    args.push("--no-tests=pass");
  }

  args.push(...options.extra);

  const result = spawnSync("cargo", args, { cwd: repoRoot, stdio: "inherit" });
  if (result.error) {
    throw new Error(`cargo nextest failed to start: ${result.error.message}`);
  }
  process.exit(result.status ?? 1);
}

try {
  main();
} catch (error) {
  console.error(`[native-affected] ${error.message}`);
  process.exit(2);
}
