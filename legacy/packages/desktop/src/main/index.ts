import { createLocalTtftExporter } from "./localTtftExporter.js";
/* eslint-disable max-lines */
import "./desktopEarlyDataBaseDirBootstrap.js";
import "./desktopEarlyChromiumHardwareAccelerationBootstrap.js";
import { powerMonitor, powerSaveBlocker } from "electron";
import { crashCapturePaths } from "./appCrashCaptureBootstrap.js";
import { armsInitPromise } from "./appARMSBootstrap.js";
import {
  onLocalDatabaseStartupReady,
  configureDatabaseStartupQuit,
} from "./databaseStartupRelay.js";
import armsRum from "@arms/rum-electron";
import { createArmsUserIdentitySync } from "./armsUserIdentity.js";
import { ensureDesktopDeviceMidSync } from "./desktopDeviceMid.js";
import {
  createDesktopContextPromptRollout,
  createElectronDesktopContextPromptConfigFetcher,
} from "./desktopContextPromptRollout.js";
import { buildBrowserViewCloseTabNotification } from "./browserView/browserCloseTabNotification.js";
import { BrowserGuestManager } from "./browserView/browserGuestManager.js";
import { createElectronBrowserWebmRecorder } from "./browserView/electronBrowserWebmRecorder.js";
import { installBrowserRestoreBootstrapProtocol } from "./browserView/browserRestoreBootstrapProtocol.js";
import {
  createLocalMediaPreviewPathRegistry,
  installLocalMediaPreviewProtocol,
  registerLocalMediaPreviewScheme,
} from "./localMediaPreviewProtocol.js";
import { createDesktopBrowserScreenshotSurfaceCoordinator } from "./browserView/browserScreenshotSurfaceCoordinatorWiring.js";
import { EMBEDDED_BROWSER_PARTITION } from "./browserDataManager.js";
import { EmbeddedBrowserJavaScriptDialogController } from "./embeddedBrowserJavaScriptDialog.js";
import {
  browserOperationResetsResizeBaseline,
  resolveBrowserOperationTabId,
} from "./browserView/browserOperationIndicator.js";
import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  nativeImage,
  net,
  protocol,
  session,
  webContents,
} from "electron";
import type { UtilityProcess as ElectronUtilityProcess } from "electron";
import { spawn } from "node:child_process";
import { join, resolve } from "node:path";
import { homedir, hostname } from "node:os";
import {
  createCredentialService,
  createSettingService,
  createTelemetryCore,
  createTelemetryMarketingParamsLoader,
  createTelemetryUserIdLoader,
  createTelemetryAuthorizationLoader,
  buildRuntimeProcessEnvPatch,
  captureLoginShellEnvSnapshot,
  getConversationWorkspaceDir,
  getDataBaseDir,
  getZCodeDataRootDir,
  normalizeRuntimeProcessEnv,
  setDataBaseDir,
} from "@zcode/services/node";
import {
  desktopMenuMessageIds,
  type Locale,
  type AppSettings,
  PlatformChannels,
  ZCODE_ENV,
  ZCODE_PRODUCT_FLAVOR,
  DEFAULT_ZCODE_ENDPOINT_ORIGIN,
  DEFAULT_LOCALE,
  ZCODE_VERSION,
  ZCODE_TELEMETRY_ENABLED,
  ZCODE_ARMS_RUM_ENDPOINT,
  buildZCodeEndpointUrls,
  resolveZCodeEndpointOrigin,
  shouldEnableE2ETestBridge,
  type UpdateStatePayload,
  type TelemetryEventPayload,
  HostMessageTypes,
} from "@zcode/shared";
import { logger } from "./logger.js";
import { markMainLaunchAppReady } from "./desktopLaunchMarks.js";
import { createCuaPipFocusRouter, resolveCuaPipWindowKey } from "./cuaPipFocusRouter.js";
import { createDesktopTelemetryFetch } from "./desktopTelemetryFetch.js";
import {
  acknowledgePostUpdateReleaseNotes,
  getAutoUpdaterState,
  hydratePendingPostUpdateReleaseNotes,
  initAutoUpdater,
  onAutoUpdaterStateChanged,
  refreshAutoUpdaterReleaseChannel,
  resolveUpdateFeedSourceFromStartupConfig,
  syncAutoUpdaterStateToWindow,
  syncPostUpdateReleaseNotesToWindow,
  syncReadyUpdateToWindow,
} from "./autoUpdater.js";
import { BroadcastHub } from "./broadcastHub.js";
import { TaskRealtimeBus } from "./taskRealtimeBus.js";
import { createAppLaunchGate } from "./appLaunchGate.js";
import { createAppLaunchCoordinator } from "./appLaunchCoordinator.js";
import { createAppTelemetryRuntime } from "./appTelemetryRuntime.js";
import { createRendererActionTraceBroker } from "./rendererActionTraceBroker.js";
import { createRendererActionTraceExporter } from "./rendererActionTraceExporter.js";
import { registerRendererActionTraceIpc } from "./rendererActionTraceIpc.js";
import { createRendererActionTraceRollout } from "./rendererActionTraceRollout.js";
import {
  resolveAppShutdownPolicy,
  selectAppShutdownPolicy,
  type AppShutdownKind,
} from "./appShutdownPolicy.js";
import { createPrimaryWindowCoordinator } from "./primaryWindowCoordinator.js";
import { createTempTextAttachment } from "./tempTextAttachment.js";
import { flushMainE2ECoverage } from "./e2eCoverage.js";
import { resolveStartupWindowBootstrap, type StartupWindowBootstrap } from "./startupWorkspace.js";
import {
  createStartupDeepLinkConsumptionGate,
  type ExplicitStartupWorkspaceRequest,
  resolveExplicitStartupWorkspaceBootstrap,
} from "./startupWorkspaceDeepLinkGate.js";
import { executeDesktopCommand } from "./desktopCommandHandlers.js";
import { clampDesktopZoomLevel, resolveDesktopZoomLevelFromFactor } from "./desktopZoom.js";
import {
  getDesktopMenuLabel as getDesktopMenuLabelByLocale,
  rebuildApplicationMenu,
  resolveSystemApplicationLocale,
  updateZCodeStdioTapDevMenuState,
} from "./desktopApplicationMenu.js";
import { applyAppIcon } from "./desktopWindowChrome.js";
import { resolveWindowsAppUserModelIdForFlavor } from "../../scripts/desktop-product-identity.mjs";
import type { DesktopWindowSize } from "./desktopWindowSize.js";
import { maybeWarnArchitectureMismatch } from "./desktopArchitectureGuard.js";
import { maybeBlockStartupForForceUpdate } from "./forceUpdateGuard.js";
import { createWindowsDesktopTray, updateWindowsDesktopTrayMenu } from "./desktopTray.js";
import { createWindowsCuaOperationIndicator } from "./windowsCuaOperationIndicator.js";
import {
  configureDockMenu,
  createWindow,
  focusWorkspaceInExistingWindow,
  showCurrentWindowFromDock,
  syncApplicationUnreadBadge,
  handleDesktopWindowCloseRequest,
} from "./desktopWindowLifecycle.js";
import { resolveZCodeBuiltinProviderConfigFilePath } from "./desktopProviderConfig.js";
import {
  getCredentialsDir,
  isDockerDaemonAvailable,
  listSSHConfigAliases,
  listAvailableDockerContainers,
  listAvailableWSLDistros,
  loadHostProcessEnvFromLocalFiles,
  resolveBundledGlmBinaryPath,
  resolveRemoteAssetDirs,
  resolveZCodeEndpointEnvBaseOrigin,
  desktopRuntimeEnv,
  runtimeApplicationName,
  runtimeHomePath,
  runtimeSessionDataPath,
  runtimeUserDataPath,
  shouldUseElectronDefaultUserDataPath,
} from "./desktopRuntimeEnv.js";
import {
  disposeHostProcess,
  disposeHostProcessAndWait,
  listDisposingHostProcesses,
  loadWindow,
  spawnHostProcess,
} from "./desktopHostProcess.js";
import { spawnCronScheduler, type CronSchedulerHandle } from "./desktopCronScheduler.js";
import {
  clearOAuthRoutesForWindow,
  handleDeepLink,
  handleOpenWorkspacePath,
  registerDeepLinkProtocol,
  resolveExternalWorkspaceOpenDialogCopy,
} from "./desktopOAuthDeepLink.js";
import { handleSecondInstanceWorkspaceRequest } from "./desktopSecondInstanceDeepLink.js";
import { installFinderOpenFolderWorkflow } from "./desktopFinderOpenFolderWorkflow.js";
import { installWindowsOpenFolderContextMenu } from "./desktopWindowsOpenFolderContextMenu.js";
import {
  createDeepLinkSingleInstanceData,
  extractWorkspaceOpenPath,
  extractDeepLinkUrlFromArgs,
  extractOpenWorkspacePathFromArgs,
  isWorkspaceOpenUrl,
} from "./desktopDeepLinkUrl.js";
import { createRemoteWorkspaceBridgeController } from "./desktopRemoteBridgeController.js";
import {
  reportRemoteConnectionStateChangedToArms,
  reportRemoteDisconnectToArms,
  stopRemoteUsageArmsPeriodicSampling,
} from "./desktopRemoteUsageArmsTelemetry.js";

import {
  listRegisteredHostAgentProcessIds,
  setBrowserUseGuestWebContentsIdsProvider,
} from "./resourceManagerWindow.js";
import { createDesktopHelpConfigReader } from "./desktopHelpConfig.js";
import { registerPlatformIpcHandlers } from "./desktopMainIpcPlatform.js";
import {
  loadCliMcpFromUserDirectory,
  migrateLegacyCommonMcp,
  saveCliMcpToUserDirectory,
} from "./mcpUserDirectory/index.js";
import { registerRemoteIpcHandlers } from "./desktopMainIpcRemote.js";
import {
  configureDesktopStabilityTelemetry,
  getStabilityLifecycleScene,
  notifyStabilityAppExit,
  notifyStabilityLifecycle,
  reportAgentProcessExitToArms,
  reportAgentProcessReadyToArms,
  reportAgentProcessStartToArms,
  reportAgentProcessSpawnErrorToArms,
  reportAgentProcessExceptionToArms,
  registerDesktopStabilityMonitors,
  registerStabilityMainWindow,
  scheduleReportPerfAppStartAfterMainViewReady,
} from "./desktopStabilityTelemetry.js";
import {
  configureDesktopResourceTelemetry,
  registerDesktopResourceTelemetry,
  resolveResourceUsageScene,
  stopDesktopResourceTelemetry,
} from "./desktopResourceTelemetry.js";
import { registerRendererHeapSampleIpc } from "./processResourceRendererHeapSource.js";
import {
  registerDesktopZCodeDataSizeTelemetry,
  stopDesktopZCodeDataSizeTelemetry,
} from "./desktopZCodeDataSizeTelemetry.js";
import { configureDesktopMcpTelemetry, reportMcpTelemetryToArms } from "./desktopMcpTelemetry.js";
import {
  configureDesktopNetworkTelemetry,
  registerDesktopNetworkTelemetry,
  stopDesktopNetworkTelemetry,
} from "./desktopNetworkTelemetry.js";
import { applyDesktopChromiumNetworkPolicies } from "./desktopNetworkPolicy.js";
import { mapZCodeEnvToArmsRumEnv } from "@zcode/shared";
import {
  findWindowsProcessesReferencingResourceMarkers,
  probeWindowsPackagedResourceWritable,
  resolveWindowsPackagedResourceLockMarkers,
  runWindowsUpdateProcessCleanup,
  snapshotWindowsPackagedResources,
  WINDOWS_UPDATE_LOCK_RELEASE_GRACE_MS,
} from "./windowsInstallResourceLocks.js";
import { mainMemoryDiagnosticsRegistry } from "./mainMemoryDiagnostics.js";

registerLocalMediaPreviewScheme(protocol);
const localMediaPreviewPathRegistry = createLocalMediaPreviewPathRegistry();

// e2e ç”± Chromedriver ç®¡ç†è¿œç¨‹è°ƒè¯•ç«¯å£ï¼›å¦‚æžœè¿™é‡Œç»§ç»­å›ºå®šåˆ° 9229ï¼Œ
// ä¼šå’Œå¼€å‘æ€å·²æ‰“å¼€çš„ ZCode Dev æŠ¢ç«¯å£ï¼Œå¯¼è‡´ WebDriver session åˆ›å»ºå‰ç™½å±è¶…æ—¶ã€‚
// ä»…æœ¬åœ°å¼€å‘è¿è¡Œé»˜è®¤å¼€å¯è¿œç¨‹è°ƒè¯•ç«¯å£ï¼Œå¹¶å…è®¸ e2e é€šè¿‡çŽ¯å¢ƒå˜é‡äº¤ç»™ Chromedriver æŽ¥ç®¡ã€‚
if (!app.isPackaged && process.env.ZCODE_DISABLE_FIXED_REMOTE_DEBUGGING_PORT !== "1") {
  app.commandLine.appendSwitch("remote-debugging-port", "9229");
}

app.setName(runtimeApplicationName);
if (runtimeHomePath) {
  app.setPath("home", runtimeHomePath);
}
if (!shouldUseElectronDefaultUserDataPath) {
  if (!runtimeUserDataPath || !runtimeSessionDataPath) {
    throw new Error(
      "Desktop runtime data paths are required when Electron default userData is disabled",
    );
  }
  app.setPath("userData", runtimeUserDataPath);
  app.setPath("sessionData", runtimeSessionDataPath);
}
process.title = runtimeApplicationName;

process.on("unhandledRejection", (reason) => {
  logger.error("unhandledRejection:", reason);
});

const iconPath =
  process.platform === "win32"
    ? app.isPackaged
      ? join(process.resourcesPath, "icon_windows.png")
      : join(import.meta.dirname, "../../build/icon_windows.png")
    : app.isPackaged
      ? join(process.resourcesPath, "icon.png")
      : join(import.meta.dirname, "../../build/icon.png");
const linuxDesktopIntegrationIconPath =
  process.platform === "linux"
    ? app.isPackaged
      ? join(process.resourcesPath, "icon_512x512.png")
      : join(import.meta.dirname, "../../build/icons/512x512.png")
    : iconPath;
let currentApplicationLocale: Locale = DEFAULT_LOCALE;
let closeToTrayOnWindows = true;
// keep-awakeï¼šå…¨å±€å¼€å…³ keepAwakeWhileRunningã€‚æ‰“å¼€åŽä¸»è¿›ç¨‹æŒæœ‰
// powerSaveBlocker("prevent-app-suspension")ï¼Œé˜»æ­¢ç³»ç»Ÿé—²ç½®ä¼‘çœ ï¼ˆé˜²ä¸äº†åˆç›–/æ‰‹åŠ¨ç¡çœ ï¼‰ã€‚
// ä¸å†ç»‘å®šé—²æ—¶ä»»åŠ¡æ´»è·ƒè®¡æ•°â€”â€”è®¾ç½®é¡µã€Œå¸¸è§„ã€ä¸Ž Automations å…¥å£é•œåƒåŒä¸€é…ç½®ã€‚
let keepAwakeWhileRunning = false;
let powerSaveBlockerId: number | null = null;
function reconcileKeepAwakeBlocker(): void {
  const shouldBlock = keepAwakeWhileRunning;
  if (shouldBlock && powerSaveBlockerId === null) {
    powerSaveBlockerId = powerSaveBlocker.start("prevent-app-suspension");
    logger.info(`[keep-awake] powerSaveBlocker started id=${powerSaveBlockerId}`);
  } else if (!shouldBlock && powerSaveBlockerId !== null) {
    try {
      powerSaveBlocker.stop(powerSaveBlockerId);
    } catch {
      // å¿½ç•¥ï¼šid å¯èƒ½å·²å¤±æ•ˆã€‚
    }
    logger.info(`[keep-awake] powerSaveBlocker stopped id=${powerSaveBlockerId}`);
    powerSaveBlockerId = null;
  }
}

