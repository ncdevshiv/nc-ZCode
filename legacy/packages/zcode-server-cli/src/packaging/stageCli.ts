import { spawn } from "node:child_process";
import { createWriteStream } from "node:fs";
import { access, chmod, mkdir, mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import type { ReadableStream as NodeWebReadableStream } from "node:stream/web";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  stageRelease,
  SUPPORTED_SERVER_TARGETS,
  type ServerTarget,
} from "./stage.js";
import { resolveNodeDistBase } from "./nodeDistMirror.js";

const SERVER_RUNTIME_NODE_VERSION = "22.16.0";

function currentServerTarget(): ServerTarget {
  const target = `${process.platform}-${process.arch}`;
  if (!SUPPORTED_SERVER_TARGETS.includes(target as ServerTarget)) {
    throw new Error(`Unsupported ZCode Server target: ${target}`);
  }
  return target as ServerTarget;
}

const log = (...args: unknown[]): void => console.log("[stage]", ...args);

async function pathExists(path: string): Promise<boolean> {
  try {
    await access(path);
    return true;
  } catch {
    return false;
  }
}

async function findRepoRoot(startDir: string): Promise<string> {
  let current = resolve(startDir);
  while (true) {
    if (await pathExists(join(current, "bunfig.toml"))) return current;
    const parent = dirname(current);
    if (parent === current)
      throw new Error("Unable to locate workspace root (bunfig.toml)");
    current = parent;
  }
}

async function runCommand(command: string, args: readonly string[], cwd: string): Promise<void> {
  await new Promise<void>((resolvePromise, rejectPromise) => {
    const child = spawn(command, [...args], { cwd, stdio: ["ignore", "inherit", "inherit"] });
    child.once("error", rejectPromise);
    child.once("exit", (code) => {
      if (code === 0) resolvePromise();
      else
        rejectPromise(new Error(`${command} ${args.join(" ")} exited with code ${code ?? "null"}`));
    });
  });
}

async function downloadFile(url: string, destinationPath: string): Promise<void> {
  const response = await fetch(url, { redirect: "follow" });
  if (!response.ok || !response.body) {
    throw new Error(`Download failed: HTTP ${response.status} (${url})`);
  }
  // DOM fetch Ã§Å¡â€ž ReadableStream Ã¤Â¸Å½ node:stream/web Ã§Å¡â€žÃ¥ÂÅ’Ã¥ÂÂÃ§Â±Â»Ã¥Å¾â€¹Ã¥Å“Â¨ @types/node Ã¤Â¸â€¹Ã¤Â¸ÂÃ¥â€¦Â¼Ã¥Â®Â¹Ã¯Â¼Å’
  // Ã¨Â¿â„¢Ã©â€¡Å’Ã¥ÂÅ¡Ã¤Â¸â‚¬Ã¦Â¬Â¡Ã¦ËœÂ¾Ã¥Â¼ÂÃ¦Â¡Â¥Ã¦Å½Â¥Ã¯Â¼â€ºÃ¨Â¿ÂÃ¨Â¡Å’Ã¦â€”Â¶Ã¥Â¯Â¹Ã¨Â±Â¡Ã¦Å“Â¬Ã¨ÂºÂ«Ã¥Â°Â±Ã¦ËœÂ¯ Node Ã§Å¡â€ž web streamÃ£â‚¬â€š
  const body = response.body as unknown as NodeWebReadableStream<Uint8Array>;
  await pipeline(Readable.fromWeb(body), createWriteStream(destinationPath, { flags: "w" }));
}

/**
 * Ã¥â€¡â€ Ã¥Â¤â€¡Ã§â€ºÂ®Ã¦Â â€¡Ã¥Â¹Â³Ã¥ÂÂ°Ã§Å¡â€ž Node Ã¤ÂºÅ’Ã¨Â¿â€ºÃ¥Ë†Â¶Ã¯Â¼Ë†Ã¥â€ºÂºÃ¥Â®Å¡ v22.16.0Ã¯Â¼â€°Ã£â‚¬â€šÃ¦Å¸Â¥Ã¦â€°Â¾Ã©Â¡ÂºÃ¥ÂºÂÃ¯Â¼Å¡
 * 1. Ã§Å½Â°Ã¦Å“â€°Ã¨Â¿Å“Ã§Â«Â¯Ã¨Âµâ€žÃ¤ÂºÂ§Ã©â€œÂ¾Ã§Å¡â€ž mock-cdn Ã§Â¼â€œÃ¥Â­ËœÃ¯Â¼Ë†Ã©ÂÂ¿Ã¥â€¦ÂÃ©â€¡ÂÃ¥Â¤ÂÃ¤Â¸â€¹Ã¨Â½Â½Ã¯Â¼â€°Ã¯Â¼â€º
 * 2. Ã¦Å“Â¬Ã¥Å’â€¦Ã¨â€¡ÂªÃ¦Å“â€°Ã§Â¼â€œÃ¥Â­ËœÃ¯Â¼â€º
 * 3. Ã¤Â»Å½ Node dist Ã©â€¢Å“Ã¥Æ’ÂÃ¯Â¼Ë†Ã¨Â§Â resolveNodeDistBaseÃ¯Â¼â€°Ã¤Â¸â€¹Ã¨Â½Â½ tar.xz Ã¥Â¹Â¶Ã¨Â§Â£Ã¥â€¡Âº bin/node Ã¥ÂÅ½Ã¥â€ â„¢Ã¥â€¦Â¥Ã¨â€¡ÂªÃ¦Å“â€°Ã§Â¼â€œÃ¥Â­ËœÃ£â‚¬â€š
 */
