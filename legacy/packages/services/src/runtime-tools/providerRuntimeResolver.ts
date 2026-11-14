import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { resolve as resolvePath } from "node:path";
import { ZCODE_AGENT_RUNTIME } from "@zcode/shared";

const packagedResourcesPath =
  typeof (process as NodeJS.Process & { resourcesPath?: string }).resourcesPath === "string"
    ? (process as NodeJS.Process & { resourcesPath?: string }).resourcesPath
    : null;

function resolveExistingPath(candidates: Array<string | null | undefined>): string | null {
  for (const candidate of candidates) {
    if (candidate && existsSync(candidate)) {
      return candidate;
    }
  }
  return null;
}

function resolvePlatformScopedBundledAgentRoots(moduleDir?: string): Array<string | null> {
  const platformKey = `${process.platform}-${process.arch}`;
  return [
    resolvePath(process.cwd(), "bundled-agents", platformKey),
    resolvePath(process.cwd(), "packages", "desktop", "bundled-agents", platformKey),
    // dev:web ä¼šç”¨ pnpm --filter @zcode/server dev å¯åŠ¨ï¼Œcwd è½åœ¨ packages/serverã€‚
    // ZCode Agent èµ„æºå¯èƒ½ä½äºŽæ¡Œé¢åŒ…æˆ–ä»“åº“æ ¹çš„ bundled-agents/<platform>ã€‚
    // è¿™é‡Œç»Ÿä¸€è¡¥é½ä»“åº“å†…æ‰€æœ‰å¹³å°åŒ–ç›®å½•å€™é€‰ï¼Œdesktop/web/server å…±äº«ä¸€å¥—è§£æžé“¾è·¯ã€‚
    resolvePath(process.cwd(), "..", "desktop", "bundled-agents", platformKey),
    moduleDir ? resolvePath(moduleDir, "..", "..", "desktop", "bundled-agents", platformKey) : null,
    moduleDir ? resolvePath(moduleDir, "..", "..", "bundled-agents", platformKey) : null,
  ];
}

function resolveLegacyBundledResourceRoots(moduleDir?: string): Array<string | null> {
  return [
    resolvePath(process.cwd(), "bundled-resources"),
    resolvePath(process.cwd(), "packages", "desktop", "bundled-resources"),
    resolvePath(process.cwd(), "..", "desktop", "bundled-resources"),
    moduleDir ? resolvePath(moduleDir, "..", "..", "desktop", "bundled-resources") : null,
    moduleDir ? resolvePath(moduleDir, "..", "..", "bundled-resources") : null,
  ];
}

export function findZCodeAgentRuntimeBinary(): string | null {
  const runtime = ZCODE_AGENT_RUNTIME;
  const entrySegments = runtime.resolveEntrySegments(process.platform);
  const resourceSegments = [runtime.bundledResourceDir, ...entrySegments];
  const envPath = process.env[runtime.binaryEnvVar];
  if (envPath && existsSync(envPath)) {
    return envPath;
  }

  // import.meta.dirname åœ¨æ‰“åŒ…åŽçš„ CJS bundleï¼ˆzcode-server.cjsï¼‰ä¸­æ˜¯ undefinedï¼Œ
  // ç›´æŽ¥ä¼ ç»™ resolvePath ä¼šæŠ¥ "paths[0]" argument must be of type stringã€‚
  // è¿™é‡Œåšç©ºå€¼ä¿æŠ¤ï¼Œåªæœ‰ import.meta.dirname å­˜åœ¨æ—¶æ‰æž„å»ºå¯¹åº”çš„å€™é€‰è·¯å¾„ã€‚
  const moduleDir: string | undefined = import.meta.dirname;
  const platformScopedRoots = resolvePlatformScopedBundledAgentRoots(moduleDir);
  const legacyRoots = resolveLegacyBundledResourceRoots(moduleDir);

  const candidates = [
    packagedResourcesPath ? resolvePath(packagedResourcesPath, ...resourceSegments) : null,
    resolvePath(homedir(), ".zcode", "server", "agents", ...resourceSegments),
    ...platformScopedRoots.map((root) =>
      root ? resolvePath(root, runtime.bundledResourceDir, ...entrySegments) : null,
    ),
    ...legacyRoots.map((root) => (root ? resolvePath(root, ...resourceSegments) : null)),
  ];
  return resolveExistingPath(candidates);
}

/**
 * æŸ¥æ‰¾ agent çš„ JS bundleï¼ˆresources/glm/zcode.cjsï¼‰ã€‚
 * æ¡Œé¢æ‰“åŒ…æ€ç”¨ app å†…ç½®çš„ Electron Node runtime ç›´æŽ¥æ‰§è¡Œè¿™ä¸ª bundleï¼Œä¸å†éšåŒ…å†…ç½®ç‹¬ç«‹ Node äºŒè¿›åˆ¶ã€‚
 * å€™é€‰ç›®å½•ä¸Ž findZCodeAgentRuntimeBinary å®Œå…¨å¹³è¡Œï¼Œåªæ˜¯å…¥å£æ¢æˆå¹³å°æ— å…³çš„ nodeBundleEntryFileã€‚
 * ä¸æŸ¥ GLM_BINARY_PATHâ€”â€”é‚£ä¸ª env æŒ‡å‘åŽŸç”ŸäºŒè¿›åˆ¶ï¼Œè¯­ä¹‰ä¸åŒã€‚
 */
export function findZCodeAgentRuntimeNodeBundle(): string | null {
  const runtime = ZCODE_AGENT_RUNTIME;
  const entrySegments = runtime.resolveNodeBundleSegments();
  const resourceSegments = [runtime.bundledResourceDir, ...entrySegments];

  // ä¸Ž findZCodeAgentRuntimeBinary ä¸€è‡´ï¼Œæ‰“åŒ…åŽçš„ CJS bundle é‡Œ import.meta.dirname ä¸º undefinedï¼Œ
  // è¿™é‡Œåšç©ºå€¼ä¿æŠ¤åŽå†æž„å»ºä»“åº“å†…å€™é€‰è·¯å¾„ã€‚
  const moduleDir: string | undefined = import.meta.dirname;
  const platformScopedRoots = resolvePlatformScopedBundledAgentRoots(moduleDir);
  const legacyRoots = resolveLegacyBundledResourceRoots(moduleDir);

  const candidates = [
    packagedResourcesPath ? resolvePath(packagedResourcesPath, ...resourceSegments) : null,
    resolvePath(homedir(), ".zcode", "server", "agents", ...resourceSegments),
    ...platformScopedRoots.map((root) =>
      root ? resolvePath(root, runtime.bundledResourceDir, ...entrySegments) : null,
    ),
    ...legacyRoots.map((root) => (root ? resolvePath(root, ...resourceSegments) : null)),
  ];
  return resolveExistingPath(candidates);
}