const embeddedBrowserDialogController = new EmbeddedBrowserJavaScriptDialogController({
  iconPath,
  getLocale: () => currentApplicationLocale,
  logger,
});
ipcMain.on(PlatformChannels.EmbeddedBrowserJavaScriptDialog, (event, payload: unknown) => {
  event.returnValue = embeddedBrowserDialogController.handleDialogRequest(
    event.sender.id,
    event.senderFrame?.url ?? "",
    payload,
  );
});
// browser-use CDP-on-guest pivotï¼šmain è¿›ç¨‹æŒ‰ key ç®¡ç† `<webview>` guest çš„
// webContents + CDPï¼Œä¸º executor æä¾› ControlledViewã€‚æ‰€æœ‰ execute/attach å‡ºå£éƒ½èµ°è¿™é‡Œã€‚
// BrowserGuestManager è™½æ˜¯ main singletonï¼Œä½† tab owner å¸¦ window/workspace/session/generationï¼›
// create/close åªæŠ•é€’åˆ° owner windowï¼Œç¦æ­¢æ—§çš„å…¨çª—å£å¹¿æ’­é€ æˆè·¨çª—å£ attachã€‚
const browserScreenshotSurfaceCoordinator = createDesktopBrowserScreenshotSurfaceCoordinator({
  fromId: (windowId) => BrowserWindow.fromId(windowId),
  fromWebContentsId: (webContentsId) => webContents.fromId(webContentsId) ?? null,
  log: (message) => logger.debug(message),
  warn: (message) => logger.warn(message),
});
const browserGuestManager = new BrowserGuestManager(
  (msg) => logger.debug(msg),
  undefined,
  (tabId, owner) => {
    const win = owner ? BrowserWindow.fromId(owner.windowId) : null;
    if (win && !win.isDestroyed()) {
      win.webContents.send(
        PlatformChannels.BrowserViewCloseTab,
        buildBrowserViewCloseTabNotification(tabId, owner),
      );
    }
  },
  (tabId, owner) => {
    const win = BrowserWindow.fromId(owner.windowId);
    if (win && !win.isDestroyed()) {
      win.webContents.send(PlatformChannels.BrowserViewReady, {
        workspaceKey: owner.workspaceKey,
        ...(owner.remoteSessionId ? { remoteSessionId: owner.remoteSessionId } : {}),
        sessionId: owner.sessionId,
        tabId,
        browserId: owner.browserId,
        browserGeneration: owner.browserGeneration,
      });
    }
  },
  (visible, owner, tabId) => {
    const win = BrowserWindow.fromId(owner.windowId);
    if (win && !win.isDestroyed()) {
      win.webContents.send(PlatformChannels.BrowserViewVisibility, {
        visible,
        workspaceKey: owner.workspaceKey,
        remoteSessionId: owner.remoteSessionId,
        sessionId: owner.sessionId,
        ...(tabId ? { tabId } : {}),
        browserId: owner.browserId,
        browserGeneration: owner.browserGeneration,
      });
    }
  },
  (viewport, owner, tabId) => {
    const win = BrowserWindow.fromId(owner.windowId);
    if (win && !win.isDestroyed()) {
      win.webContents.send(PlatformChannels.BrowserViewViewportChanged, {
        workspaceKey: owner.workspaceKey,
        ...(owner.remoteSessionId ? { remoteSessionId: owner.remoteSessionId } : {}),
        sessionId: owner.sessionId,
        tabId,
        browserId: owner.browserId,
        browserGeneration: owner.browserGeneration,
        viewport,
      });
    }
  },
  (base64Png, target) => {
    const source = nativeImage.createFromBuffer(Buffer.from(base64Png, "base64"));
    if (source.isEmpty()) return undefined;
    const resized = source.resize({
      width: target.width,
      height: target.height,
      quality: "best",
    });
    if (resized.isEmpty()) return undefined;
    return resized.toPNG().toString("base64");
  },
  browserScreenshotSurfaceCoordinator,
  {
    // Browser shell/pageState ä¸è·¨è¿›ç¨‹æ¢å¤ï¼Œä»¥ä¿æŒâ€œå®Œæ•´é€€å‡ºå³æ¸…ç©ºâ€çš„è¯­ä¹‰ï¼Œ
    // å¹¶é¿å…æ¢å¤çš„ shell ä¸Žæ–° webview é‡å¤ attachã€‚å› æ­¤ä¸æ³¨å…¥ recoveryStoreï¼›
    // è¿›ç¨‹å†… residency äº‹ä»¶ä»ä¿ç•™ç»™çŽ°æœ‰ IPC å…¼å®¹å±‚ã€‚
    onSuspendTabRequested: (payload) => {
      const tabOwner = browserGuestManager.getTabOwner(payload.tabId);
      const win = tabOwner ? BrowserWindow.fromId(tabOwner.windowId) : null;
      if (win && !win.isDestroyed()) {
        win.webContents.send(PlatformChannels.BrowserViewSuspend, payload);
      }
    },
    onRestoreTabRequested: (payload) => {
      const tabOwner = browserGuestManager.getTabOwner(payload.tabId);
      const win = tabOwner ? BrowserWindow.fromId(tabOwner.windowId) : null;
      if (win && !win.isDestroyed()) {
        win.webContents.send(PlatformChannels.BrowserViewRestore, payload);
      }
    },
    onResidencyChanged: (payload) => {
      const tabOwner = browserGuestManager.getTabOwner(payload.tabId);
      const win = tabOwner ? BrowserWindow.fromId(tabOwner.windowId) : null;
      if (win && !win.isDestroyed()) {
        win.webContents.send(PlatformChannels.BrowserViewRestore, payload);
      }
    },
    onRecoveryOrphanCloseRequested: ({ tabId, reason }) => {
      const tabOwner = browserGuestManager.getTabOwner(tabId);
      const win = tabOwner ? BrowserWindow.fromId(tabOwner.windowId) : null;
      if (win && !win.isDestroyed()) {
        win.webContents.send(PlatformChannels.BrowserViewCloseTab, {
          tabId,
          reason,
        });
      }
    },
    warn: (message) => logger.warn(message),
    recording: {
      createRecorder: (input) =>
        createElectronBrowserWebmRecorder(input, (message) => logger.debug(message)),
    },
  },
  // éšè—çª—å£æˆªå›¾çš„é€æ˜Ž presentationï¼šcapture æœŸé—´ showInactive + opacity 0 ä¸»åŠ¨è¦å¸§ã€‚
  (windowId) => BrowserWindow.fromId(windowId),
);
setBrowserUseGuestWebContentsIdsProvider(() => browserGuestManager.listGuestWebContentsIds());

// browser-useï¼šå¸¦è¯Šæ–­æ—¥å¿—åœ°æ‰§è¡Œ browser å‘½ä»¤ï¼ˆä¸¤å¤„ spawnHostProcess wiring å…±ç”¨ï¼‰ã€‚
// æ‰“å…¥å£/å‡ºå£ä¾¿äºŽå®šä½å¡ç‚¹ï¼ˆå¦‚ navigate loadURL æŒ‚èµ·ã€CDP æŠ¥é”™ç­‰ï¼‰ã€‚
// CDP-on-guest pivotï¼šexecute èµ° browserGuestManagerï¼ˆä¸å†ä¼  win â€”â€” guest å·²ç”± attachGuest å…³è”ï¼‰ã€‚
async function runBrowserCommandOnView(params: {
  win: BrowserWindow;
  requestId: string;
  browserId?: string;
  browserGeneration?: number;
  sessionId: string;
  turnId?: string;
  workspaceKey?: string;
  workspacePath?: string;
  workspaceIdentity?: string;
  remoteSessionId?: string;
  clientMode?: "desktop-continuous" | "web-remote-replayable";
  sessionContext?: "live" | "cached";
  command: unknown;
}): Promise<{ ok: boolean; [k: string]: unknown }> {
  const endDialogAutomation = embeddedBrowserDialogController.beginAutomation(params.win.id);
  const command = params.command as { method?: string; tabId?: unknown } | null;
  const method = command?.method ?? "?";
  const workspaceKey =
    params.workspaceIdentity?.trim() ||
    params.workspaceKey ||
    params.workspacePath ||
    params.sessionId;
  const requestedTabId = resolveBrowserOperationTabId(command);
  const resetsResizeBaseline = browserOperationResetsResizeBaseline(command);
  const sendOperation = (tabId: string) => {
    if (params.win.isDestroyed()) return;
    params.win.webContents.send(PlatformChannels.BrowserViewOperation, {
      workspaceKey,
      ...(params.remoteSessionId ? { remoteSessionId: params.remoteSessionId } : {}),
      sessionId: params.sessionId,
      tabId,
      browserId: params.browserId ?? "legacy-iab",
      browserGeneration: params.browserGeneration ?? 0,
      resetsResizeBaseline,
    });
  };
  // äº¤äº’è¯´æ˜Žï¼šç»å¤§å¤šæ•° Tab API éƒ½æ˜¾å¼æºå¸¦ tabIdï¼Œå¯åœ¨å‘½ä»¤çœŸæ­£æ‰§è¡Œå‰äº®èµ·æ“ä½œå›¾æ ‡ï¼›
  // newTab / default-tab å…¼å®¹è°ƒç”¨è¦ç­‰ manager è¿”å›žçœŸå®ž meta.tabId åŽå†è¡¥å‘ï¼Œé¿å…çŒœ tab identityã€‚
  if (requestedTabId) sendOperation(requestedTabId);
  logger.debug(
    `[browser-use] execute start browserId=${params.browserId ?? "legacy-iab"} sessionId=${params.sessionId} method=${method}`,
  );
  try {
    const result = await browserGuestManager.execute(
      {
        requestId: params.requestId,
        browserId: params.browserId ?? "legacy-iab",
        browserGeneration: params.browserGeneration ?? 0,
        windowId: params.win.id,
        workspaceKey,
        sessionId: params.sessionId,
        ...(params.turnId ? { turnId: params.turnId } : {}),
        ...(params.remoteSessionId ? { remoteSessionId: params.remoteSessionId } : {}),
        clientMode: params.clientMode ?? "desktop-continuous",
      },
      params.command as Parameters<typeof browserGuestManager.execute>[1],
    );
    logger.debug(
      `[browser-use] execute done sessionId=${params.sessionId} method=${method} ok=${result.ok} elapsedMs=${(result as { elapsedMs?: number }).elapsedMs ?? "?"}`,
    );
    if (!requestedTabId) {
      const resolvedTabId = resolveBrowserOperationTabId(command, result);
      if (resolvedTabId) sendOperation(resolvedTabId);
    }
    return result;
  } catch (error) {
    logger.error(
      `[browser-use] execute threw sessionId=${params.sessionId} method=${method}:`,
      error,
    );
    throw error;
  } finally {
    endDialogAutomation();
  }
}
let currentDesktopZoomLevel = 0;
let currentDesktopWindowSize: DesktopWindowSize | undefined;
const preloadPath = join(import.meta.dirname, "../preload/index.cjs");
const settingsFile = join(homedir(), ".zcode", "v2", "setting.json");
let activeAppShutdownPolicy = resolveAppShutdownPolicy("normal", process.platform);
let activeAppShutdownKind: AppShutdownKind | null = null;
const WINDOWS_AGENT_FORCE_KILL_TIMEOUT_MS = 2_000;

const broadcastHub = new BroadcastHub();
const taskRealtimeBus = new TaskRealtimeBus({ logger });
// å†…å­˜è¯Šæ–­è®¡æ•°å™¨ï¼šdesktopResourceTelemetry æ¯ 60s collect
// ä¸€æ¬¡å†™ä¸»æ—¥å¿—ã€‚will-download ç›‘å¬æ•°ç”¨äºŽè§‚å¯Ÿå…³çª—åŽ defaultSession æ˜¯å¦æ®‹ç•™ç›‘å¬ã€‚
mainMemoryDiagnosticsRegistry.register("taskBus", () => taskRealtimeBus.collectMemoryDiagnostics());
mainMemoryDiagnosticsRegistry.register("broadcast", () => broadcastHub.collectMemoryDiagnostics());
mainMemoryDiagnosticsRegistry.register("guest", () =>
  browserGuestManager.collectMemoryDiagnostics(),
);
mainMemoryDiagnosticsRegistry.register("app", () => ({
  windows: BrowserWindow.getAllWindows().filter((win) => !win.isDestroyed()).length,
  willDownloadListeners: session.defaultSession.listenerCount("will-download"),
}));
const hostProcessLocalEnv = loadHostProcessEnvFromLocalFiles();
interface RuntimeProcessEnvPreparation {
  patchPromise: Promise<Record<string, string>>;
  fallbackPatch: Record<string, string>;
}

let runtimeProcessEnvPrewarmSequence = 0;
function createRuntimeProcessEnvPreparation(): RuntimeProcessEnvPreparation {
  const prewarmId = ++runtimeProcessEnvPrewarmSequence;
  const startedAt = Date.now();
  // Windows process.env ä¿ç•™ Path çš„åŽŸå§‹å¤§å°å†™ï¼Œå±•å¼€åˆ°æ™®é€šå¯¹è±¡åŽä¸å†å¤§å°å†™ä¸æ•æ„Ÿã€‚
  // dotenv å…ˆåˆå¹¶ã€çœŸå®žè¿›ç¨‹çŽ¯å¢ƒåŽåˆå¹¶ï¼Œå†ç»Ÿä¸€æˆå”¯ä¸€ PATHï¼Œä¿æŒæ—§ Host ç»§æ‰¿çš„ä¼˜å…ˆçº§è¯­ä¹‰ã€‚
  const baseEnv = normalizeRuntimeProcessEnv(
    {
      ...hostProcessLocalEnv,
      ...process.env,
    },
    process.platform,
  );
  const fallbackPatch = buildRuntimeProcessEnvPatch(baseEnv, null, {
    platform: process.platform,
  });
  const patchPromise = captureLoginShellEnvSnapshot({
    baseEnv,
    platform: process.platform,
  }).then(
    (snapshot) => {
      const patch = buildRuntimeProcessEnvPatch(baseEnv, snapshot, {
        platform: process.platform,
      });
      if (process.platform !== "win32" && !snapshot) {
        logger.warn(
          `[startup] login shell env unavailable id=${prewarmId}; using shell-free fallback after ${Date.now() - startedAt}ms`,
        );
        return patch;
      }
      logger.info(
        `[startup] runtime process env prepared asynchronously id=${prewarmId} in ${Date.now() - startedAt}ms`,
      );
      return patch;
    },
    (error) => {
      logger.warn(
        `[startup] runtime process env prewarm failed id=${prewarmId}; using shell-free fallback`,
        error,
      );
      return fallbackPatch;
    },
  );
  return { patchPromise, fallbackPatch };
}

// é¦–çª—åœ¨ Main import æ—¶å°±å¼€å§‹é‡‡é›†ï¼›åŽç»­çª—å£å„è‡ªåˆ·æ–°ï¼Œé¿å…æ°¸ä¹…å¤ç”¨è¿›ç¨‹å¯åŠ¨æ—¶çš„ shell snapshotã€‚
let initialRuntimeProcessEnvPreparation: RuntimeProcessEnvPreparation | null =
  createRuntimeProcessEnvPreparation();
