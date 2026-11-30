export { App } from "./App.js";
export { AppErrorBoundary, ScopedErrorBoundary } from "./ErrorBoundary.js";
export type { ScopedErrorBoundaryVariant } from "./ErrorBoundary.js";
export { Button, buttonVariants } from "./components/ui/button.js";
export { DesktopWindowFrame } from "./DesktopWindowFrame.js";
export {
  AssistantCodeCommentFeatureProvider,
  useAssistantCodeCommentFeatureEnabled,
} from "./AssistantCodeCommentFeatureProvider.js";
export { Root } from "./Root.js";
export { UpdateStatusWindowRoot } from "./UpdateStatusWindowRoot.js";
export { ConfirmDialogHost } from "./ConfirmDialog.js";
export { Terminal } from "./Terminal.js";
export { GitGraphPane } from "./git-graph/GitGraphPane.js";
export { layoutGitGraph } from "./git-graph/layout.js";
export type {
  GitGraphCommit,
  GitGraphLayout,
  GitGraphLayoutEdge,
  GitGraphLayoutOptions,
  GitGraphLayoutRow,
  GitGraphRef,
  GitGraphRefKind,
} from "./git-graph/layout.js";
export { useTheme } from "./useTheme.js";
export type { Theme } from "./useTheme.js";
export { useTestActions } from "./test-actions.js";
export type { TestActions } from "./test-actions.js";
export { StoreProvider, useZCodeStore } from "./store/StoreProvider.js";
export type { ZCodeState } from "./store/index.js";
export {
  bindRemoteWorkspacePath,
  getRemoteWorkspaceSession,
  registerRemoteWorkspaceSession,
  unbindRemoteWorkspacePath,
  unregisterRemoteWorkspaceSession,
  useRemoteWorkspaceSessionStore,
} from "./store/remoteWorkspaceSessionStore.js";
export { registerBaseWorkspaceServices } from "./store/baseWorkspaceServicesStore.js";
export {
  REMOTE_WORKSPACE_DISCONNECTED_ERROR_CODE,
  createRemoteWorkspaceDisconnectedError,
} from "./lib/remoteWorkspaceServiceError.js";

// Hooks Ã¢â‚¬â€Ã¢â‚¬â€ Ã§Â»Å¸Ã¤Â¸â‚¬Ã§Å¡â€žÃ¦Å“ÂÃ¥Å Â¡Ã¥â€™Å’Ã¥Â¹Â³Ã¥ÂÂ°Ã¦â€œÂÃ¤Â½Å“Ã¨Â®Â¿Ã©â€”Â®Ã¥Â±â€š
export {
  ServiceProvider,
  useServices,
  useWorkspaceServices,
  PlatformProvider,
  usePlatform,
  useSelectDirectory,
  useConnectRemote,
  useReaddir,
  useSystemInfo,
  useIntranetProbe,
  useTerminal,
  useSettings,
  useRecentProjects,
  useConfirmDialog,
  useCredentials,
  useGitRepository,
  useGitActions,
} from "./hooks/index.js";

export {
  ZCodeIntlProvider,
  useZCodeIntl,
  LocaleSwitcher,
} from "./i18n/index.js";
export { ResourceManagerApp } from "./resource-manager/ResourceManagerApp.js";
export type {
  ResourceManagerAppProps,
  ResourceManagerTab,
} from "./resource-manager/ResourceManagerApp.js";
export type { IntlInstance } from "./i18n/index.js";
export {
  FileDisplayInline,
  createFileDisplayDom,
  getFileDisplayPath,
  resolveFileDisplayDescriptor,
  setDefaultFileDisplayBasePath,
} from "./lib/fileDisplay.js";
export type {
  FileDisplayDescriptor,
  FileDisplayOptions,
} from "./lib/fileDisplay.js";
export { playTaskNotificationSound } from "./lib/taskNotificationSound.js";
export {
  applyUiFontSizePx,
  loadUiFontSizePx,
  subscribeToUiFontSizeStorageChanges,
} from "./lib/uiFontSize.js";
export {
  RendererUserActionTelemetry,
  runUserAction,
  runUserActionAsync,
  setUserActionTelemetry,
  startUserAction,
} from "./lib/userActionTelemetry.js";
export {
  CORE_USER_ACTION_FEATURES,
  SETTINGS_USER_ACTION_FEATURES,
  USER_ACTION_CATALOG,
} from "./lib/userActionTraceCatalog.js";
export { setReactErrorArmsReporter } from "./lib/reactErrorArmsTelemetry.js";
export {
  NC_CODE_PRODUCT_NAME,
  PROVIDER_SETUP_DISMISSED_STORAGE_KEY,
  ZCODE_ACCOUNT_SERVICES_AVAILABLE,
  ZCODE_CODING_PLAN_AVAILABLE,
} from "./lib/productCapabilities.js";
export { recordArmsCustomEventForE2E } from "./lib/armsCustomEventObservability.js";
export {
  generateMobileDeviceFingerprint,
  setStreamClientId,
} from "./lib/streamClientId.js";
export { logger } from "./logger.js";
export {
  getBrowserUseLifecycleController,
  type BrowserUseTabStateSnapshot,
  type BrowserUseTabSummary,
} from "./browser-use/browserUseLifecycle.js";
export { GlobalDatabaseStartupLoading } from "./root/GlobalDatabaseStartupLoading.js";

export {
  LocalTtftObserver,
  setLocalTtftObserver,
} from "@/v4/telemetry/localTtftObserver.js";

export { NcagApp } from "./nc-ag/NcagApp.js";
export { NcagDagView } from "./nc-ag/NcagDagView.js";
export { ncagApi, subscribeNcagEvents } from "./nc-ag/client.js";
export * as NcagTypes from "./nc-ag/types.js";

// 副作用导入：导入即安装全页 UI 交互埋点（ghost-confirm 排查），生产默认开启。
import "./v4/uiInteractionTrace.js";
// 副作用导入：导入即安装全局崩溃/未处理 rejection 采集 + window.__zcodeDiag 聚合查询面，
// 生产默认开启。必须早于 createRoot（见 specs/client-runtime-observability.md）。
import "./diagnostics/runtimeCapture.js";