async function ensureNodeBinary(repoRoot: string, target: ServerTarget): Promise<string> {
  const mockCdnReleasesDir = join(repoRoot, "node_modules/.cache/zcode-server-cli/mock-cdn/releases");
  if (await pathExists(mockCdnReleasesDir)) {
    for (const entry of (await readdir(mockCdnReleasesDir)).sort().reverse()) {
      for (const binaryName of target.startsWith("win32-") ? ["node.exe", "node"] : ["node"]) {
        const candidate = join(mockCdnReleasesDir, entry, "node", target, binaryName);
        if (await pathExists(candidate)) {
          log(`reuse mock-cdn node runtime: ${candidate}`);
          return candidate;
        }
      }
    }
  }

  const nodeVersion = `v${SERVER_RUNTIME_NODE_VERSION}`;
  const isWindows = target.startsWith("win32-");
  const nodeTarget = isWindows ? target.replace(/^win32-/u, "win-") : target;
  const cacheDir = join(
    repoRoot,
    "node_modules/.cache/zcode-server-cli",
    `node-${nodeVersion}-${target}`,
  );
  const cachedBinaryPath = join(cacheDir, isWindows ? "node.exe" : "node");
  if (await pathExists(cachedBinaryPath)) {
    log(`reuse cached node runtime: ${cachedBinaryPath}`);
    return cachedBinaryPath;
  }

  const archiveName = `node-${nodeVersion}-${nodeTarget}.${isWindows ? "zip" : "tar.xz"}`;
  const url = `${resolveNodeDistBase()}/${nodeVersion}/${archiveName}`;
  log(`download node runtime: ${url}`);
  const tempDir = await mkdtemp(join(tmpdir(), "zcode-server-node-"));
  try {
    const archivePath = join(tempDir, archiveName);
    await downloadFile(url, archivePath);
    await mkdir(cacheDir, { recursive: true });
    if (isWindows) {
      await runCommand(
        "tar",
        [
          "-xf",
          archivePath,
          "--strip-components=1",
          "-C",
          cacheDir,
          `node-${nodeVersion}-${nodeTarget}/node.exe`,
        ],
        repoRoot,
      );
    } else {
      await runCommand(
        "tar",
        [
          "-xJf",
          archivePath,
          "--strip-components=2",
          "-C",
          cacheDir,
          `node-${nodeVersion}-${nodeTarget}/bin/node`,
        ],
        repoRoot,
      );
    }
    await chmod(cachedBinaryPath, 0o755);
    return cachedBinaryPath;
  } finally {
    await rm(tempDir, { force: true, recursive: true });
  }
}

async function ensureAgentBundle(repoRoot: string, skipBuild: boolean): Promise<string> {
  const bundlePath = join(repoRoot, "apps/zcode-cli/packages/cli/dist/zcode.cjs");
  if (await pathExists(bundlePath)) return bundlePath;
  if (skipBuild) {
    throw new Error(`Agent bundle missing: ${bundlePath} (remove --skip-agent-build to build it)`);
  }
  log("agent bundle missing, building via scripts/build-desktop-agent-cli.mjs");
  await runCommand(
    process.execPath,
    [join(repoRoot, "scripts/build-desktop-agent-cli.mjs")],
    repoRoot,
  );
  if (!(await pathExists(bundlePath))) {
    throw new Error(`Agent bundle still missing after build: ${bundlePath}`);
  }
  return bundlePath;
}