function takeRuntimeProcessEnvPreparation(): RuntimeProcessEnvPreparation {
  const initialPreparation = initialRuntimeProcessEnvPreparation;
  if (initialPreparation) {
    initialRuntimeProcessEnvPreparation = null;
    return initialPreparation;
  }
  return createRuntimeProcessEnvPreparation();
}
const forceQuitRef = { current: false };
const explicitQuitRef = { current: false };
let appQuitPreparationInFlight: Promise<void> | null = null;
let hasPreparedAppQuit = false;
const windowWorkspaceMap = new Map<number, Set<string>>();
const windowTaskRealtimeHostIdMap = new Map<number, string>();
const windowUnreadCountMap = new Map<number, number>();
const windowHostProcessMap = new Map<number, ElectronUtilityProcess>();
const cuaPipFocusRouter = createCuaPipFocusRouter({
  send: (windowId, event) => {
    windowHostProcessMap.get(windowId)?.postMessage({
      type: HostMessageTypes.CuaPipFocusChanged,
      event,
    });
  },
});
const hostRunningTaskCountMap = new Map<ElectronUtilityProcess, number>();
const windowsCuaOperationIndicator = createWindowsCuaOperationIndicator({
  platform: process.platform,
  getLocale: () => currentApplicationLocale,
  logger,
});

// å¸¸é©» cron scheduler è¿›ç¨‹å¥æŸ„ï¼›app ready åŽæ‹‰èµ·ï¼Œé€€å‡ºå‰é”€æ¯ã€‚
let cronScheduler: CronSchedulerHandle | null = null;
// host â†’ main çš„å®šæ—¶ä»»åŠ¡æ´¾å‘ç»“æžœï¼Œè½¬äº¤ç»™ scheduler ç»“ç®—ã€‚ç»æ¨¡å—å˜é‡è½¬å‘ä»¥é¿å… spawn é¡ºåºè€¦åˆã€‚
function forwardCronRunResult(
  result: Parameters<CronSchedulerHandle["handleCronRunResult"]>[0],
): void {
  cronScheduler?.handleCronRunResult(result);
}
function forwardOffPeakRunResult(
  result: Parameters<CronSchedulerHandle["handleOffPeakRunResult"]>[0],
): void {
  cronScheduler?.handleOffPeakRunResult(result);
}
function wakeCronScheduler(automationId: string): void {
  cronScheduler?.wake(automationId);
}
function wakeOffPeakScheduler(offPeakTaskId?: string): void {
  // å¤ç”¨åŒä¸€æ¡ scheduler-wake é€šé“ï¼ˆtick åŒæ—¶è¦†ç›– cron ä¸Ž off-peak åˆ†æ”¯ï¼‰ï¼Œä»…æ—¥å¿—æ ‡ç­¾åŒºåˆ†ã€‚
  cronScheduler?.wake(`offpeak:${offPeakTaskId ?? "sync"}`);
}
// é€‰ä¸€ä¸ªæœ¬åœ° host æ‰§è¡Œæ´¾å‘ï¼šæœ¬æœŸæœ¬åœ° workspace ç”±ä»»ä¸€æœ¬åœ°çª—å£ host çš„ createTask æŒ‰ path æ‹‰èµ·/å¤ç”¨ agentã€‚
function resolveCronDispatchHost(): ElectronUtilityProcess | null {
  const first = windowHostProcessMap.values().next();
  return first.done ? null : first.value;
}
const disposingHostProcessTimers = new WeakMap<
  ElectronUtilityProcess,
  ReturnType<typeof setTimeout>
>();
let updateStatusWindow: BrowserWindow | null = null;
const UPDATE_STATUS_WINDOW_WIDTH = 512;
const UPDATE_STATUS_WINDOW_COMPACT_HEIGHT = 205;
const UPDATE_STATUS_WINDOW_PROGRESS_HEIGHT = 224;
const UPDATE_STATUS_WINDOW_READY_HEIGHT = UPDATE_STATUS_WINDOW_PROGRESS_HEIGHT - 54;
const UPDATE_STATUS_WINDOW_TRAFFIC_LIGHT_POSITION = { x: 10, y: 10 } as const;
const mainSettingService = createSettingService();
const appLaunchGate = createAppLaunchGate();
const appLaunchCoordinator = createAppLaunchCoordinator(appLaunchGate);
const appTelemetryCredentialService = createCredentialService();
async function resolveCurrentZCodeEndpointOrigin() {
  return resolveZCodeEndpointOrigin({
    env: ZCODE_ENV,
    envBaseOrigin: resolveZCodeEndpointEnvBaseOrigin(hostProcessLocalEnv),
    overrideOrigin: (await mainSettingService.get()).zcodeEndpointOrigin,
  });
}
let desktopContextPromptRollout: ReturnType<typeof createDesktopContextPromptRollout> | undefined;
function resolveDesktopContextPromptEnabledForHost(): boolean {
  const rollout = desktopContextPromptRollout;
  if (!rollout) {
    return false;
  }
  // Host åˆ›å»ºæ—¶é¡ºä¾¿è§¦å‘è¿‡æœŸåˆ·æ–°ï¼Œä½†åªè¯»å–å½“å‰å¿«ç…§ï¼›ç½‘ç»œè¯·æ±‚ä¸èƒ½é˜»å¡ž Local/Remote Hostã€‚
  void rollout.refresh();
  return rollout.getSnapshot().enabled;
}

// é¦–ä¸ª Host åˆ›å»ºå‰çš„æœ‰ç•Œç°åº¦è£å†³é—¨ã€‚Host/Agent çš„ presentation surface åœ¨è¿›ç¨‹å¯åŠ¨æ—¶
// å†»ç»“ï¼ˆservices/node.ts é¡¶å±‚ const + CLI --surfaceï¼‰ï¼Œè€Œç°åº¦è¯·æ±‚æ˜¯æ—è·¯ã€ä¸é˜»å¡ž Hostã€‚è‹¥é¦–ä¸ª
// Host fork æ—©äºŽè¯·æ±‚ resolveï¼ŒæˆåŠŸç»“æžœï¼ˆenabled:trueï¼‰å¯¹å·²å†»ç»“çš„ Host/Agent æ— å¯è¾¾ç”Ÿæ•ˆè·¯å¾„ã€‚
// è¿™é‡Œç»™"æˆåŠŸç»“æžœ"ä¸€æ¡æœ‰ç•Œçš„ç”Ÿæ•ˆè·¯å¾„ï¼šé¦– Host fork å‰ await ä¸€æ¬¡è£å†³ï¼ˆâ‰¤2sï¼‰ï¼Œå¤±è´¥/è¶…æ—¶ä»æŒ‰å½“å‰
// å¿«ç…§ç»§ç»­ï¼ˆdesktopContextPrompt fail-openï¼‰ã€‚first-only æ°¸ä¹…
// latchâ€”â€”åŽç»­ Host fork await å·² resolve çš„ promiseï¼ˆè¿‘ä¹Ž 0msï¼‰ï¼Œä¸”å„ resolve*ForHost()
// åŒæ­¥è¯»å–å·²è¢«åˆ·æ–°çš„ live å¿«ç…§ã€‚
const DESKTOP_FIRST_HOST_SPAWN_DECISION_TIMEOUT_MS = 2_000;
let firstHostSpawnDecisionPromise: Promise<void> | null = null;
function awaitFirstHostSpawnDecision(): Promise<void> {
  if (firstHostSpawnDecisionPromise) {
    return firstHostSpawnDecisionPromise;
  }
  firstHostSpawnDecisionPromise = (async () => {
    const rollout = desktopContextPromptRollout;
    if (!rollout) {
      return;
    }
    try {
      const decision = await rollout.awaitFirstDecision(
        DESKTOP_FIRST_HOST_SPAWN_DECISION_TIMEOUT_MS,
      );
      logger.info("[desktop-context-prompt] first host spawn decision resolved", {
        enabled: decision.enabled,
        configVersion: decision.configVersion,
      });
    } catch (error) {
      // awaitFirstDecision æ°¸ä¸ rejectï¼ˆrefresh å†…éƒ¨å·² catch + timeout å›žé€€å¿«ç…§ï¼‰ï¼Œæ­¤å¤„ä»…å…œåº•ã€‚
      logger.warn("[desktop-context-prompt] first host spawn decision failed, fail-open", {
        error,
      });
    }
  })();
  return firstHostSpawnDecisionPromise;
}
const appTelemetryCore = createTelemetryCore({
  loadUserId: createTelemetryUserIdLoader(appTelemetryCredentialService),
  loadAuthorization: createTelemetryAuthorizationLoader(appTelemetryCredentialService),
  loadMarketingParams: createTelemetryMarketingParamsLoader(appTelemetryCredentialService),
  resolveZCodeEndpointOrigin: resolveCurrentZCodeEndpointOrigin,
  fetchImpl: createDesktopTelemetryFetch(net),
});
const appTelemetryRuntime = createAppTelemetryRuntime({
  telemetryCore: appTelemetryCore,
  appLaunchCoordinator,
});

function reportRemoteUsageEventForRenderer(rendererId: number, event: TelemetryEventPayload): void {
  const context =
    appTelemetryRuntime.getRendererContext(rendererId) ??
    appTelemetryRuntime.getLatestRendererContext();
  if (!context) {
    logger.warn("[remote-usage-telemetry] renderer context unavailable", {
      elementName: event.elementName,
      rendererId,
    });
    return;
  }
  // æœ€ç»ˆå¤±è´¥ç”± TelemetryCore ç»Ÿä¸€è®°å½•ä¸€æ¡è„±æ•å‘Šè­¦ï¼›è¿™é‡Œä»…éš”ç¦»è¿œç¨‹è¿žæŽ¥ä¸»é“¾è·¯ã€‚
  void appTelemetryCore.reportEvent({ context, ...event }).catch(() => {});
}

function syncAppTelemetryInteractiveState(): void {
  appTelemetryRuntime.setInteractive(
    getApplicationWindowsExcludingCuaIndicator().some(
      (win) => !win.isDestroyed() && win.isVisible() && win.isFocused(),
    ),
  );
  // ç™»å‡º/åˆ‡å·å‘ç”Ÿåœ¨ host å­è¿›ç¨‹ï¼Œä¸»è¿›ç¨‹æ— å³æ—¶ä¿¡å·ï¼›çª—å£èšç„¦æ—¶å…œåº•åˆ·æ–° ARMS user.name
  void armsUserIdentitySync.refresh();
}

app.on("browser-window-focus", (_event, win) => {
  syncAppTelemetryInteractiveState();
  rebuildMenu();
  // è®¾ç½®/æ›´æ–°ç­‰æ—  Host çš„ ZCode çª—å£ä¹Ÿç®—å‰å°ï¼šrouter ä¼šå…ˆæŠŠæ—§ workspace Host æ¸…æˆ nullï¼Œ
  // å†æŠŠæ—  Host çš„æ–°çª—å£äº‹å®žé™é»˜ä¸¢å¼ƒï¼Œé¿å…æ—§ä¼šè¯ PiP ç»§ç»­æ˜¾ç¤ºã€‚
  cuaPipFocusRouter.focusWindow(resolveCuaPipWindowKey(win));
});
app.on("browser-window-blur", (_event, win) => {
  syncAppTelemetryInteractiveState();
  cuaPipFocusRouter.blurWindow(resolveCuaPipWindowKey(win));
});
app.on("browser-window-created", (_event, win) => {
  const windowKey = resolveCuaPipWindowKey(win);
  win.once("closed", () => cuaPipFocusRouter.removeWindow(windowKey));
});

// The Rust host bridge owns target connection, provisioning and lifecycle; this
// controller keeps only the window route table + MessagePort transfer.
const remoteSessionManager = createRemoteWorkspaceBridgeController({
  logger,
  windowHostProcessMap,
  resolveRemoteAssetDirs: () =>
    resolveRemoteAssetDirs({ locale: currentApplicationLocale }, hostProcessLocalEnv),
  reportRemoteConnectionStateChanged: reportRemoteConnectionStateChangedToArms,
  reportRemoteDisconnect: reportRemoteDisconnectToArms,
});

const deviceMid = ensureDesktopDeviceMidSync();
// å¸®åŠ©é…ç½®æ˜¯å…¬å¼€è¯»å–ï¼Œä¸èƒ½å¤ç”¨ä¸‹é¢é™„å¸¦è´¦å·é‰´æƒçš„ç°åº¦å“åº”ç¼“å­˜ã€‚
const readHelpConfig = createDesktopHelpConfigReader({
  appVersion: ZCODE_VERSION || app.getVersion(),
  deviceMid,
  resolveEndpointOrigin: resolveCurrentZCodeEndpointOrigin,
});
// åŒä¸€ä¸ª /api/v1/client/configs fetcher ä¾›ä¸¤ä¸ªç°åº¦ rollout å…±ç”¨ï¼ˆè¯·æ±‚å‚æ•°ä¸Žé‰´æƒå®Œå…¨ä¸€è‡´ï¼Œ
// å„è‡ªç‹¬ç«‹ç¼“å­˜/åŽ»é‡ï¼ŒæœåŠ¡ç«¯æŒ‰ data.configs.<key> åŒºåˆ†åŠŸèƒ½ï¼‰ã€‚
const electronClientConfigsFetcher = createElectronDesktopContextPromptConfigFetcher({
  appVersion: ZCODE_VERSION || app.getVersion(),
  deviceMid,
  resolveEndpointOrigin: resolveCurrentZCodeEndpointOrigin,
});
desktopContextPromptRollout = createDesktopContextPromptRollout({
  fetchConfig: electronClientConfigsFetcher,
  logger,
});
const rendererActionTraceRollout = createRendererActionTraceRollout({
  fetchConfig: electronClientConfigsFetcher,
  logger,
});
const localTtftExporter = createLocalTtftExporter({
  env: { ...hostProcessLocalEnv, ...process.env },
  version: ZCODE_VERSION || app.getVersion(),
  logger,
});
ipcMain.on(PlatformChannels.ReportLocalTtftBatch, (_event, batch: unknown) =>
  localTtftExporter.enqueue(batch),
);
const rendererActionTraceBroker = createRendererActionTraceBroker({
  exporter: createRendererActionTraceExporter({
    ...hostProcessLocalEnv,
    ...process.env,
  }),
  logger,
});
let disposeRendererActionTraceIpc: (() => void) | undefined;
const armsUserIdentitySync = createArmsUserIdentitySync({
  deviceMid,
  // é‡‡é›†åœç”¨æ—¶ SDK æœªåˆå§‹åŒ–ï¼ŒsetConfig ä¼šæŠ›é”™ã€‚
  setUser:
    ZCODE_TELEMETRY_ENABLED && ZCODE_ARMS_RUM_ENDPOINT
      ? (user) => armsRum.setConfig("user", user)
      : () => {},
});

function extractOpenWorkspacePathFromDeepLinkUrl(url: string): string | null {
  try {
    const parsedUrl = new URL(url);
    return isWorkspaceOpenUrl(parsedUrl) ? extractWorkspaceOpenPath(parsedUrl) : null;
  } catch {
    return null;
  }
}

const startupOpenWorkspaceArgPath = extractOpenWorkspacePathFromArgs(process.argv);
const startupProtocolUrl = extractDeepLinkUrlFromArgs(process.argv);
const startupDeepLinkWorkspacePath = startupOpenWorkspaceArgPath
  ? null
  : extractOpenWorkspacePathFromDeepLinkUrl(startupProtocolUrl ?? "");
const startupDeepLinkConsumptionGate = createStartupDeepLinkConsumptionGate(startupProtocolUrl);
let startupOpenWorkspaceRequest: ExplicitStartupWorkspaceRequest | null =
  startupOpenWorkspaceArgPath
    ? { path: startupOpenWorkspaceArgPath, source: "open-workspace-arg" }
    : startupDeepLinkWorkspacePath
      ? { path: startupDeepLinkWorkspacePath, source: "deep-link" }
      : null;

let forceUpdateMainWindowCreationBlocked = false;

function resolveExternalWorkspaceConfirmationCopy() {
  const effectiveLocale =
    currentApplicationLocale === DEFAULT_LOCALE && app.isReady()
      ? resolveSystemApplicationLocale()
      : currentApplicationLocale;
  return resolveExternalWorkspaceOpenDialogCopy(effectiveLocale);
}

function focusForceUpdateGateWindow() {
  const gateWindow = getApplicationWindowsExcludingCuaIndicator()[0];
  if (!gateWindow) {
    return;
  }

  if (gateWindow.isMinimized()) {
    gateWindow.restore();
  }
  if (!gateWindow.isVisible()) {
    gateWindow.show();
  }
  gateWindow.focus();
}

const primaryWindowCoordinator = createPrimaryWindowCoordinator({
  listWindows: getApplicationWindowsExcludingCuaIndicator,
  resolveStartupWindowBootstrap: () => {
    if (startupOpenWorkspaceRequest) {
      const request = startupOpenWorkspaceRequest;
      startupOpenWorkspaceRequest = null;
      startupDeepLinkConsumptionGate.markStartupRequestConsumed(request);
      const explicitBootstrap = resolveExplicitStartupWorkspaceBootstrap(request, {
        confirmationCopy: resolveExternalWorkspaceConfirmationCopy(),
        logger,
      });
      if (explicitBootstrap) {
        return Promise.resolve(explicitBootstrap);
      }
    }

    return resolveStartupWindowBootstrap({
      settingsFile,
      // dataBaseDir å¯èƒ½åœ¨ bootstrap è®¾ç½®é˜¶æ®µè¢«è¦†ç›–ï¼Œå¿…é¡»åœ¨çœŸæ­£è§£æžå¯åŠ¨å·¥ä½œåŒºæ—¶å†å–å€¼ã€‚
      conversationWorkspaceDir: getConversationWorkspaceDir(),
      logger,
    });
  },
  createWindow: (startupBootstrap) => {
    createWindowInstance(startupBootstrap);
  },
  canCreateWindow: (reason) => {
    if (!forceUpdateMainWindowCreationBlocked) {
      return true;
    }

    // å¼ºåˆ¶å‡çº§å‘½ä¸­åŽï¼ŒDock/æ‰˜ç›˜/activate/deep link ä¸èƒ½ç»•è¿‡ app-ready gate åˆ›å»ºæ—§ç‰ˆä¸»ç•Œé¢ã€‚
    logger.warn(`[force-update] å·²é˜»æ­¢ä¸»çª—å£åˆ›å»ºå…¥å£ï¼š${reason}`);
    focusForceUpdateGateWindow();
    return false;
  },
  logger,
});

function markForceQuit(reason: string) {
  if (forceQuitRef.current) {
    return;
  }

  forceQuitRef.current = true;
  logger.info(`[app-quit] forceQuit enabled (${reason})`);
}

function markExplicitQuit(reason: string) {
  explicitQuitRef.current = true;
  logger.info(`[app-quit] explicit quit requested (${reason})`);
}

function syncCloseToTrayOnWindows(value: unknown) {
  if (typeof value !== "boolean") {
    return;
  }

  closeToTrayOnWindows = value;
  logger.info(`[settings] closeToTrayOnWindows=${value}`);
}

function syncImmediateAppSettings(patch: Partial<AppSettings>) {
  syncCloseToTrayOnWindows(patch.closeToTrayOnWindows);

  if (typeof patch.keepAwakeWhileRunning === "boolean") {
    keepAwakeWhileRunning = patch.keepAwakeWhileRunning;
    reconcileKeepAwakeBlocker();
  }

  if (typeof patch.receivePreviewUpdates === "boolean") {
    // receivePreviewUpdates ç”± renderer host å†™å…¥ setting.jsonã€‚
    // main è¿›ç¨‹çš„è‡ªåŠ¨æ›´æ–°å™¨ä¸ä¼šè®¢é˜… host è®¾ç½®å˜åŒ–ï¼Œå¿…é¡»å€Ÿ syncAppSettings è¿™æ¡å³æ—¶é€šé“åˆ·æ–° manifest channelã€‚
    refreshAutoUpdaterReleaseChannel(
      patch.receivePreviewUpdates,
      "settings receivePreviewUpdates changed",
    );
  }

  if (patch.shortcutBindings !== undefined) {
    // å¿«æ·é”®æ”¹ç»‘ï¼š
    // è½ç›˜å·²å®Œæˆï¼ˆuseSettings.update å…ˆ await settingService.update å†èµ°æœ¬é€šé“ï¼‰ï¼Œ
    // è¿™é‡Œé‡å»ºåº”ç”¨èœå• acceleratorï¼Œå¹¶é€šçŸ¥æ‰€æœ‰çª—å£åˆ·æ–°è®¾ç½®å¿«ç…§ â€”â€” å…¶ä»–çª—å£çš„
    // useAppKeyboard ç”Ÿæ•ˆè¡¨ä¸Žè®¾ç½®é¡µè·Ÿéšæ›´æ–°ã€‚å…ˆä¾‹ï¼šsetAutoDownloadAndInstallUpdates çš„å…¨çª—å£å¹¿æ’­ã€‚
    rebuildMenu();
    for (const win of getApplicationWindowsExcludingCuaIndicator()) {
      if (!win.isDestroyed()) {
        win.webContents.send(PlatformChannels.SettingsChanged);
      }
    }
  }
}

async function getAutoUpdatePreferences() {
  const settings = await mainSettingService.get();
  return {
    autoDownloadAndInstallUpdates: settings.autoDownloadAndInstallUpdates ?? false,
  };
}

async function setAutoDownloadAndInstallUpdates(enabled: boolean) {
  await mainSettingService.update({
    autoDownloadAndInstallUpdates: enabled,
  });
  syncImmediateAppSettings({
    autoDownloadAndInstallUpdates: enabled,
  });
  for (const win of getApplicationWindowsExcludingCuaIndicator()) {
    if (!win.isDestroyed()) {
      win.webContents.send(PlatformChannels.SettingsChanged);
    }
  }
}

async function prepareAppQuit(reason: string, kind: AppShutdownKind = "normal"): Promise<void> {
  const selection = selectAppShutdownPolicy(activeAppShutdownKind, kind, process.platform);
  activeAppShutdownKind = selection.kind;
  activeAppShutdownPolicy = selection.policy;
  if (selection.upgraded && (hasPreparedAppQuit || appQuitPreparationInFlight)) {
    // æ›´æ–°è¯·æ±‚å¯èƒ½æ™šäºŽæ™®é€šé€€å‡ºå±éšœã€‚å·²åˆ›å»ºçš„ 4s timer æ— æ³•é ä¿®æ”¹å…¨å±€ç­–ç•¥å»¶é•¿ï¼›
    // æ˜Žç¡®ä¿ç•™æ—¢æœ‰é¢„ç®—ï¼Œå¹¶å…è®¸æ›´æ–°ç»§ç»­è¿›å…¥ fail-open èµ„æºæ‰«æå’Œå®‰è£…å™¨ã€‚
    logger.warn(
      `[app-quit] update install joined an existing normal shutdown barrier (${reason}); existing timers keep their original budget`,
    );
  }
  if (hasPreparedAppQuit) {
    return;
  }
  if (appQuitPreparationInFlight) {
    await appQuitPreparationInFlight;
    return;
  }

  markForceQuit(reason);
  windowsCuaOperationIndicator.dispose();
  browserScreenshotSurfaceCoordinator.dispose();
  // Bug æ ¹å› ï¼šèµ„æºæ ·æœ¬æ”¹ä¸º 5 åˆ†é’Ÿçª—å£åŽï¼Œé€€å‡ºä»ç›´æŽ¥ stop ä¼šæ¸…ç©ºæœªæ»¡çª—å£çš„æ•°æ®ã€‚
  // é€€å‡ºæ—¶åªæŽ’ç©ºå·²å­˜åœ¨çš„è§’è‰² / Agent å†…å­˜çª—å£ï¼Œä¸å¯åŠ¨æ–°é‡‡æ ·ã€ç›®å½•æ‰«ææˆ–å¤–éƒ¨æŽ¢é’ˆã€‚
  stopDesktopResourceTelemetry({ flushPendingWindows: true });
  stopDesktopZCodeDataSizeTelemetry();
  stopDesktopNetworkTelemetry();
  stopRemoteUsageArmsPeriodicSampling();
  disposeRendererActionTraceIpc?.();
  disposeRendererActionTraceIpc = undefined;
  notifyStabilityAppExit(
    getStabilityLifecycleScene() === "update_install" ? "update_install" : "app_quit",
    logger,
    { exitCode: 0, exitKind: "normal" },
  );

  const cronSchedulerToDispose = cronScheduler;
  cronScheduler = null;

  const hostProcesses = [
    ...new Set([...windowHostProcessMap.values(), ...listDisposingHostProcesses()]),
  ];
  logger.info(
    `[app-quit] waiting for host process cleanup (${reason}), kind=${activeAppShutdownKind}, hosts=${hostProcesses.length}, forceKillDelayMs=${activeAppShutdownPolicy.forceKillDelayMs}, waitTimeoutMs=${activeAppShutdownPolicy.waitTimeoutMs}`,
  );

  appQuitPreparationInFlight = Promise.all([
    // é€€å‡ºå±éšœç»“æŸåŽå†å¯åŠ¨çª—å£å°ºå¯¸å†™å…¥ï¼Œå¯èƒ½åœ¨ app.exit å‰ç•™ä¸‹ setting.json.lockã€‚
    // å°ºå¯¸å·²åœ¨ resize é˜²æŠ–æˆ–æœ€å¤§åŒ–çŠ¶æ€å˜åŒ–æ—¶ä¿å­˜ï¼Œé€€å‡ºå±éšœä¸å†åˆ›å»ºæ–°çš„å°ºå¯¸å†™å…¥ã€‚
    // ä¿®å¤åŽŸå› ï¼šMain è¿‡åŽ»ä¸ä¼šç­‰å¾…ä»åœ¨å‘é€çš„ /event/reportï¼Œæ­£å¸¸é€€å‡ºä¹Ÿä¼šç›´æŽ¥ä¸¢äº‹ä»¶ã€‚
    // ä¸Žå…¶å®ƒ owner å¹¶è¡Œè¿›å…¥æ—¢æœ‰å±éšœï¼Œæœ€å¤šç­‰å¾… 2 ç§’ï¼Œé¿å… telemetry ä¸²è¡Œæ”¾å¤§é€€å‡ºé¢„ç®—ã€‚
    appTelemetryCore.flushPendingReports({ timeoutMs: 2_000 }),
    localTtftExporter.shutdown(),
    rendererActionTraceBroker.shutdown().catch((error) => {
      logger.warn(`[app-quit] renderer action trace shutdown failed (${reason}):`, error);
    }),
    // æ—§æµç¨‹å…ˆç­‰å¾… Cron çš„ 1.5s deadlineï¼Œå†å¯åŠ¨ Host timerï¼Œå¯¼è‡´å£°æ˜Žçš„
    // 4.5s/9s é€€å‡ºæ€»é¢„ç®—è¢«ä¸²è¡Œæ”¾å¤§ã€‚ä¸¤ç±» owner æ— å…³é—­ä¾èµ–ï¼Œç»Ÿä¸€å¹¶è¡Œè¿›å…¥åŒä¸€å±éšœã€‚
    (async () => {
      try {
        await cronSchedulerToDispose?.dispose();
      } catch (error) {
        logger.warn(`[app-quit] cron scheduler dispose failed (${reason}):`, error);
      }
    })(),
    // remote sessionã€attachment å’Œ transport éƒ½ç”±çª—å£ Host æŒæœ‰ï¼›è¿™é‡Œå…ˆæ¸…ç†
    // Main çš„è¯·æ±‚å…³è”ï¼Œå†ç”±ä¸‹æ–¹æ¯çª—å£å”¯ä¸€ Host çš„ shutdown barrier é‡Šæ”¾çœŸå®žè¿žæŽ¥ä¸Ž Agentã€‚
    remoteSessionManager.disposeAllAndWaitForAppShutdown(reason),
    ...hostProcesses.map((child, index) =>
      disposeHostProcessAndWait(
        child,
        `${reason}-${index + 1}`,
        disposingHostProcessTimers,
        logger,
        {
          forceKillDelayMs: activeAppShutdownPolicy.forceKillDelayMs,
          waitTimeoutMs: activeAppShutdownPolicy.waitTimeoutMs,
        },
      ),
    ),
  ])
    .then(() => {
      logger.info(`[app-quit] host process cleanup completed (${reason})`);
    })
    .catch((error) => {
      logger.error(`[app-quit] host process cleanup failed (${reason}):`, error);
    })
    .finally(() => {
      // before-quit æ˜¯åŒæ­¥äº‹ä»¶ã€‚åªå‘ Dispose å°±ç»§ç»­é€€å‡º main çš„è¯ï¼Œ
      // host è¿˜æ²¡ç­‰åˆ° agent è¿›ç¨‹æ ‘çš„ SIGTERM/SIGKILL å…œåº•å®Œæˆå°±è¢«å¸¦èµ°ï¼Œzcode-cli ä¼šè¢« init æŽ¥ç®¡æˆæ®‹ç•™è¿›ç¨‹ã€‚
      // è¿™é‡Œå…ˆæ‹¦æˆªç¬¬ä¸€æ¬¡é€€å‡ºï¼Œç­‰å¾… host æ¸…ç†å®ŒæˆåŽå†æ”¾è¡Œç¬¬äºŒæ¬¡ app.quitã€‚
      hasPreparedAppQuit = true;
      appQuitPreparationInFlight = null;
    });

  await appQuitPreparationInFlight;
}

function exitPreparedApp(reason: string): never | void {
  logger.info(`[app-quit] exiting prepared app (${reason})`);
  if (process.env.ZCODE_E2E_RUN_ID?.trim()) {
    flushMainE2ECoverage((error) => {
      logger.warn("[e2e-coverage] main coverage flush failed", error);
    });
    // ChromeDriver æ­£åœ¨æ‰§è¡Œ deleteSession æ—¶ï¼ŒElectron app.exit(0)
    // å’Œè¿›ç¨‹å†…çš„ process.kill éƒ½å¯èƒ½è¢« Electron ç”Ÿå‘½å‘¨æœŸåžæŽ‰ã€‚è¿™é‡Œåªåœ¨ E2E
    // run èº«ä»½æ˜Žç¡®ã€ä¸” prepareAppQuit å·²å®Œæˆ host/agent å›žæ”¶ä¹‹åŽï¼Œå¯åŠ¨ç‹¬ç«‹ç³»ç»Ÿ
    // å‘½ä»¤ç»ˆæ­¢å½“å‰ PIDï¼›ä¸æŒ‰åç§°æ‰«æï¼Œä¹Ÿä¸ä¼šå½±å“äº§å“é€€å‡ºæˆ–ä¸‹ä¸€è½® sessionã€‚
    const killer =
      process.platform === "win32"
        ? spawn("taskkill", ["/PID", String(process.pid), "/F"], {
            detached: true,
            stdio: "ignore",
            windowsHide: true,
          })
        : spawn("kill", ["-9", String(process.pid)], {
            detached: true,
            stdio: "ignore",
          });
    killer.unref();
    return;
  }
  app.exit(0);
}

function getRunningAgentSessionCount() {
  return [...hostRunningTaskCountMap.values()].reduce((total, count) => total + count, 0);
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, Math.max(ms, 0));
    timer.unref?.();
  });
}

async function execWithTimeout(
  file: string,
  args: string[],
  timeoutMs: number,
  spawnOptions: { windowsHide?: boolean; encoding?: BufferEncoding } = {},
): Promise<{
  timedOut: boolean;
  code?: number | null;
  signal?: NodeJS.Signals | null;
  error?: string;
}> {
  const { execFile } = await import("node:child_process");
  return new Promise((resolve) => {
    let settled = false;
    let timedOut = false;
    const child = execFile(file, args, {
      windowsHide: spawnOptions.windowsHide,
      encoding: spawnOptions.encoding,
    });
    const timer = setTimeout(() => {
      timedOut = true;
      try {
        process.kill(child.pid!, "SIGKILL");
      } catch {
        // è¿›ç¨‹å¯èƒ½å·²è‡ªè¡Œé€€å‡ºï¼Œå¿½ç•¥
      }
    }, timeoutMs);
    child.on("close", (code, signal) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(timer);
      resolve({ timedOut, code, signal });
    });
    child.on("error", (error) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(timer);
      resolve({ timedOut, error: error.message });
    });
  });
}