export async function resolveNativeToolsDir(
  repoRoot: string,
  target: ServerTarget,
): Promise<string> {
  // Ã¨Â¿Å“Ã§Â«Â¯ macOS Ã¨Âµâ€žÃ¦ÂºÂÃ¤Â½Â¿Ã§â€Â¨ rg13Ã¯Â¼Å’Ã¤Â¸ÂÃ¨Æ’Â½Ã¤Â»â€¦Ã¥â€¡Â­Ã¦â€“â€¡Ã¤Â»Â¶Ã¥Â­ËœÃ¥Å“Â¨Ã¥Â°Â±Ã¥Â¤ÂÃ§â€Â¨Ã¤Â¸ÂºÃ¦Å“Â¬Ã¥Å“Â°Ã¥Ââ€˜Ã¨Â¡Å’Ã¥Å’â€¦Ã£â‚¬â€š
  // Ã§Â»Å¸Ã¤Â¸â‚¬Ã¨ÂµÂ°Ã§â€ºÂ®Ã¦Â â€¡Ã¥Â¹Â³Ã¥ÂÂ°Ã§Å¡â€žÃ¤Â»â€œÃ¥Âºâ€œÃ¥Â½â€™Ã¦Â¡Â£Ã¦Â Â¡Ã©ÂªÅ’Ã¯Â¼â€ºÃ¨â€¡ÂªÃ¦Å“â€°Ã§Â¼â€œÃ¥Â­ËœÃ¤Â¹Å¸Ã¥Â¿â€¦Ã©Â¡Â»Ã©â‚¬Å¡Ã¨Â¿â€¡Ã§â€°Ë†Ã¦Å“Â¬Ã£â‚¬ÂÃ¥â€œË†Ã¥Â¸Å’Ã¥â€™Å’Ã¦Å¾Â¶Ã¦Å¾â€žÃ¦Â£â‚¬Ã¦Å¸Â¥Ã£â‚¬â€š
  const [platform, arch] = target.split("-");
  const cacheDir = join(repoRoot, "node_modules/.cache/zcode-server-cli", "tools", target);
  log(`prepare local native search target assets: ${target}`);
  await runCommand(
    process.execPath,
    [
      join(repoRoot, "scripts/prepare-native-search-tools.mjs"),
      `--platform=${platform}`,
      `--arch=${arch}`,
      `--output-dir=${cacheDir}`,
    ],
    repoRoot,
  );
  if (!(await pathExists(cacheDir)))
    throw new Error(`Native search tools preparation produced no directory for ${target}`);
  return cacheDir;
}

/**
 * The standalone server core is the native Rust `zcode-server`. A cross-target
 * stage needs a matching artifact, so an explicit `ZCODE_RUST_SERVER_PATH` is
 * required unless the target is the host target.
 */
export async function resolveRustServerBinary(
  repoRoot: string,
  target: ServerTarget,
): Promise<string> {
  const exe = target.startsWith("win32-") ? "zcode-server.exe" : "zcode-server";
  const explicit = process.env.ZCODE_RUST_SERVER_PATH?.trim();
  const candidates =
    target === currentServerTarget()
      ? [
          explicit,
          join(repoRoot, "native/target/release", exe),
          join(repoRoot, "native/target/debug", exe),
        ]
      : [explicit];
  for (const candidate of candidates) {
    if (candidate && (await pathExists(candidate))) return candidate;
  }
  throw new Error(
    `Rust server binary missing for ${target}: set ZCODE_RUST_SERVER_PATH to a ${exe} built for that target`,
  );
}

/** Same resolution rules as the server binary, for the supervisor CLI. */
export async function resolveRustCliBinary(
  repoRoot: string,
  target: ServerTarget,
): Promise<string> {
  const exe = target.startsWith("win32-") ? "zcode-server-cli.exe" : "zcode-server-cli";
  const explicit = process.env.ZCODE_RUST_CLI_PATH?.trim();
  const candidates =
    target === currentServerTarget()
      ? [
          explicit,
          join(repoRoot, "native/target/release", exe),
          join(repoRoot, "native/target/debug", exe),
        ]
      : [explicit];
  for (const candidate of candidates) {
    if (candidate && (await pathExists(candidate))) return candidate;
  }
  throw new Error(
    `Rust server CLI missing for ${target}: set ZCODE_RUST_CLI_PATH to a ${exe} built for that target`,
  );
}