async function forceTerminateWindowsAgentProcesses(pids: number[]): Promise<
  Array<{
    pid: number;
    timedOut: boolean;
    code?: number | null;
    signal?: NodeJS.Signals | null;
    error?: string;
  }>
> {
  const uniquePids = [...new Set(pids.filter((pid) => Number.isInteger(pid) && pid > 0))];
  return Promise.all(
    uniquePids.map((pid) =>
      execWithTimeout(
        "taskkill",
        ["/PID", String(pid), "/T", "/F"],
        WINDOWS_AGENT_FORCE_KILL_TIMEOUT_MS,
        {
          windowsHide: true,
        },
      ).then((result) => ({ pid, ...result })),
    ),
  );
}

function logWindowsPackagedResourceSnapshot(stage: string) {
  logger.info(
    `[auto-update] Windows packaged resources snapshot (${stage}): ${JSON.stringify(
      snapshotWindowsPackagedResources(process.resourcesPath),
    )}`,
  );
}

function logWindowsPackagedResourceWritableProbe(stage: string) {
  const probes = probeWindowsPackagedResourceWritable(process.resourcesPath);
  const failed = probes.filter((probe) => probe.exists && !probe.writable);
  logger.info(
    `[auto-update] Windows packaged resources writable probe (${stage}): ${JSON.stringify(probes)}`,
  );
  if (failed.length > 0) {
    logger.warn(
      `[auto-update] Windows packaged resource dirs are not writable (${stage}): ${JSON.stringify(
        failed,
      )}`,
    );
  }
}

function logWindowsBundledRuntimeIntegrityDiagnostic() {
  if (process.platform !== "win32" || !app.isPackaged) {
    return;
  }

  const binaryPaths = {
    glm: resolveBundledGlmBinaryPath(),
  };
  const missingProviders = Object.entries(binaryPaths)
    .filter(([, binaryPath]) => !binaryPath)
    .map(([provider]) => provider);
  if (missingProviders.length === 0) {
    return;
  }

  // bundled runtime ç¼ºå¤±ä¸ä¸€å®šå½±å“ç”¨æˆ·å½“å‰ providerï¼Œå¯åŠ¨é˜¶æ®µåªé™é»˜è½æ—¥å¿—ã€‚
  // è¿™æ ·æ—¢èƒ½åœ¨ä¸‹æ¬¡ç”¨æˆ·æ—¥å¿—é‡Œç¡®è®¤å®‰è£…èµ„æºæ˜¯å¦å·²æŸåï¼Œä¹Ÿä¸ä¼šå› ä¸ºæœªä½¿ç”¨çš„ provider ç¼ºå¤±æ‰“æ–­å¯åŠ¨ã€‚
  logger.warn(
    `[startup] Windows bundled runtime missing providers: ${missingProviders.join(", ")} resources=${JSON.stringify(
      snapshotWindowsPackagedResources(process.resourcesPath),
    )}`,
  );
}

async function prepareWindowsProcessesForUpdateInstall() {
  const trackedAgentCount = listRegisteredHostAgentProcessIds().length;

  logger.info(`[auto-update] preparing Windows update install: trackedAgent=${trackedAgentCount}`);
  logWindowsPackagedResourceSnapshot("before-dispose");

  const resourceLockMarkers = resolveWindowsPackagedResourceLockMarkers(process.resourcesPath);
  // prepareAppQuit å·²ç»ç”¨åŒä¸€å±éšœå›žæ”¶æ¯çª—å£å”¯ä¸€ Hostï¼Œå¹¶åœ¨ 7.5 ç§’å¼ºæ€ã€
  // 9 ç§’æ”¶å£ï¼›Windows ä¸“é¡¹é˜¶æ®µä¸èƒ½å†è¿½åŠ ä¸€è½®ç­‰å¾…ï¼Œä¹Ÿä¸èƒ½ç”¨é€€å‡ºå‰è®°å½•çš„ Host/Agent PID
  // å¼ºæ€ï¼Œå› ä¸º PID å¯èƒ½å·²ç»å¤ç”¨ã€‚è¿™é‡Œåªæ¸…ç†å®žæ—¶æ‰«æä»å¼•ç”¨éšåŒ…èµ„æºçš„ runtime è¿›ç¨‹ï¼Œ
  // å½“å‰ main/renderer çš„æœ€ç»ˆé€€å‡ºäº¤ç»™ updater ä¸Ž NSISã€‚
  const cleanup = await runWindowsUpdateProcessCleanup({
    resourceLockMarkers,
    lockReleaseGraceMs: WINDOWS_UPDATE_LOCK_RELEASE_GRACE_MS,
    scan: findWindowsProcessesReferencingResourceMarkers,
    terminate: forceTerminateWindowsAgentProcesses,
    delay,
  });

  logger.info(
    `[auto-update] Windows resource lock scan: matches=${cleanup.initialLockProcesses.length} trackedAgent=${trackedAgentCount} details=${JSON.stringify(
      cleanup.initialLockProcesses,
    )}`,
  );
  for (const error of cleanup.errors) {
    logger.warn(`[auto-update] Windows process cleanup degraded: ${error}`);
  }

  if (cleanup.terminationPids.length === 0) {
    logWindowsPackagedResourceWritableProbe("no-lock-processes");
    return;
  }

  // å°‘é‡ Windows ç”¨æˆ·æ›´æ–°åŽå®‰è£…ç›®å½•é‡Œçš„ bundled agent æ–‡ä»¶ä¼šç¼ºå¤±ã€‚
  // æ ¹å› é€šå¸¸æ˜¯ NSIS è¦†ç›– resources/glm ç­‰ç›®å½•æ—¶ï¼Œæ—§ agent/helper è¿›ç¨‹æˆ–æ€è½¯è§¦å‘çš„æ®‹ç•™è¿›ç¨‹ä»æŒæœ‰å¥æŸ„ï¼›
  // åªæ€ host ä¸ŠæŠ¥è¿‡çš„ agent pid ä¼šæ¼æŽ‰æœªç™»è®°æˆ–å·²ç»è„±ç¦»ç™»è®°çš„åŽä»£ã€‚è¿™é‡Œåœ¨æ›´æ–°å‰æŒ‰å‘½ä»¤è¡Œå†æ‰«æä¸€æ¬¡å®‰è£…èµ„æºè·¯å¾„ï¼Œ
  // å¯¹ä»å¼•ç”¨éšåŒ…èµ„æºçš„è¿›ç¨‹æ ‘åšå¼ºåˆ¶æ¸…ç†ï¼Œé™ä½ŽåŠæ›´æ–°å¯¼è‡´çŽ¯å¢ƒæŸåçš„æ¦‚çŽ‡ã€‚
  logger.info(
    `[auto-update] Windows taskkill results: ${JSON.stringify(cleanup.terminationResults)}`,
  );
  logger.info(
    `[auto-update] Windows resource lock release grace elapsed: ${WINDOWS_UPDATE_LOCK_RELEASE_GRACE_MS}ms`,
  );

  if (cleanup.remainingLockProcesses.length > 0) {
    logger.warn(
      `[auto-update] Windows resource lock processes still alive after taskkill: ${JSON.stringify(
        cleanup.remainingLockProcesses,
      )}`,
    );
  }
  logWindowsPackagedResourceWritableProbe("after-taskkill");
}

function shouldConfirmAppQuit() {
  // å¼€å‘çŽ¯å¢ƒé‡Œçš„æ™®é€šä¼šè¯ç»å¸¸éœ€è¦é‡å¯ Electronï¼Œåªåœ¨ production ä¸‹æ‹¦æˆªï¼Œé¿å…æ‰“æ–­è°ƒè¯•ã€‚
  return ZCODE_ENV === "production" && getRunningAgentSessionCount() > 0;
}

function confirmAppQuit(originWindow?: BrowserWindow | null) {
  if (!shouldConfirmAppQuit()) {
    logger.info(`[app-quit] quit confirmation skipped in ${ZCODE_ENV}`);
    return true;
  }

  const isZh = currentApplicationLocale === "zh-CN";
  const runningAgentSessionCount = getRunningAgentSessionCount();
  const detailLines = [
    runningAgentSessionCount > 0
      ? isZh
        ? `æ­£åœ¨è¿›è¡Œçš„ä¼šè¯ï¼š${runningAgentSessionCount} ä¸ªï¼Œé€€å‡ºåŽä¼šè¢«ä¸­æ–­ã€‚`
        : `In-progress sessions: ${runningAgentSessionCount}. They will be interrupted after quitting.`
      : null,
  ].filter((line): line is string => line !== null);
  const targetWindow =
    originWindow && !originWindow.isDestroyed()
      ? originWindow
      : (BrowserWindow.getFocusedWindow() ??
        getApplicationWindowsExcludingCuaIndicator()[0] ??
        null);
  const dialogOptions = {
    type: "question" as const,
    buttons: isZh ? ["é€€å‡º", "å–æ¶ˆ"] : ["Quit", "Cancel"],
    defaultId: 1,
    cancelId: 1,
    title: isZh ? "é€€å‡ºç¡®è®¤" : "Confirm Quit",
    message: isZh ? "ç¡®è®¤é€€å‡º Z Code?" : "Quit Z Code?",
    detail: detailLines.join("\n"),
    icon: nativeImage.createFromPath(iconPath),
  };

  const result = targetWindow
    ? dialog.showMessageBoxSync(targetWindow, dialogOptions)
    : dialog.showMessageBoxSync(dialogOptions);
  return result === 0;
}

async function executeDesktopCommandForApp(
  command: Parameters<typeof executeDesktopCommand>[0]["command"],
  senderWindow?: BrowserWindow | null,
) {
  return executeDesktopCommand({
    fetchHelpConfig: readHelpConfig,
    command,
    senderWindow,
    logger,
    updateZCodeStdioTapDevMenuState,
    onDesktopZoomChanged: (zoomLevel) => {
      currentDesktopZoomLevel = clampDesktopZoomLevel(zoomLevel);
      rebuildMenu();
    },
    settingService: mainSettingService,
    onZCodeEndpointChanged: handleZCodeEndpointChanged,
    zcodeEndpointEnvBaseOrigin: resolveZCodeEndpointEnvBaseOrigin(hostProcessLocalEnv),
    onRelaunchApp: async () => {
      await prepareAppQuit("desktop-command-relaunch");
      app.relaunch();
      app.quit();
    },
    credentialsDir: getCredentialsDir(),
    currentApplicationLocale,
  });
}

async function resolveZCodeEndpointSelection(): Promise<"production" | "test" | "custom"> {
  if (ZCODE_ENV === "production") {
    return "production";
  }
  const origin = await resolveCurrentZCodeEndpointOrigin();
  if (origin === DEFAULT_ZCODE_ENDPOINT_ORIGIN) {
    return "production";
  }
  return "custom";
}

async function handleZCodeEndpointChanged() {
  rebuildMenu();
}

/** å¿«æ·é”®è®¾ç½®é¡µå½•åˆ¶æ€ï¼ˆrenderer ç» SetShortcutRecordingActive åŒæ­¥ï¼‰ï¼›true æ—¶èœå•æ‘˜é™¤å¯é…ç½® acceleratorã€‚ */
let shortcutRecordingActive = false;
/** å‘èµ·å½•åˆ¶çš„ webContents idï¼›çª—å£å…³é—­/å´©æºƒæ—¶ renderer ä¸ä¼šå‘å¤ä½ IPCï¼Œmain ä¾§æ®æ­¤æ”¶å£ã€‚ */
let shortcutRecordingOwnerWebContentsId: number | null = null;

function setShortcutRecordingActive(active: boolean, ownerWebContentsId: number | null = null) {
  if (active) {
    shortcutRecordingOwnerWebContentsId = ownerWebContentsId;
  }
  if (shortcutRecordingActive === active) {
    return;
  }
  shortcutRecordingActive = active;
  if (!active) {
    shortcutRecordingOwnerWebContentsId = null;
  }
  rebuildMenu();
}

/**
 * å½•åˆ¶æ€æ˜¯è·¨è¿›ç¨‹çš„ä¸´æ—¶å…¨å±€çŠ¶æ€ï¼Œæ”¶å£ä¸èƒ½ä¾èµ– renderer åˆä½œâ€”â€”å½•åˆ¶ä¸­å…³çª—
 * æˆ–æ¸²æŸ“è¿›ç¨‹å´©æºƒæ—¶ React cleanup ä¸Žå¤ä½ IPC éƒ½ä¸ä¼šæ‰§è¡Œï¼Œæ ‡å¿—ä¼šæ°¸ä¹…ä¸º trueï¼Œä¹‹åŽæ‰€æœ‰
 * rebuildMenuï¼ˆåˆ‡è¯­è¨€/zoom/è®¾ç½®åŒæ­¥ï¼‰éƒ½å»ºå‡ºæ—  accelerator çš„èœå•ä¸”æ³¢åŠå…¨éƒ¨çª—å£ã€‚
 * åœ¨æ—¢æœ‰çª—å£é”€æ¯æ¸…ç†é‡ŒæŒ‰å‘èµ· webContents å¤ä½ã€‚
 */
function resetShortcutRecordingForWebContents(webContentsId: number) {
  if (!shortcutRecordingActive || shortcutRecordingOwnerWebContentsId !== webContentsId) {
    return;
  }
  shortcutRecordingOwnerWebContentsId = null;
  shortcutRecordingActive = false;
  rebuildMenu();
}

function rebuildMenu() {
  void Promise.all([resolveZCodeEndpointSelection(), mainSettingService.get()]).then(
    ([zcodeEndpointSelection, settings]) => {
      rebuildApplicationMenu({
        currentApplicationLocale,
        zcodeEndpointSelection,
        executeDesktopCommand: executeDesktopCommandForApp,
        currentZoomLevel: resolveFocusedDesktopZoomLevel(),
        // èœå• accelerator è·Ÿéšç”¨æˆ·å¿«æ·é”®è®¾ç½®ï¼ˆshortcutBindings ç”¨æˆ·è¦†ç›–ï¼‰
        shortcutBindings: settings.shortcutBindings,
        // å¿«æ·é”®å½•åˆ¶æ€ï¼šæ‘˜æŽ‰å¯é…ç½® acceleratorï¼Œé˜²æ­¢å½•åˆ¶ menu é€šé“å‘½ä»¤æ—¶æŒ‰é”®ç›´æŽ¥è§¦å‘åŽŸå‘½ä»¤
        // ï¼ˆmacOS ç³»ç»Ÿèœå•å…ˆäºŽ renderer åƒæŽ‰æŒ‰é”®ï¼Œrenderer ä¾§ preventDefault æ‹¦ä¸ä½ï¼‰ã€‚
        disableShortcutAccelerators: shortcutRecordingActive,
      });
    },
  );
  updateWindowsDesktopTrayMenu();
}

function resolveFocusedDesktopZoomLevel(): number {
  const focusedWindow = BrowserWindow.getFocusedWindow();
  if (!focusedWindow || focusedWindow.isDestroyed()) {
    return 0;
  }
  return resolveDesktopZoomLevelFromFactor(focusedWindow.webContents.getZoomFactor());
}

function getApplicationWindowsExcludingCuaIndicator(): BrowserWindow[] {
  return BrowserWindow.getAllWindows().filter(
    (win) => !win.isDestroyed() && !windowsCuaOperationIndicator.ownsWindow(win),
  );
}

function getMainApplicationWindows(): BrowserWindow[] {
  return getApplicationWindowsExcludingCuaIndicator().filter((win) => win !== updateStatusWindow);
}

function isUpdateStatusWindowCloseLocked(state: UpdateStatePayload) {
  return state.kind === "download-progress" || state.kind === "update-downloaded";
}

function syncUpdateStatusWindowClosePolicy(win: BrowserWindow) {
  if (win.isDestroyed()) {
    return;
  }
  const closeLocked = isUpdateStatusWindowCloseLocked(getAutoUpdaterState());
  win.setClosable(!closeLocked || forceQuitRef.current);
  win.setMinimizable(true);
}

function syncUpdateStatusWindowChrome(win: BrowserWindow) {
  if (win.isDestroyed() || process.platform !== "darwin") {
    return;
  }
  // ç‹¬ç«‹æ›´æ–°çª—å£çš„çº¢ç»¿ç¯ä½ç½®ä¸èƒ½åªä¾èµ– BrowserWindow æž„é€ å‚æ•°ã€‚
  // macOS åœ¨çª—å£ show / resize åŽå¯èƒ½ç»§ç»­æ²¿ç”¨ hidden titlebar çš„é»˜è®¤åæ ‡ï¼Œ
  // å› æ­¤æ¯æ¬¡åŒæ­¥å¸ƒå±€æ—¶éƒ½æ˜¾å¼å†™å…¥æ›´é ä¸Šçš„æŒ‰é’®ä½ç½®ã€‚
  win.setWindowButtonPosition(UPDATE_STATUS_WINDOW_TRAFFIC_LIGHT_POSITION);
}

function resolveUpdateStatusWindowHeight(state: UpdateStatePayload) {
  if (state.kind === "download-progress") {
    return UPDATE_STATUS_WINDOW_PROGRESS_HEIGHT;
  }
  if (state.kind === "update-downloaded") {
    return UPDATE_STATUS_WINDOW_READY_HEIGHT;
  }
  return UPDATE_STATUS_WINDOW_COMPACT_HEIGHT;
}

function shouldUseUpdateStatusWindowContentSize(): boolean {
  return process.platform === "linux";
}

function syncUpdateStatusWindowLayout(win: BrowserWindow) {
  if (win.isDestroyed()) {
    return;
  }
  const state = getAutoUpdaterState();
  const height = resolveUpdateStatusWindowHeight(state);
  const bounds = shouldUseUpdateStatusWindowContentSize()
    ? win.getContentBounds()
    : win.getBounds();
  if (!shouldUseUpdateStatusWindowContentSize()) {
    win.setMinimumSize(UPDATE_STATUS_WINDOW_WIDTH, height);
    win.setMaximumSize(UPDATE_STATUS_WINDOW_WIDTH, height);
  }
  if (bounds.width !== UPDATE_STATUS_WINDOW_WIDTH || bounds.height !== height) {
    // ç‹¬ç«‹æ›´æ–°çª—å£å¤ç”¨é¡µå†… Dialog çš„ 240px é«˜åº¦åŽï¼Œæ™®é€šçŠ¶æ€åªæœ‰ä¸¤è¡Œå†…å®¹ï¼Œ
    // footer ä¼šåƒæŽ‰å‰©ä½™ç½‘æ ¼è¡Œå½¢æˆå¤§å—ç©ºç™½ï¼›æŒ‰çŠ¶æ€æ”¶ç´§çª—å£é«˜åº¦ï¼Œè®©å†…å®¹è´´åˆå®žé™…å¯†åº¦ã€‚
    // å–æ¶ˆä¸‹è½½ä¼šä»Ž download-progress å›žåˆ° update-availableï¼›è¿™é‡ŒåŒæ­¥ min/max å† setSizeï¼Œ
    // é¿å… macOS åœ¨éž resizable BrowserWindow ä¸Šæ²¿ç”¨ä¸‹è½½æ€é«˜åº¦ï¼Œå¯¼è‡´å¼¹çª—æ²¡æœ‰æ”¶å›žã€‚
    if (shouldUseUpdateStatusWindowContentSize()) {
      // Linux çš„ç³»ç»Ÿæ ‡é¢˜æ ä¼šå ç”¨ BrowserWindow å¤–æ¡†é«˜åº¦ã€‚
      // å¦‚æžœç»§ç»­ç”¨ setSize é”å¤–æ¡†ï¼ŒWebContents å®žé™…é«˜åº¦ä¼šå°‘ä¸€æˆªï¼Œåº•éƒ¨æŒ‰é’®è¢«è£æŽ‰ã€‚
      win.setContentSize(UPDATE_STATUS_WINDOW_WIDTH, height);
    } else {
      win.setSize(UPDATE_STATUS_WINDOW_WIDTH, height);
    }
  }
  syncUpdateStatusWindowChrome(win);
}

function openUpdateStatusWindow() {
  if (updateStatusWindow && !updateStatusWindow.isDestroyed()) {
    if (updateStatusWindow.isMinimized()) {
      updateStatusWindow.restore();
    }
    updateStatusWindow.show();
    updateStatusWindow.focus();
    syncAutoUpdaterStateToWindow(updateStatusWindow);
    syncReadyUpdateToWindow(updateStatusWindow);
    syncPostUpdateReleaseNotesToWindow(updateStatusWindow);
    syncUpdateStatusWindowClosePolicy(updateStatusWindow);
    syncUpdateStatusWindowLayout(updateStatusWindow);
    return;
  }

  const parentWindow =
    getMainApplicationWindows().find((candidate) => candidate.isFocused()) ??
    getMainApplicationWindows()[0] ??
    undefined;
  const win = new BrowserWindow({
    width: UPDATE_STATUS_WINDOW_WIDTH,
    height: resolveUpdateStatusWindowHeight(getAutoUpdaterState()),
    useContentSize: shouldUseUpdateStatusWindowContentSize(),
    ...(shouldUseUpdateStatusWindowContentSize()
      ? {}
      : {
          minWidth: UPDATE_STATUS_WINDOW_WIDTH,
          minHeight: UPDATE_STATUS_WINDOW_READY_HEIGHT,
          maxWidth: UPDATE_STATUS_WINDOW_WIDTH,
          maxHeight: UPDATE_STATUS_WINDOW_PROGRESS_HEIGHT,
        }),
    resizable: false,
    minimizable: true,
    maximizable: false,
    fullscreenable: false,
    show: false,
    // æ›´æ–°çŠ¶æ€å·²ç»ä»Žé¡µå†… Dialog æ”¹æˆç‹¬ç«‹ BrowserWindowã€‚
    // ç‹¬ç«‹çª—å£åº”ä¿ç•™ç³»ç»Ÿçª—å£æŽ§ä»¶ï¼Œä¸èƒ½æ²¿ç”¨é¡µå†…å¼¹çª—æ—¶æœŸçš„æ— è¾¹æ¡†é€æ˜Žçª—å£é…ç½®ã€‚
    frame: true,
    ...(process.platform === "darwin"
      ? {
          titleBarStyle: "hidden" as const,
          trafficLightPosition: UPDATE_STATUS_WINDOW_TRAFFIC_LIGHT_POSITION,
        }
      : process.platform === "win32"
        ? {
            titleBarStyle: "hidden" as const,
            titleBarOverlay: true,
          }
        : {}),
    transparent: false,
    backgroundColor: "#ffffff",
    title: "",
    icon: iconPath,
    parent: parentWindow,
    modal: false,
    autoHideMenuBar: true,
    webPreferences: {
      preload: preloadPath,
      contextIsolation: true,
      nodeIntegration: false,
      webviewTag: false,
      additionalArguments: [`--device-id=${deviceMid}`],
    },
  });
  // æ›´æ–°çª—å£è¦ä¿ç•™ç³»ç»Ÿçª—å£æŽ§ä»¶ï¼Œä½†ä¸èƒ½å…è®¸ç¼©æ”¾æˆ–å…¨å±ã€‚
  // æž„é€ å‚æ•°ä¹‹å¤–å†æ˜¾å¼é”å®šä¸€æ¬¡ï¼Œé¿å…ä¸åŒå¹³å°å¯¹æ ‡é¢˜æ æŽ§ä»¶èƒ½åŠ›çš„é»˜è®¤å¤„ç†ä¸ä¸€è‡´ã€‚
  win.setResizable(false);
  win.setMinimizable(true);
  win.setMaximizable(false);
  win.setFullScreenable(false);
  if (process.platform === "darwin") {
    syncUpdateStatusWindowChrome(win);
  }
  syncUpdateStatusWindowClosePolicy(win);
  syncUpdateStatusWindowLayout(win);

  updateStatusWindow = win;
  const disposeAutoUpdaterStateListener = onAutoUpdaterStateChanged(() => {
    syncUpdateStatusWindowClosePolicy(win);
    syncUpdateStatusWindowLayout(win);
  });
  const showUpdateStatusWindow = () => {
    if (win.isDestroyed()) {
      return;
    }
    if (!win.isVisible()) {
      win.center();
      syncUpdateStatusWindowChrome(win);
      win.show();
      syncUpdateStatusWindowChrome(win);
    }
    win.moveTop();
    win.focus();
    win.setAlwaysOnTop(true, "floating");
    setTimeout(() => {
      if (!win.isDestroyed()) {
        win.setAlwaysOnTop(false);
      }
    }, 250);
    logger.info(
      `[auto-update] update status window shown visible=${win.isVisible()} focused=${win.isFocused()} bounds=${JSON.stringify(win.getBounds())}`,
    );
  };
  win.webContents.on("dom-ready", () => {
    logger.info("[auto-update] update status window dom-ready");
    syncAutoUpdaterStateToWindow(win);
    syncReadyUpdateToWindow(win);
    syncPostUpdateReleaseNotesToWindow(win);
    // æ›´æ–°çª—å£åœ¨å¼€å‘æ€æˆ–éƒ¨åˆ† macOS æ¸²æŸ“è·¯å¾„ä¸‹ä¸ä¸€å®šç¨³å®šè§¦å‘ ready-to-showã€‚
    // åŠ è½½å®ŒæˆåŽä¹Ÿå°è¯•æ˜¾ç¤ºï¼Œé¿å…çª—å£å·²åŠ è½½å´ä¿æŒéšè—ï¼Œè®©æ›´æ–°å…¥å£çœ‹èµ·æ¥æ— å“åº”ã€‚
    setTimeout(showUpdateStatusWindow, 0);
  });
  win.once("ready-to-show", () => {
    showUpdateStatusWindow();
  });
  win.on("close", (event) => {
    if (forceQuitRef.current || !isUpdateStatusWindowCloseLocked(getAutoUpdaterState())) {
      return;
    }
    // ä¸‹è½½å¼€å§‹åŽæ›´æ–°çª—å£æ‰¿æ‹…å®‰è£…çŠ¶æ€åé¦ˆï¼Œç”¨æˆ·ä»å¯æœ€å°åŒ–ï¼Œä½†ä¸èƒ½è¯¯å…³é—­çª—å£ã€‚
    // close äº‹ä»¶å…œåº•æ‹¦æˆª native close / å¿«æ·é”®è·¯å¾„ï¼ŒsetClosable(false) åªè´Ÿè´£ç³»ç»ŸæŽ§ä»¶çŠ¶æ€ã€‚
    event.preventDefault();
    if (win.isMinimized()) {
      win.restore();
    }
    win.show();
    win.focus();
  });
  win.on("closed", () => {
    disposeAutoUpdaterStateListener();
    if (updateStatusWindow === win) {
      updateStatusWindow = null;
    }
  });

  loadWindow(win, "index", {
    restoreSession: false,
    supportsSettings: false,
    windowKind: "update-status",
    locale: currentApplicationLocale,
  });
}

function createWindowInstance(startupBootstrap: StartupWindowBootstrap = {}) {
  const runtimeProcessEnvPreparation = takeRuntimeProcessEnvPreparation();
  const win = createWindow({
    iconPath,
    preloadPath,
    logger,
    forceQuitRef,
    handleBeforeClose: (win, label) =>
      handleDesktopWindowCloseRequest({
        platform: process.platform,
        forceQuit: forceQuitRef.current,
        explicitQuitRequested: explicitQuitRef.current,
        closeToTrayOnWindows,
        isLastWindow: getMainApplicationWindows().length === 1,
        label,
        logger,
        shouldConfirmQuit: shouldConfirmAppQuit(),
        confirmQuit: () => confirmAppQuit(win),
        requestQuit: () => {
          markForceQuit(`last-window-close:${label}`);
          app.quit();
        },
        hideWindow: () => win.hide(),
      }),
    windowHostProcessMap,
    onHostProcessReady: (windowKey) => cuaPipFocusRouter.refreshWindow(windowKey),
    awaitFirstHostSpawnDecision,
    spawnHostProcess: (win, label, initMessage) =>
      spawnHostProcess(
        win,
        label,
        {
          ...initMessage,
          zcodeBuiltinProviderConfigFilePath: resolveZCodeBuiltinProviderConfigFilePath({
            env: { ...hostProcessLocalEnv, ...process.env },
          }),
        },
        {
          hostProcessLocalEnv,
          desktopContextPromptEnabled: resolveDesktopContextPromptEnabledForHost,
          logger,
          broadcastHub,
          taskRealtimeBus,
          windowHostProcessMap,
          hostRunningTaskCountMap,
          onCuaOperationStateChanged: (source, event) =>
            windowsCuaOperationIndicator.handleState(source, event),
          onCuaOperationStateSourceExited: (source) =>
            windowsCuaOperationIndicator.clearSource(source),
          onAgentProcessExited: (event) => reportAgentProcessExitToArms(event, logger),
          onAgentProcessError: (event) => reportAgentProcessSpawnErrorToArms(event, logger),
          onAgentProcessException: (event) => reportAgentProcessExceptionToArms(event, logger),
          onAgentProcessReady: (event) => reportAgentProcessReadyToArms(event, logger),
          onAgentProcessSpawned: (event) => reportAgentProcessStartToArms(event, logger),
          onMcpTelemetry: (message) =>
            reportMcpTelemetryToArms(message.event, message.runtimeSurface),
          onSessionCreateTelemetry: (message) => {
            void appTelemetryCore.reportEvent(message.event).catch(() => {});
          },
          onCronRunResult: forwardCronRunResult,
          onOffPeakRunResult: forwardOffPeakRunResult,
          onCronSchedulerWakeRequested: wakeCronScheduler,
          onOffPeakSchedulerWakeRequested: wakeOffPeakScheduler,
          authorizeLocalMediaPreviewPath: localMediaPreviewPathRegistry.authorize,
          // browser-useï¼šmain ç”¨ WebContentsView+CDP æ‰§è¡Œå‘½ä»¤ã€‚
          handleBrowserExecuteRequest: ({ win: browserWin, ...request }) =>
            runBrowserCommandOnView({ win: browserWin, ...request }),
        },
        {
          taskRealtime: {
            workspaceKeys: windowWorkspaceMap.get(win.id) ?? [],
            onHostId: (hostId) => {
              windowTaskRealtimeHostIdMap.set(win.id, hostId);
            },
          },
        },
      ),
    disposeHostProcess: (child, label, forceKillDelayMs) =>
      disposeHostProcess(
        child,
        label,
        disposingHostProcessTimers,
        logger,
        label.includes("window-closed")
          ? activeAppShutdownPolicy.forceKillDelayMs
          : forceKillDelayMs,
      ),
    syncAutoUpdaterStateToWindow,
    syncReadyUpdateToWindow,
    syncPostUpdateReleaseNotesToWindow,
    disposeRemoteWorkspaceSessionsForWindow:
      remoteSessionManager.disposeRemoteWorkspaceSessionsForWindow,
    reattachRemoteWorkspaceSessionsForWindow:
      remoteSessionManager.reattachRemoteWorkspaceSessionsForWindow,
    bootstrap: {
      restoreSession: startupBootstrap.restoreSession,
      initialWorkspacePath: startupBootstrap.initialWorkspacePath,
      initialWorkspacePurpose: startupBootstrap.initialWorkspacePurpose,
      unavailableWorkspacePath: startupBootstrap.unavailableWorkspacePath,
    },
    agentWarmupTargets: startupBootstrap.agentWarmupTargets,
    // startupBootstrap åªæ ‡è®° active workspace æ˜¯å¦ä¸å¯ç”¨ï¼Œä½† local Host ä¼šä¸ºæ‰€æœ‰
    // å·²æ¢å¤ workspace å»ºç«‹åŽå°ç´¢å¼•ã€‚å§‹ç»ˆæ³¨å…¥ canonical fallbackï¼Œæ‰èƒ½è¦†ç›–éž active åŽ†å²ç›®å½•å·²åˆ é™¤çš„æƒ…å†µã€‚
    agentSpawnFallbackCwd: getConversationWorkspaceDir(),
    deviceMid,
    runtimeProcessEnvPatchPromise: runtimeProcessEnvPreparation.patchPromise,
    runtimeProcessEnvFallbackPatch: runtimeProcessEnvPreparation.fallbackPatch,
    initialDesktopZoomLevel: currentDesktopZoomLevel,
    initialWindowSize: currentDesktopWindowSize,
    currentApplicationLocale: () => currentApplicationLocale,
    resolveBrowserViewOwner: (webContentsId) =>
      browserGuestManager.getTabOwnerByWebContentsId(webContentsId),
    persistWindowSize: async (state) => {
      currentDesktopWindowSize = state;
      await mainSettingService.update({ desktopWindowSize: state });
    },
  });
  registerStabilityMainWindow(win);
  return win;
}