async function resolveWorkspacePackageDirs(repoRoot: string): Promise<Map<string, string>> {
  const map = new Map<string, string>();
  for (const root of [join(repoRoot, "apps/zcode-cli/packages"), join(repoRoot, "packages")]) {
    if (!(await pathExists(root))) continue;
    for (const entry of await readdir(root, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const packageJsonPath = join(root, entry.name, "package.json");
      if (!(await pathExists(packageJsonPath))) continue;
      try {
        const packageJson = JSON.parse(await readFile(packageJsonPath, "utf8")) as {
          name?: string;
        };
        if (packageJson.name) map.set(packageJson.name, join(root, entry.name));
      } catch {
        // Ã©ÂÅ¾ package Ã§â€ºÂ®Ã¥Â½â€¢Ã¤Â¸ÂÃ¥Â½Â±Ã¥â€œÂÃ¥â€¦Â¶Ã¥Â®Æ’ workspace Ã¥Å’â€¦ stagingÃ£â‚¬â€š
      }
    }
  }
  return map;
}

function parseTarget(argv: readonly string[]): ServerTarget {
  const index = argv.indexOf("--target");
  if (index < 0) return currentServerTarget();
  const value = argv[index + 1];
  if (!value || !SUPPORTED_SERVER_TARGETS.includes(value as ServerTarget)) {
    throw new Error(
      `Invalid --target: ${value ?? "<missing>"} (supported: ${SUPPORTED_SERVER_TARGETS.join(", ")})`,
    );
  }
  return value as ServerTarget;
}

async function main(): Promise<void> {
  const argv = process.argv.slice(2);
  const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
  const repoRoot = await findRepoRoot(packageRoot);
  const target = parseTarget(argv);
  // Ã¦Å¾â€žÃ¥Â»ÂºÃ¥ÂÂªÃ¨Â¯Â»Ã¥Ââ€“Ã¥Â¹Â¶Ã©â„¢â€žÃ¥Â¸Â¦Ã¥Â·Â²Ã¦Å“â€°Ã¥Â£Â°Ã¦ËœÅ½Ã¯Â¼Å’Ã¦Â Â¡Ã©ÂªÅ’Ã§â€Â±Ã¦ËœÂ¾Ã¥Â¼ÂÃ¥â€˜Â½Ã¤Â»Â¤Ã¨Â´Å¸Ã¨Â´Â£Ã¯Â¼â€ºÃ¨Â¿ÂÃ¨Â¡Å’Ã¦â€”Â¶ server Ã¤Â¸ÂÃ¤Â¾ÂÃ¨Âµâ€“Ã¤Â»â€œÃ¥Âºâ€œÃ¨â€žÅ¡Ã¦Å“Â¬Ã£â‚¬â€š
  const { readThirdPartyNotices, readNodeNotices } = await import(
    pathToFileURL(join(repoRoot, "scripts/third-party-notices.mjs")).href
  );
  const [thirdParty, nodeNotice] = await Promise.all([
    readThirdPartyNotices(repoRoot),
    readNodeNotices(SERVER_RUNTIME_NODE_VERSION, repoRoot),
  ]);

  const appVersion = (
    JSON.parse(await readFile(join(repoRoot, "package.json"), "utf8")) as { version: string }
  ).version;
  const [agentBundlePath, nodeBinaryPath, rustServerBinaryPath, rustCliBinaryPath] =
    await Promise.all([
      ensureAgentBundle(repoRoot, argv.includes("--skip-agent-build")),
      ensureNodeBinary(repoRoot, target),
      resolveRustServerBinary(repoRoot, target),
      resolveRustCliBinary(repoRoot, target),
    ]);
  const [nativeToolsDir, officialPluginsDir, workspacePackageDirs] = await Promise.all([
    resolveNativeToolsDir(repoRoot, target),
    Promise.resolve(join(repoRoot, "apps/zcode-cli/packages")),
    resolveWorkspacePackageDirs(repoRoot),
  ]);

  const staged = await stageRelease({
    target,
    appVersion,
    agentBundlePath,
    nodeBinaryPath,
    rustServerBinaryPath,
    rustCliBinaryPath,
    notices: {
      thirdParty: thirdParty.toString("utf8"),
      node: nodeNotice.bytes.toString("utf8"),
      nodeSource: JSON.stringify(nodeNotice.source, null, 2) + "\n",
    },
    workspaceNodeModulesDir: join(repoRoot, "node_modules"),
    workspacePackageDirs,
    nativeToolsDir,
    officialPluginsDir,
    outputDir: join(packageRoot, "dist-release"),
    archive: !argv.includes("--no-archive"),
  });

  log(`release dir: ${staged.releaseDir}`);
  if (staged.archivePath) log(`archive: ${staged.archivePath}`);
  log(`packaged dependencies: ${staged.packagedDependencies.join(", ")}`);
}

if (resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) {
  await main();
}