registerDeepLinkProtocol(logger, { iconPath: linuxDesktopIntegrationIconPath });
app.on("open-url", (event, url) => {
  event.preventDefault();
  const workspacePath = extractOpenWorkspacePathFromDeepLinkUrl(url);
  if (workspacePath && forceUpdateMainWindowCreationBlocked) {
    logger.warn("[force-update] å·²å¿½ç•¥å¼ºåˆ¶å‡çº§æœŸé—´çš„ open-url workspace è¯·æ±‚");
    focusForceUpdateGateWindow();
    return;
  }
  if (workspacePath && getApplicationWindowsExcludingCuaIndicator().length === 0) {
    // macOS å†·å¯åŠ¨ Finder Service ä¼šå…ˆè§¦å‘ open-urlï¼Œå†åˆ›å»ºé¦–çª—ã€‚
    // æŠŠç›®æ ‡ç›®å½•æŒ‰ deep link æ¥æºè®°å½•ï¼Œé¦–çª— bootstrap å‰ä»è¦èµ°ç¡®è®¤ gateã€‚
    startupOpenWorkspaceRequest = { path: workspacePath, source: "deep-link" };
    if (app.isReady()) {
      void primaryWindowCoordinator.ensurePrimaryWindow("open-url-workspace");
    }
    return;
  }
  handleDeepLink(url, logger, {
    confirmationCopy: resolveExternalWorkspaceConfirmationCopy(),
    resolveApplicationWindow: () => getApplicationWindowsExcludingCuaIndicator()[0] ?? null,
  });
});
const gotTheLock = app.requestSingleInstanceLock(createDeepLinkSingleInstanceData(process.argv));
if (!gotTheLock) {
  app.quit();
}
app.on("second-instance", (_event, argv, _workingDirectory, additionalData) => {
  if (
    handleSecondInstanceWorkspaceRequest({
      additionalData,
      argv,
      focusForceUpdateGateWindow,
      forceUpdateBlocked: forceUpdateMainWindowCreationBlocked,
      handleDeepLink: (url, options) => handleDeepLink(url, logger, options),
      handleOpenWorkspacePath: (path, options) =>
        handleOpenWorkspacePath(path, logger, {
          allowWithoutReadyWindow: true,
          ...options,
          resolveApplicationWindow:
            options?.resolveApplicationWindow ??
            (() => getApplicationWindowsExcludingCuaIndicator()[0] ?? null),
        }),
      resolveApplicationWindow: () => getApplicationWindowsExcludingCuaIndicator()[0] ?? null,
      logger,
      workspaceConfirmationCopy: resolveExternalWorkspaceConfirmationCopy(),
    })
  ) {
    return;
  }

  const win = getApplicationWindowsExcludingCuaIndicator()[0];
  if (win) {
    if (win.isMinimized()) {
      win.restore();
    }
    if (!win.isVisible()) {
      win.show();
    }
    win.focus();
  }
});

app.whenReady().then(async () => {
  markMainLaunchAppReady();
  installLocalMediaPreviewProtocol(session.defaultSession.protocol, {
    isPathAuthorized: localMediaPreviewPathRegistry.isAuthorized,
  });
  // Electron çš„ net.request åªèƒ½åœ¨ app ready åŽä½¿ç”¨ï¼›ç°åº¦è¯·æ±‚ä»æ˜¯æ—è·¯é¢„çƒ­ï¼Œä¸é˜»å¡žé¦–ä¸ª Hostã€‚
  void desktopContextPromptRollout?.refresh();
  installBrowserRestoreBootstrapProtocol(
    session.fromPartition(EMBEDDED_BROWSER_PARTITION).protocol,
  );
  // Bootstrap: ä»Žè®¾ç½®æ–‡ä»¶è¯»å–è‡ªå®šä¹‰æ•°æ®ç›®å½•ï¼Œåœ¨æ‰€æœ‰ host è¿›ç¨‹å¯åŠ¨å‰ç”Ÿæ•ˆ
  let loadedBootstrapLocale = false;
  let bootstrapSettings: AppSettings | undefined;
  try {
    bootstrapSettings = await mainSettingService.get();
    if (bootstrapSettings.dataBaseDir) {
      setDataBaseDir(bootstrapSettings.dataBaseDir);
    }
    if (bootstrapSettings.locale) {
      loadedBootstrapLocale = true;
      currentApplicationLocale = bootstrapSettings.locale;
    }
    closeToTrayOnWindows = bootstrapSettings.closeToTrayOnWindows ?? true;
    keepAwakeWhileRunning = bootstrapSettings.keepAwakeWhileRunning ?? false;
    currentDesktopZoomLevel = clampDesktopZoomLevel(bootstrapSettings.desktopZoomLevel ?? 0);
    currentDesktopWindowSize = bootstrapSettings.desktopWindowSize;
    // å…¨å±€ keep-awakeï¼šå¯åŠ¨æ—¶è‹¥è®¾ç½®å·²å¼€ï¼Œç«‹åˆ»æŒæœ‰ powerSaveBlockerï¼Œä¸å¿…ç­‰è®¾ç½®å˜æ›´äº‹ä»¶ã€‚
    reconcileKeepAwakeBlocker();
  } catch {
    // è¯»å–å¤±è´¥ä¸å½±å“å¯åŠ¨ï¼Œä½¿ç”¨é»˜è®¤ homedir
  }

  // scheduler ä¹Ÿä¼šæ‰“å¼€ tasks-indexï¼›ç­‰ Host å®Œæˆç»Ÿä¸€å‡†å¤‡ï¼Œé¿å…åœ¨å¯åŠ¨é¡µå‡ºçŽ°å‰æŠ¢å…ˆè¿ç§»ã€‚
  configureDatabaseStartupQuit(() => {
    markExplicitQuit("database-startup-exit");
    app.quit();
  });
  onLocalDatabaseStartupReady(() => {
    try {
      cronScheduler = spawnCronScheduler({
        hostProcessLocalEnv,
        logger,
        resolveDispatchHost: resolveCronDispatchHost,
        // keep-awake å·²æ”¹ä¸ºçº¯è®¾ç½®é©±åŠ¨ï¼›è®¡æ•°ä¸ŠæŠ¥ä¿ç•™ç»™åŽç»­è¯Šæ–­/é…é¢ç”¨é€”ï¼Œä¸å†è”åŠ¨ blockerã€‚
        onOffPeakActiveCountChanged: () => {},
      });
    } catch (error) {
      logger.error("[cron-scheduler] failed to spawn scheduler process:", error);
    }
  });

  if (process.platform === "win32") {
    // æ‰“åŒ…æ€å¿…é¡»ä¸Ž NSIS å¿«æ·æ–¹å¼ä½¿ç”¨åŒä¸€ AUMIDï¼Œå¦åˆ™ Shell æŠŠå®ƒä»¬å½“æˆä¸åŒåº”ç”¨ã€‚
    // ä½¿ç”¨æž„å»ºæœŸäº§å“èº«ä»½ï¼Œä¸ä¾èµ–ç”¨æˆ·æœºå™¨çŽ¯å¢ƒï¼›å¼€å‘æ€ç»§ç»­ä¿æŒç‹¬ç«‹èº«ä»½ã€‚
    app.setAppUserModelId(
      resolveWindowsAppUserModelIdForFlavor(ZCODE_PRODUCT_FLAVOR, { isPackaged: app.isPackaged }),
    );
  }

  applyAppIcon(iconPath);
  if (!loadedBootstrapLocale) {
    currentApplicationLocale = resolveSystemApplicationLocale();
  }
  installFinderOpenFolderWorkflow({
    platform: process.platform,
    locale: currentApplicationLocale,
    homeDir: app.getPath("home"),
    logger,
  });
  await installWindowsOpenFolderContextMenu({
    platform: process.platform,
    executablePath: process.execPath,
    argv: process.argv,
    isDefaultApp: Boolean(process.defaultApp),
    locale: currentApplicationLocale,
    logger,
  });
  try {
    await applyDesktopChromiumNetworkPolicies(session, bootstrapSettings ?? {}, logger);
  } catch (error) {
    logger.warn("[desktop-network] Chromium network policy bootstrap failed:", error);
  }

  await hydratePendingPostUpdateReleaseNotes(mainSettingService);
  logWindowsBundledRuntimeIntegrityDiagnostic();

  // å¯åŠ¨è‡ªåŠ¨æ›´æ–°æ£€æŸ¥ï¼ˆåŽå°æ‰§è¡Œï¼Œä¸é˜»å¡žä¸»ç•Œé¢ï¼‰
  // Preview èº«ä»½æ— è®ºè¿žæŽ¥å“ªä¸ªåŽç«¯éƒ½ä¸è‡ªåŠ¨æ›´æ–°ï¼šstable feed ä¸Šåªåˆ†å‘æ­£å¼ ZCode å®‰è£…åŒ…ï¼Œ
  // ä¸å‘ Preview æ¸ é“æä¾›æ›´æ–°ã€‚
  void initAutoUpdater({
    enabled: ZCODE_PRODUCT_FLAVOR === "production",
    onBeforeQuitAndInstall: async () => {
      notifyStabilityLifecycle("update_install");
      await prepareAppQuit("auto-update quitAndInstall", "update-install");
      if (process.platform === "win32") {
        await prepareWindowsProcessesForUpdateInstall();
      }
    },
    settingService: mainSettingService,
    locale: currentApplicationLocale,
    deviceMid,
    resolveEndpointOrigin: resolveCurrentZCodeEndpointOrigin,
    updateFeedSource: resolveUpdateFeedSourceFromStartupConfig({
      argv: process.argv,
      env: process.env,
    }),
  });

  if (process.platform === "darwin" || process.platform === "win32") {
    app.clearRecentDocuments();
  }

  rebuildMenu();
  configureDockMenu(
    () =>
      getDesktopMenuLabelByLocale(
        currentApplicationLocale,
        desktopMenuMessageIds.dockShowCurrentWindow,
      ),
    () => showCurrentWindowFromDock(primaryWindowCoordinator),
  );
  createWindowsDesktopTray({
    getLocale: () => currentApplicationLocale,
    showCurrentWindow: () =>
      primaryWindowCoordinator.ensurePrimaryWindow("tray-show-current-window"),
    executeDesktopCommand: executeDesktopCommandForApp,
    quitApp: () => {
      markExplicitQuit("tray-quit");
      app.quit();
    },
    logger,
  });

  registerPlatformIpcHandlers({
    fetchHelpConfig: readHelpConfig,
    logger,
    // CDP-on-guest pivotï¼šrenderer `<webview>` dom-ready ä¸ŠæŠ¥ guest webContentsId â†’ attachã€‚
    attachBrowserGuest: (key, webContentsId, options) => {
      const result = browserGuestManager.attachGuest(key, webContentsId, options);
      if (result.ok && options?.windowId !== undefined) {
        embeddedBrowserDialogController.bindGuest(key, webContentsId, options.windowId);
      }
      return result;
    },
    updateBrowserGuestViewport: (tabId, viewport, windowId, desktopZoomFactor) =>
      browserGuestManager.updateViewportFromRenderer(tabId, viewport, windowId, desktopZoomFactor),
    reportBrowserScreenshotSurfaceReady: (windowId, senderWebContentsId, payload) => {
      logger.debug("[browser-screenshot-surface] renderer ready", {
        windowId,
        senderWebContentsId,
        requestId: payload.requestId,
        tabId: payload.tabId,
        webContentsId: payload.webContentsId,
        viewport: payload.viewport,
        surfaceScale: payload.surfaceScale,
      });
      browserScreenshotSurfaceCoordinator.handleReady({
        windowId,
        senderWebContentsId,
        payload,
      });
    },
    browserViewResidencyHandlers: {
      detachBrowserGuest: (key, webContentsId, windowId) =>
        browserGuestManager.detachGuestBeforeReplacement(key, webContentsId, windowId),
      closeBrowserTab: (payload) => browserGuestManager.closeTabFromRenderer(payload),
      reportBrowserTabResidency: (payload) => browserGuestManager.reportResidency(payload),
      acknowledgeBrowserTabSuspend: (payload) => browserGuestManager.acknowledgeSuspend(payload),
      ensureBrowserTabResident: (payload) =>
        browserGuestManager.ensureResidentFromRenderer(payload),
      restoreBrowserTabs: (payload) => browserGuestManager.restoreTabs(payload),
    },
    applyApplicationLocale: async (locale) => {
      currentApplicationLocale = locale;
      windowsCuaOperationIndicator.refreshContent();
      rebuildMenu();
      for (const win of getApplicationWindowsExcludingCuaIndicator()) {
        if (!win.isDestroyed()) {
          win.webContents.send(PlatformChannels.ApplicationLocaleChanged, currentApplicationLocale);
        }
      }
      installFinderOpenFolderWorkflow({
        platform: process.platform,
        locale: currentApplicationLocale,
        homeDir: app.getPath("home"),
        logger,
      });
      // Windows Explorer å³é”®èœå•æ˜¯æ³¨å†Œè¡¨æŒä¹…é¡¹ï¼Œrenderer åˆ‡æ¢è¯­è¨€ä¸ä¼šè‡ªåŠ¨åˆ·æ–°ã€‚
      // è¿™é‡Œè·Ÿ macOS Finder Service ä¸€æ ·åœ¨ locale å˜åŒ–æ—¶é‡å†™èœå•æ–‡æ¡ˆï¼Œé¿å…ç»§ç»­æ˜¾ç¤ºæ—§è¯­è¨€ã€‚
      await installWindowsOpenFolderContextMenu({
        platform: process.platform,
        executablePath: process.execPath,
        argv: process.argv,
        isDefaultApp: Boolean(process.defaultApp),
        locale: currentApplicationLocale,
        logger,
      });
      configureDockMenu(
        () =>
          getDesktopMenuLabelByLocale(
            currentApplicationLocale,
            desktopMenuMessageIds.dockShowCurrentWindow,
          ),
        () => showCurrentWindowFromDock(primaryWindowCoordinator),
      );
    },
    focusWorkspaceInExistingWindow: (path, extra) =>
      focusWorkspaceInExistingWindow(path, windowWorkspaceMap, extra),
    windowWorkspaceMap,
    windowUnreadCountMap,
    resolveSystemLocale: resolveSystemApplicationLocale,
    currentApplicationLocale: () => currentApplicationLocale,
    executeDesktopCommand: executeDesktopCommandForApp,
    acknowledgePostUpdateReleaseNotes: (version) =>
      acknowledgePostUpdateReleaseNotes(version, mainSettingService),
    syncActiveTaskSession: (windowId, sessionId) =>
      cuaPipFocusRouter.updateActiveSession(windowId, sessionId),
    syncTaskRealtimeWorkspaceKeys: (windowId, workspaceKeys) => {
      const hostId = windowTaskRealtimeHostIdMap.get(windowId);
      if (hostId) {
        taskRealtimeBus.updateHostWorkspaceKeys(hostId, workspaceKeys);
      }
    },
    getUpdateState: getAutoUpdaterState,
    openUpdateStatusWindow,
    getAutoUpdatePreferences,
    setAutoDownloadAndInstallUpdates,
    getDesktopSessionActivity: () => ({
      runningAgentSessionCount: getRunningAgentSessionCount(),
    }),
    syncAppSettings: syncImmediateAppSettings,
    setShortcutRecordingActive,
    deviceMid,
  });

  disposeRendererActionTraceIpc = registerRendererActionTraceIpc({
    rollout: rendererActionTraceRollout,
    broker: rendererActionTraceBroker,
    env: process.env,
    logger,
  });

  registerRemoteIpcHandlers({
    logger,
    appTelemetryRuntime,
    onOAuthCallbackHandledSideEffect: () => {
      void armsUserIdentitySync.refresh();
    },
    appTelemetryCore,
    reportRemoteUsageEvent: reportRemoteUsageEventForRenderer,
    armsCustomContext: {
      deviceMid,
      platform: process.platform,
      appVersion: ZCODE_VERSION,
      armsEnv: mapZCodeEnvToArmsRumEnv(desktopRuntimeEnv),
    },
    finalArmsCustomEventE2EEnabled: shouldEnableE2ETestBridge(process.env),
    createRemoteWorkspaceSession: remoteSessionManager.createRemoteWorkspaceSession,
    getRemoteConnectionStats: remoteSessionManager.getRemoteConnectionStats,
    disposeRemoteWorkspaceSession: remoteSessionManager.disposeRemoteWorkspaceSession,
    cancelPendingRemoteWorkspaceSessionsForWindow:
      remoteSessionManager.cancelPendingRemoteWorkspaceSessionsForWindow,
    bindRemoteWorkspaceSessionContext: remoteSessionManager.bindRemoteWorkspaceSessionContext,
    confirmRendererAttachmentReady: remoteSessionManager.confirmRendererAttachmentReady,
    isDockerDaemonAvailable,
    listAvailableWSLDistros,
    listAvailableDockerContainers,
    listSSHConfigAliases,
  });

  // ç­‰å¾… ARMS å®Œæˆ initï¼ˆå«æ¸²æŸ“è¿›ç¨‹æ³¨å…¥ç›‘å¬ï¼‰ï¼Œé¿å…é¦–çª— dom-ready æ—©äºŽ SDK æ³¨å†Œå¯¼è‡´æ— ä¸ŠæŠ¥
  await armsInitPromise;

  // ARMS init å®ŒæˆåŽé¦–æ¬¡å†™å…¥ user.nameï¼ˆè½ device_midï¼‰
  void armsUserIdentitySync.refresh();

  // æœªé…ç½® ARMS ç«¯ç‚¹æ—¶ä¸åˆå§‹åŒ–ä¸ŠæŠ¥ contextï¼Œé¿å…æŠŠç©ºè½¬è¯¯å½“æˆå·²å¯ç”¨ã€‚
  if (ZCODE_TELEMETRY_ENABLED && ZCODE_ARMS_RUM_ENDPOINT) {
    configureDesktopStabilityTelemetry({
      deviceMid,
      platform: process.platform,
      appVersion: ZCODE_VERSION,
      armsEnv: mapZCodeEnvToArmsRumEnv(desktopRuntimeEnv),
    });
    configureDesktopResourceTelemetry({
      deviceMid,
      platform: process.platform,
      appVersion: ZCODE_VERSION,
      armsEnv: mapZCodeEnvToArmsRumEnv(desktopRuntimeEnv),
    });
    configureDesktopNetworkTelemetry({
      deviceMid,
      platform: process.platform,
      appVersion: ZCODE_VERSION,
      armsEnv: mapZCodeEnvToArmsRumEnv(desktopRuntimeEnv),
    });
  }
  configureDesktopMcpTelemetry({
    deviceMid,
    appVersion: ZCODE_VERSION,
    armsEnv: mapZCodeEnvToArmsRumEnv(desktopRuntimeEnv),
  });
  registerDesktopStabilityMonitors(logger, crashCapturePaths);
  registerDesktopResourceTelemetry(logger);
  // ä¸»çª—å£ renderer çš„ 60 ç§’ heap æ ·æœ¬å…¥å£ï¼›éš App ç”Ÿå‘½å‘¨æœŸå¸¸é©»ï¼Œåªæ³¨å†Œä¸€æ¬¡ã€‚
  registerRendererHeapSampleIpc();
  const defaultDataBaseDir = process.env.HOME?.trim() || homedir();
  registerDesktopZCodeDataSizeTelemetry({
    context: {
      appVersion: ZCODE_VERSION,
      armsEnv: mapZCodeEnvToArmsRumEnv(desktopRuntimeEnv),
      dataRootKind:
        resolve(getDataBaseDir()) === resolve(defaultDataBaseDir) ? "default" : "custom",
      deviceMid,
      platform: process.platform,
    },
    getSystemIdleTimeSeconds: () => powerMonitor.getSystemIdleTime(),
    isAppBackground: () => resolveResourceUsageScene() === "background",
    isZCodeBusy: () => getRunningAgentSessionCount() > 0,
    logger,
    rootPath: getZCodeDataRootDir(),
    stateFile: join(app.getPath("userData"), "zcode-data-size-telemetry.json"),
  });
  registerDesktopNetworkTelemetry(logger);

  // æœ¬åœ°æœªæ‰“åŒ… dev æž„å»ºï¼ˆapp.isPackaged === falseï¼‰å¿…é¡»è·³è¿‡è¿œç«¯å¼ºåˆ¶å‡çº§ gateã€‚
  // åŽŸå› ï¼šforce-update gate åªçœ‹ ZCODE_ENV === "production"ï¼Œä½† dev æž„å»ºï¼ˆå¦‚ dev:desktop:cua
  // è¿žçœŸå®žåŽç«¯æµ‹ computer useï¼‰è™½æŒ‡å‘ production åŽç«¯ï¼Œç‰ˆæœ¬å·å´æ»žåŽäºŽçº¿ä¸Š releaseï¼ˆfeature
  // åˆ†æ”¯ä¸ bump ç‰ˆæœ¬ï¼‰ï¼Œä¼šè¢« release minimalVersion è¯¯åˆ¤ä¸º"éœ€å¼ºåˆ¶å‡çº§"è€Œå¯åŠ¨ç§’é€€ã€‚force-update
  // æ˜¯é¢å‘æ‰“åŒ…å‘å¸ƒå®¢æˆ·ç«¯çš„å®‰å…¨é—¨ï¼Œå¯¹æœªæ‰“åŒ… dev è¿è¡Œæ—¶æ— æ„ä¹‰ã€‚æ‰“åŒ…ç‰ˆ app.isPackaged === trueï¼Œ
  // gate ç…§å¸¸ç”Ÿæ•ˆï¼Œå¯¹çœŸå®žç”¨æˆ·é›¶å½±å“ã€‚
  const skipForceUpdateForLocalDevRuntime = !app.isPackaged;
  const forceUpdateGuardResult =
    ZCODE_PRODUCT_FLAVOR === "production" && !skipForceUpdateForLocalDevRuntime
      ? await maybeBlockStartupForForceUpdate({
          locale: currentApplicationLocale,
          logger,
          endpointOrigin: await resolveCurrentZCodeEndpointOrigin(),
          onBlocked: () => {
            forceUpdateMainWindowCreationBlocked = true;
          },
        })
      : { blocked: false };
  if (ZCODE_PRODUCT_FLAVOR !== "production") {
    logger.info("[force-update] Preview è·³è¿‡è¿œç«¯å¼ºåˆ¶å‡çº§æ£€æŸ¥");
  } else if (skipForceUpdateForLocalDevRuntime) {
    logger.info("[force-update] æœ¬åœ° dev æž„å»ºï¼ˆæœªæ‰“åŒ…ï¼‰è·³è¿‡è¿œç«¯å¼ºåˆ¶å‡çº§æ£€æŸ¥");
  }
  if (forceUpdateGuardResult.blocked) {
    return;
  }

  logger.info("[startup] åˆ›å»ºä¸»çª—å£");
  await primaryWindowCoordinator.ensurePrimaryWindow("app-ready");

  const primaryWindow = getApplicationWindowsExcludingCuaIndicator()[0];
  if (primaryWindow) {
    scheduleReportPerfAppStartAfterMainViewReady(primaryWindow.webContents, logger);
  }

  // å¯åŠ¨åŽæ£€æµ‹ CPU æž¶æž„æ˜¯å¦åŒ¹é…ï¼ˆå¦‚ Apple èŠ¯ç‰‡è¯¯è£… x64 ç‰ˆæœ¬ç» Rosetta è½¬è¯‘è¿è¡Œï¼‰ï¼Œ
  // å‘½ä¸­åŽå¼‚æ­¥å¼¹æ¡†æç¤ºå®‰è£…åŽŸç”Ÿæž¶æž„ç‰ˆæœ¬ï¼Œä¸é˜»å¡žä¸»ç•Œé¢ã€‚
  void maybeWarnArchitectureMismatch({
    locale: currentApplicationLocale,
    logger,
    parentWindow: getApplicationWindowsExcludingCuaIndicator()[0] ?? null,
    icon: nativeImage.createFromPath(iconPath),
  }).catch((error) => {
    logger.warn("[architecture] æž¶æž„æ£€æµ‹å¼¹æ¡†å¤±è´¥:", error);
  });

  const protocolUrl = extractDeepLinkUrlFromArgs(process.argv);
  if (startupDeepLinkConsumptionGate.shouldHandleReadyProtocolUrl(protocolUrl)) {
    handleDeepLink(protocolUrl, logger, {
      confirmationCopy: resolveExternalWorkspaceConfirmationCopy(),
      resolveApplicationWindow: () => getApplicationWindowsExcludingCuaIndicator()[0] ?? null,
    });
  }
});

app.on("browser-window-created", (_, win) => {
  const windowWebContentsId = win.webContents.id;
  win.on("closed", () => {
    browserScreenshotSurfaceCoordinator.handleWindowDestroyed(win.id);
    browserGuestManager.closeWindow(win.id);
    windowWorkspaceMap.delete(win.id);
    windowTaskRealtimeHostIdMap.delete(win.id);
    if (windowUnreadCountMap.delete(win.id)) {
      syncApplicationUnreadBadge(windowUnreadCountMap);
    }
    // Electron è¿›å…¥ closed å›žè°ƒæ—¶ï¼Œwin.webContents å¯èƒ½å·²ç»è¢«é”€æ¯ã€‚
    // ä¹‹å‰è¿™é‡ŒçŽ°å– win.webContents.idï¼Œä¼šåœ¨å…³çª—æ”¶å°¾é˜¶æ®µæŠ›å‡º "Object has been destroyed"ã€‚
    // æ”¹ä¸ºåœ¨çª—å£åˆ›å»ºæ—¶ç¼“å­˜ webContents idï¼Œç¡®ä¿æ¸…ç† OAuth è·¯ç”±æ—¶ä¸å†è®¿é—®å·²é”€æ¯å¯¹è±¡ã€‚
    clearOAuthRoutesForWindow(windowWebContentsId);
    // å½•åˆ¶ä¸­å…³çª—/å´©æºƒæ—¶ renderer ä¸ä¼šå‘å¤ä½ IPCï¼Œè¿™é‡ŒæŒ‰å‘èµ· webContents å¤ä½å½•åˆ¶æ€ï¼Œ
    // é˜²æ­¢èœå• accelerator è¢«æ°¸ä¹…æ‘˜é™¤ã€‚
    resetShortcutRecordingForWebContents(windowWebContentsId);
  });
  // æ¸²æŸ“è¿›ç¨‹å´©æºƒä½†çª—å£å­˜æ´»æ—¶ closed ä¸ä¼šè§¦å‘ï¼Œå´©æºƒè·¯å¾„åŒæ ·æŒ‰ owner å¤ä½
  // ï¼ˆowner ä¸åŒ¹é…æ—¶å¤©ç„¶å¹‚ç­‰ï¼‰ã€‚
  win.webContents.on("render-process-gone", () => {
    resetShortcutRecordingForWebContents(windowWebContentsId);
  });
});
app.on("window-all-closed", () => {
  if (process.platform === "darwin") {
    // macOS: keep app running when all windows are closed
    return;
  }

  app.quit();
});
app.on("before-quit", (event) => {
  // Windows æœ€åŽçª—å£å…³é—­ä¼šåœ¨ close é˜¶æ®µæå‰ç¡®è®¤å¹¶æ ‡è®° forceQuitï¼›
  // macOS çš„ Cmd+Q / èœå•é€€å‡ºä¸ä¼šèµ°è¯¥çª—å£å…³é—­ç¡®è®¤ï¼Œå¿…é¡»åœ¨ before-quit ä¿ç•™åº”ç”¨çº§ç¡®è®¤å…œåº•ã€‚
  if (!forceQuitRef.current && shouldConfirmAppQuit() && !confirmAppQuit()) {
    event.preventDefault();
    // æ‰˜ç›˜é€€å‡ºç­‰æ˜¾å¼é€€å‡ºå¦‚æžœè¢«ç¡®è®¤æ¡†å–æ¶ˆï¼Œä¸èƒ½ç»§ç»­ä¿ç•™ explicitQuitã€‚
    // å¦åˆ™ç”¨æˆ·ä¸‹ä¸€æ¬¡ç‚¹ Windows å…³é—­æŒ‰é’®ä¼šç»•è¿‡â€œéšè—åˆ°æ‰˜ç›˜â€è®¾ç½®ï¼Œè¯¯è§¦å‘å®Œæ•´é€€å‡ºè·¯å¾„ã€‚
    explicitQuitRef.current = false;
    return;
  }

  if (!hasPreparedAppQuit) {
    localMediaPreviewPathRegistry.clear();
    event.preventDefault();
    void prepareAppQuit("app-before-quit").finally(() => {
      const remainingWindows = getApplicationWindowsExcludingCuaIndicator();
      logger.info(
        `[app-quit] preparation finished, resuming quit with windows=${remainingWindows.length}`,
      );
      // ChromeDriver å…³é—­æœ€åŽä¸€ä¸ª renderer åŽæ‰è§¦å‘ app.quit æ—¶ï¼Œ
      // ç¬¬ä¸€æ¬¡ before-quit ä¼šè¢«å¼‚æ­¥ host æ¸…ç†æ‹¦æˆªï¼›æ¸…ç†å®Œæˆæ—¶çª—å£å¯èƒ½ä»å¤„äºŽ
      // closing çŠ¶æ€ï¼Œæ­¤æ—¶é‡å…¥ app.quit ä¼šè¢« Electron å¿½ç•¥ï¼ŒChromeDriver ä¼šç­‰å¾…
      // çº¦ 70 ç§’ã€‚è¿™é‡ŒæŠŠæœ€åŽä¸€æ¬¡é€€å‡ºç»‘å®šåˆ°çœŸå®ž closed äº‹ä»¶ï¼Œä¸ä¾èµ–è¶…æ—¶çŒœæµ‹ã€‚
      if (remainingWindows.length === 0) {
        exitPreparedApp("no-windows-after-preparation");
        return;
      }

      let exitRequested = false;
      const exitAfterLastWindowClosed = () => {
        if (exitRequested || getApplicationWindowsExcludingCuaIndicator().length > 0) {
          return;
        }
        exitRequested = true;
        logger.info("[app-quit] all windows closed after preparation, exiting app");
        exitPreparedApp("all-windows-closed-after-preparation");
      };
      for (const win of remainingWindows) {
        win.once("closed", exitAfterLastWindowClosed);
      }
      app.quit();
    });
  }
});
app.on("activate", () => {
  void primaryWindowCoordinator.ensurePrimaryWindow("app-activate");
});
