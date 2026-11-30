/* eslint-disable max-lines -- Web Ã¥â€¦Â¥Ã¥ÂÂ£Ã©â€ºâ€ Ã¤Â¸Â­Ã§Â¼â€“Ã¦Å½â€™Ã¥ÂÂ¯Ã¥Å Â¨Ã£â‚¬ÂÃ¨Â·Â¯Ã§â€Â±Ã¤Â¸Å½ workspace shell wiringÃ¯Â¼Å’Ã¤Â¸Å½ Root.tsx Ã¥ÂÅ’Ã¦Â Â·Ã¥â€¦Ë†Ã¤Â¿ÂÃ¦Å’ÂÃ¥â€¦Â¥Ã¥ÂÂ£Ã¦â€Â¶Ã¥ÂÂ£Ã¯Â¼Å’Ã©ÂÂ¿Ã¥â€¦ÂÃ¨Â·Â¨Ã¥Â±â€šÃ§Å Â¶Ã¦â‚¬ÂÃ¦â€¹â€ Ã¦â€¢Â£Ã£â‚¬â€š */
import { createRoot } from "react-dom/client";
import {
  AppErrorBoundary,
  NcagApp,
  Root,
  ZCodeIntlProvider,
  generateMobileDeviceFingerprint,
  getBrowserUseLifecycleController,
  logger,
  playTaskNotificationSound,
  setStreamClientId,
  type Theme,
} from "@zcode/ui";
import "@zcode/ui/styles.css";
import { connectViaWebSocket } from "@zcode/client";
import { createWebAuthService } from "./auth/webAuthService.js";
import { resolveWebCommunityUrl, resolveWebHelpConfig } from "./communityUrl.js";
import {
  ConversationShareLandingLoader,
  ConversationShareLandingStatus,
} from "./share/ConversationShareLandingPage.js";
import {
  ConversationSharePreviewClient,
  resolveConversationShareRouteLocale,
} from "./share/conversationSharePreviewClient.js";
import {
  isConversationSharePath,
  resolveConversationShareCodeFromPath,
} from "./share/conversationShareRoute.js";
import type {
  BrowserGuestAttachRejectReason,
  BrowserRecordingOptions,
  ChromeBrowserDataImportResult,
  DockerContainerInfo,
  EditorInfo,
  GortexActionResult,
  GortexStatus,
  IPlatformService,
  Locale,
  PostUpdateReleaseNotesPayload,
  RemoteConnectionRuntimeLog,
  RemoteSessionClosedEvent,
  RemoteTarget,
  SaveFileResult,
  SSHConfigAliasOption,
  UpdateCheckResultPayload,
  UpdateStatePayload,
  WSLDistro,
  ZcorpStateResult,
} from "@zcode/shared";
import { WEB_DEFAULT_THEME, resolveWebInitialTheme } from "./webThemeSeed.js";

function resolveWebThemePreference(defaultTheme: Theme = WEB_DEFAULT_THEME): Theme {
  const saved = localStorage.getItem("zcode-theme");
  return resolveWebInitialTheme({ storedTheme: saved, defaultTheme });
}

// Ã¥Ë†ÂÃ¥Â§â€¹Ã¥Å’â€“Ã¤Â¸Â»Ã©Â¢ËœÃ¯Â¼Å¡Ã©Â»ËœÃ¨Â®Â¤ Zai darkÃ¯Â¼Å’Ã¥ÂÅ½Ã§Â»Â­Ã§â€Â± useTheme hook Ã¦Å½Â¥Ã§Â®Â¡
// system Ã¦Â¨Â¡Ã¥Â¼ÂÃ¤Â¸â€¹Ã©Å“â‚¬Ã¨Â¦ÂÃ¦Å¸Â¥Ã¨Â¯Â¢Ã§Â³Â»Ã§Â»Å¸Ã¥ÂÂÃ¥Â¥Â½Ã¯Â¼â€ºÃ©ÂÅ¾ system Ã¦Â¨Â¡Ã¥Â¼ÂÃ§â€ºÂ´Ã¦Å½Â¥Ã§â€Â¨Ã¥Â­ËœÃ¥â€šÂ¨Ã¥â‚¬Â¼
{
  // Ã¥Ë†â€ Ã¤ÂºÂ«Ã©Â¡ÂµÃ¦Â²Â¡Ã¦Å“â€°Ã¦Å“Â¬Ã¥Å“Â°Ã¤Â¸Â»Ã©Â¢ËœÃ©â€¦ÂÃ§Â½Â®Ã¦â€”Â¶Ã¤Â½Â¿Ã§â€Â¨Ã¦Âµâ€¦Ã¨â€°Â²Ã¯Â¼Å’Ã¥Â·Â²Ã¦Å“â€°Ã©â€¦ÂÃ§Â½Â®Ã¤Â»ÂÃ§â€žÂ¶Ã¦Â²Â¿Ã§â€Â¨Ã¯Â¼â€ºÃ¥â€¦Â¶Ã¤Â»â€“ Web Ã©Â¡ÂµÃ©ÂÂ¢Ã§Â»Â§Ã§Â»Â­Ã©Â»ËœÃ¨Â®Â¤Ã¦Â·Â±Ã¨â€°Â²Ã£â‚¬â€š
  const saved = resolveWebThemePreference(
    isConversationSharePath(window.location.pathname) ? "zai-light" : undefined,
  );
  const resolved =
    saved === "system"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
        ? "dark"
        : "light"
      : saved === "dark" || saved === "zai-dark"
        ? "dark"
        : "light";
  const appliedTheme =
    saved === "system"
      ? resolved === "dark"
        ? "zai-dark"
        : "zai-light"
      : saved === "dark"
        ? "zai-dark"
        : saved === "light"
          ? "zai-light"
          : saved;
  document.documentElement.classList.toggle("dark", resolved === "dark");
  document.documentElement.classList.toggle("theme-zai-light", appliedTheme === "zai-light");
  document.documentElement.classList.toggle("theme-zai-dark", appliedTheme === "zai-dark");
  // 恢复用户上次激活的自定义主题（运行时注入层）；主题定义由 ThemeStudio 管理。
  {
    let activeCustomThemeId: string | null = null;
    try {
      activeCustomThemeId = window.localStorage.getItem("zcode-active-custom-theme");
    } catch {
      activeCustomThemeId = null;
    }
    if (activeCustomThemeId) {
      try {
        const stored = window.localStorage.getItem("zcode-custom-themes");
        const themes: unknown = stored ? JSON.parse(stored) : [];
        const definition = Array.isArray(themes)
          ? themes.find((theme) => {
              return (
                typeof theme === "object" &&
                theme !== null &&
                "id" in theme &&
                (theme as { id?: unknown }).id === activeCustomThemeId
              );
            })
          : undefined;
        if (definition) {
          document.documentElement.setAttribute("data-zcode-theme", activeCustomThemeId);
          const styleElement = document.createElement("style");
          styleElement.id = "zcode-runtime-theme";
          document.head.append(styleElement);
          // 完整 token 展开在 React 挂载后由 themeEngine 接管；这里只先打标记，
          // 避免 web 首帧之后到 React 启动之间出现“标记丢失”的主题回退。
        }
      } catch {
        // 损坏的自定义主题存储不影响首帧。
      }
    }
  }
}

async function resolveFeedbackUrl(): Promise<string | undefined> {
  return (await resolveWebHelpConfig()).feedback_url;
}

const root = createRoot(document.getElementById("root")!);
const webAuthService = createWebAuthService();

// Ã¥Ë†ÂÃ¥Â§â€¹Ã¥Å’â€“ Web Ã§Â«Â¯Ã¦ÂµÂÃ¥Â¼Â clientIdÃ¯Â¼Å’Ã§Â¡Â®Ã¤Â¿ÂÃ¦â€°â‚¬Ã¦Å“â€° hook Ã¥Å“Â¨Ã©Â¦â€“Ã¦Â¬Â¡Ã¦Â¸Â²Ã¦Å¸â€œÃ¥â€°ÂÃ¥Â°Â±Ã¤Â½Â¿Ã§â€Â¨Ã§Â¨Â³Ã¥Â®Å¡ ID
{
  setStreamClientId(generateMobileDeviceFingerprint());
}

interface WebBootstrapResult {
  wsUrl: string;
  initialWorkspaceAbsPath?: string;
  initialWorkspaceIdentity?: string;
  initialTaskId?: string;
  restoreSession?: boolean;
  allowOpenWorkspace?: boolean;
}

async function renderConversationSharePage(): Promise<void> {
  // Ã©Â¡ÂµÃ©ÂÂ¢Ã¨Â¯Â­Ã¨Â¨â‚¬Ã¨Â·Å¸Ã©Å¡ÂÃ¨Â·Â¯Ã¥Â¾â€žÃ¥â€°ÂÃ§Â¼â‚¬Ã¯Â¼Å¡/cn/share Ã¤Â¸Â­Ã¦â€“â€¡Ã¯Â¼Å’Ã¨Â£Â¸ /share Ã¨â€¹Â±Ã¦â€“â€¡Ã£â‚¬â€š
  const routeLocale = resolveConversationShareRouteLocale(window.location.pathname);
  // index.html Ã¥â€ºÂºÃ¥Â®Å¡ lang="en"Ã¯Â¼â€ºÃ¤Â¸ÂÃ¥ÂÅ’Ã¦Â­Â¥Ã¤Â¼Å¡Ã¨Â®Â©Ã¤Â¸Â­Ã¦â€“â€¡Ã¥Ë†â€ Ã¤ÂºÂ«Ã©Â¡ÂµÃ¥Â¯Â¹Ã¦â€”Â Ã©Å¡Å“Ã§Â¢ÂÃ¤Â¸Å½Ã¦ÂµÂÃ¨Â§Ë†Ã¥â„¢Â¨Ã§Â¿Â»Ã¨Â¯â€˜Ã©Æ’Â½Ã¦Å Â¥Ã©â€â„¢Ã¨Â¯Â­Ã¨Â¨â‚¬Ã£â‚¬â€š
  document.documentElement.lang = routeLocale;
  // Ã¥Ë†â€ Ã¤ÂºÂ«Ã©Â¡ÂµÃ¥Â¿â€¦Ã©Â¡Â»Ã¨Â®Â¾Ã§Â½Â® titleÃ¯Â¼Å¡Ã¥ÂÂ¦Ã¥Ë†â„¢Ã¦ÂµÂÃ¨Â§Ë†Ã¥â„¢Â¨Ã¦Â â€¡Ã§Â­Â¾Ã¥ÂÂªÃ¦ËœÂ¾Ã§Â¤Âº index.html Ã§Å¡â€žÃ©â‚¬Å¡Ã§â€Â¨Ã¦Â â€¡Ã©Â¢ËœÃ£â‚¬â€š
  // Ã¤Â¼Å¡Ã¨Â¯ÂÃ¦Â â€¡Ã©Â¢ËœÃ¨Â¦ÂÃ§Â­â€° preview Ã¥Å Â Ã¨Â½Â½Ã¥Â®Å’Ã¯Â¼Å’Ã¥â€¦Ë†Ã§Â»â„¢Ã¤Â¸â‚¬Ã¤Â¸ÂªÃ¨Â¯Â­Ã¨Â¨â‚¬Ã¦Â­Â£Ã§Â¡Â®Ã§Å¡â€žÃ¥â€¦Å“Ã¥Âºâ€¢Ã£â‚¬â€š
  document.title =
    routeLocale === "zh-CN" ? "ZCode Ã¤Â¼Å¡Ã¨Â¯ÂÃ¥Ë†â€ Ã¤ÂºÂ«" : "ZCode Conversation Share";
  const shareCode = resolveConversationShareCodeFromPath(window.location.pathname);
  if (!shareCode) {
    root.render(
      <ConversationShareLandingStatus
        state={{ kind: "error", error: "invalid_contract" }}
        locale={routeLocale}
      />,
    );
    return;
  }

  const endpointOrigin =
    import.meta.env.VITE_ZCODE_BASE_URL?.trim().replace(/\/+$/u, "") || window.location.origin;
  const mockMode =
    import.meta.env.DEV && import.meta.env.VITE_CONVERSATION_SHARE_PREVIEW_MOCK === "true";
  // Share Ã¥Å Â Ã¨Â½Â½Ã¥Â¤Â±Ã¨Â´Â¥Ã¤Â¸ÂÃ¨Æ’Â½Ã¥ÂÂªÃ¦Å“â€°Ã©â‚¬Å¡Ã§â€Â¨ network Ã¦â€“â€¡Ã¦Â¡Ë†Ã¯Â¼Å¡Ã©Å“â‚¬Ã¨Â¦ÂÃ¥Å’ÂºÃ¥Ë†â€  mockÃ£â‚¬Âendpoint Ã©â€¦ÂÃ§Â½Â®Ã¦Ë†â€“Ã¨Â·Â¨Ã¥Å¸Å¸ fetchÃ£â‚¬â€š
  // Ã¨Â¿â„¢Ã©â€¡Å’Ã¥ÂÂªÃ¨Â®Â°Ã¥Â½â€¢Ã¨Â¿ÂÃ¨Â¡Å’Ã¦â€”Â¶Ã¨Â·Â¯Ã§â€Â±Ã¤Â¸Å½ endpointÃ¯Â¼Å’Ã¤Â¸ÂÃ¨Â®Â°Ã¥Â½â€¢Ã¥Â®Å’Ã¦â€¢Â´ pathnameÃ¯Â¼Å’Ã©ÂÂ¿Ã¥â€¦ÂÃ¦Å Å  share code Ã¥â€ â„¢Ã¥â€¦Â¥Ã¦â€”Â¥Ã¥Â¿â€”Ã£â‚¬â€š
  console.info("[conversation-share-web]", "preview_runtime_initialized", {
    browserOrigin: window.location.origin,
    routeKind: "canonical",
    endpointOrigin,
    transport: mockMode ? "mock" : "fetch",
  });
  const client = mockMode
    ? new (
        await import("./share/mockConversationSharePreviewClient.js")
      ).MockConversationSharePreviewClient()
    : new ConversationSharePreviewClient({
        baseUrl: `${endpointOrigin}/api/v1`,
      });
  const getMockToken = () =>
    mockMode && window.sessionStorage.getItem("zcode:share:mock-auth") === "owner"
      ? "mock-owner-token"
      : null;
  const onLogout = () => {
    if (mockMode) {
      window.sessionStorage.removeItem("zcode:share:mock-auth");
      window.location.reload();
      return;
    }
    void webAuthService.logout();
  };
  root.render(
    <ConversationShareLandingLoader
      shareCode={shareCode}
      client={client}
      getAccessToken={() => getMockToken() ?? webAuthService.getZCodeJwtToken()}
      onLogin={() => {
        // OAuth disabled
        if (mockMode) {
          window.sessionStorage.setItem("zcode:share:mock-auth", "owner");
          window.location.reload();
          return;
        }
        window.location.replace("/");
      }}
      onLogout={onLogout}
      locale={routeLocale}
      theme={resolveWebThemePreference("zai-light")}
    />,
  );
}

function createWebPlatform(): IPlatformService {
  return {
    canSelectFilePath: false,
    // Web Ã§Â«Â¯Ã¦â€”Â Ã¦Â³â€¢Ã¦â€°â€œÃ¥Â¼â‚¬Ã§Â³Â»Ã§Â»Å¸Ã§â€ºÂ®Ã¥Â½â€¢Ã©â‚¬â€°Ã¦â€¹Â©Ã¦Â¡â€
    selectDirectory: () => Promise.resolve(null),
    // Web Ã§Â«Â¯Ã¦â€”Â Ã¦Â³â€¢Ã¦â€°â€œÃ¥Â¼â‚¬Ã§Â³Â»Ã§Â»Å¸Ã¦â€“â€¡Ã¤Â»Â¶Ã©â‚¬â€°Ã¦â€¹Â©Ã¦Â¡â€
    selectFile: () => Promise.resolve(null),
    selectFiles: () => Promise.resolve([]),
    getPathForFile: () => null,
    createTempTextAttachment: () =>
      Promise.reject(new Error("Temporary text attachments require a desktop host")),
    onRemoteConnectionLog: () => () => {},
    onRemoteSessionClosed: () => () => {},
    // Web Ã§Â«Â¯Ã¦â€”Â Ã¥Â¤Å¡Ã§Âªâ€”Ã¥ÂÂ£Ã§Â®Â¡Ã§Ââ€
    activateOrSetWorkspace: () => Promise.resolve({ activated: false }),
    // æ™®é€š Web æ¨¡å¼ï¼ˆæµè§ˆå™¨ç›´è¿žï¼‰åªä¿è¯ server æœ¬åœ°å·¥ä½œåŒºå¯ç”¨ï¼šè¿œç¨‹ WebSocket åªæš´éœ²
    // éƒ¨åˆ† serviceï¼Œä¸Ž Root/RemoteServiceAccess éœ€è¦çš„å®Œæ•´ accessor ä¸åŒ¹é…ï¼Œç›´æŽ¥æ‰“å¼€
    // ?remote=<id> ä¼šåœ¨é¡¹ç›®å‘å¯¼æˆ–é¦–å±å¡ä½ã€‚æ¡Œé¢ç«¯ï¼ˆTauriï¼‰çš„ connectRemote èµ°å†…åµŒ
    // Rust æœåŠ¡çš„ /api/remote/* çœŸå®žè·¯ç”±ã€‚
    connectRemote(options: RemoteTarget) {
      return Promise.resolve({
        success: false,
        error: `Remote connect is not supported in this browser-only Web mode: ${options.kind}`,
      });
    },
    cancelPendingRemoteConnection: (_requestId?: string) => Promise.resolve(),
    disposeRemoteSession: () => Promise.resolve(),
    isDockerAvailable: () => Promise.resolve(false),
    listWSLDistros: () => Promise.resolve([]),
    listDockerContainers: () => Promise.resolve([]),
    listSSHConfigAliases: () => Promise.resolve([]),
    loadMcpFromUserDirectory: () => Promise.resolve({ servers: [] }),
    saveMcpToUserDirectory: () =>
      Promise.resolve({
        success: false,
        error: "MCP native directory management requires a desktop attachment",
      }),
    migrateLegacyCommonMcp: () =>
      Promise.resolve({
        servers: {},
        totalCount: 0,
        importedCount: 0,
        skippedCount: 0,
      }),
    openExternal: (url) => {
      window.open(url, "_blank", "noopener,noreferrer");
    },
    openFeedback: async () => {
      const feedbackUrl = await resolveFeedbackUrl();
      if (!feedbackUrl) {
        return;
      }
      window.open(feedbackUrl, "_blank", "noopener,noreferrer");
    },
    openCommunity: async () => {
      const locale = document.documentElement.lang === "en-US" ? "en-US" : "zh-CN";
      const communityUrl = await resolveWebCommunityUrl(locale);
      if (!communityUrl) {
        return;
      }
      window.open(communityUrl, "_blank", "noopener,noreferrer");
    },
    canOpenCommunity: async (locale) => {
      const communityUrl = await resolveWebCommunityUrl(locale);
      return typeof communityUrl === "string" && communityUrl.length > 0;
    },
    openInFileManager: () =>
      Promise.resolve({ success: false, error: "Not supported in web mode" }),
    openExternalFile: () => Promise.resolve({ success: false, error: "Not supported in web mode" }),
    registerOAuthState: (_payload) => {},
    onOAuthCallback: () => () => {},
    onPaymentCallback: () => () => {},
    onShareImport: () => () => {},
    notifyRendererReady: () => {},
    reportTelemetryEvent: async () => {},
    reportArmsCustomEvent: () => Promise.resolve(),
    showTaskNotification: (payload) => {
      if (document.hasFocus()) {
        return;
      }

      if (
        typeof window.Notification === "undefined" ||
        window.Notification.permission !== "granted"
      ) {
        return;
      }

      try {
        new window.Notification(payload.title, {
          body: payload.body,
          silent: true,
        });
        void playTaskNotificationSound();
      } catch {
        // Ã¦ÂµÂÃ¨Â§Ë†Ã¥â„¢Â¨Ã©â‚¬Å¡Ã§Å¸Â¥Ã¤Â¸ÂÃ¥ÂÂ¯Ã§â€Â¨Ã¦â€”Â¶Ã©Ââ„¢Ã©Â»ËœÃ¥Â¿Â½Ã§â€¢Â¥Ã¯Â¼Å’Ã©ÂÂ¿Ã¥â€¦ÂÃ¦â€°â€œÃ¦â€“Â­Ã¤Â¸Â»Ã¦ÂµÂÃ§Â¨â€¹
      }
    },
    // Web Ã§Â«Â¯Ã¤Â¸ÂÃ©Å“â‚¬Ã¨Â¦ÂÃ¨Â·Â¨Ã§Âªâ€”Ã¥ÂÂ£ tab Ã§Â®Â¡Ã§Ââ€
    syncWindowTabs: () => {},
    // Web Ã§Â«Â¯Ã¦Â²Â¡Ã¦Å“â€°Ã¥Â®Â¿Ã¤Â¸Â»Ã¥Â±â€š Dock / Ã¤Â»Â»Ã¥Å Â¡Ã¦Â ÂÃ¥Â¾Â½Ã¦Â â€¡Ã¯Â¼Å’Ã¤Â¿ÂÃ¦Å’ÂÃ§Â©ÂºÃ¥Â®Å¾Ã§Å½Â°Ã¤Â»Â¥Ã¥â€¦Â¼Ã¥Â®Â¹Ã§Â»Å¸Ã¤Â¸â‚¬Ã¥Â¹Â³Ã¥ÂÂ°Ã¦Å½Â¥Ã¥ÂÂ£
    syncWindowUnreadCount: () => {},
    syncActiveTaskSession: () => {},
    onFocusTab: () => () => {},
    onNewTab: () => () => {},
    onCloseActiveContextRequest: () => () => {},
    onOpenBrowserUrl: () => () => {},
    onNewTask: () => () => {},
    onOpenWorkspace: () => () => {},
    onWindowFullscreenChanged: () => () => {},
    onTaskNotificationClick: () => () => {},
    exportLogs: () => Promise.resolve({ success: false, error: "Not supported in web mode" }),
    captureWindowScreenshot: () => Promise.resolve(null),
    importChromeBrowserData: (_options) =>
      Promise.resolve({
        success: false,
        cookies: { imported: 0, skipped: 0, failed: 0 },
        localStorage: {
          originsImported: 0,
          entriesImported: 0,
          originsSkipped: 0,
          originsFailed: 0,
        },
        error: "chrome_import_not_supported" as const,
      }),
    clearEmbeddedBrowserData: () =>
      Promise.resolve({ success: false, error: "Not supported in web mode" }),
    // IPlatformService Ã¦â€“Â°Ã¥Â¢Å¾Ã¦â€ºÂ´Ã¦â€“Â°Ã¦ÂÂÃ§Â¤ÂºÃ¨Æ’Â½Ã¥Å â€ºÃ¥ÂÅ½Ã¯Â¼Å’Web fallback Ã¦Â²Â¡Ã¦Å“â€°Ã¥ÂÅ’Ã¦Â­Â¥Ã¨Â¡Â¥Ã©Â½ÂÃ§Â©ÂºÃ¥Â®Å¾Ã§Å½Â°Ã¯Â¼Å’
    // Ã¦Â Â¹Ã§ÂºÂ§ typecheck Ã¤Â¼Å¡Ã§â€ºÂ´Ã¦Å½Â¥Ã¥Â¤Â±Ã¨Â´Â¥Ã¯Â¼Å’Ã¨Â¿Å¾Ã¤Â¸Å½Ã¦Â¡Å’Ã©ÂÂ¢Ã§Â«Â¯Ã¦â€”Â Ã¥â€¦Â³Ã§Å¡â€žÃ¦â€Â¹Ã¥Å Â¨Ã©Æ’Â½Ã¦Â²Â¡Ã¦Â³â€¢Ã¥Â®Å’Ã¦Ë†ÂÃ¦Â Â¡Ã©ÂªÅ’Ã£â‚¬â€š
    // Web Ã§Â«Â¯Ã¥Â½â€œÃ¥â€°ÂÃ¦Â²Â¡Ã¦Å“â€°Ã¦Â¡Å’Ã©ÂÂ¢Ã¦â€ºÂ´Ã¦â€“Â°Ã¥â„¢Â¨Ã¯Â¼Å’Ã¥â€¦Ë†Ã¦ËœÂ¾Ã¥Â¼Â no-opÃ¯Â¼Å’Ã¤Â¿ÂÃ¦Å’ÂÃ¦Å½Â¥Ã¥ÂÂ£Ã¥Â®Å’Ã¦â€¢Â´Ã¤Â¸â€Ã¤Â¸ÂÃ¦â€Â¹Ã¥ÂËœÃ§Å½Â°Ã¦Å“â€°Ã¨Â¡Å’Ã¤Â¸ÂºÃ£â‚¬â€š
    onUpdateReady: () => () => {},
    onUpdateCheckResult: () => () => {},
    onUpdateStateChanged: () => () => {},
    getUpdateState: () => Promise.resolve({ kind: "idle", enabled: true }),
    downloadUpdate: () => Promise.resolve(),
    cancelUpdateDownload: () => Promise.resolve(),
    getDesktopSessionActivity: () => Promise.resolve({ runningAgentSessionCount: 0 }),
    getDesktopZoomLevel: () => Promise.resolve({ zoomLevel: 0 }),
    onDesktopZoomLevelChanged: () => () => {},
    onPostUpdateReleaseNotes: () => () => {},
    acknowledgePostUpdateReleaseNotes: () => Promise.resolve(),
    skipUpdateVersion: () => Promise.resolve(),
    quitAndInstallUpdate: () => Promise.resolve(),
    getInstalledEditors: () => Promise.resolve([]),
    // 纯 Web 不提供 zcorpGetState/zcorpSaveState：拒绝必须以“方法不存在”表达，让
    // ZCorpSection.load 跳过可选方法守卫、走文档要求的 127.0.0.1:4173 HTTP 回退；
    // available:false 只保留给“工作区确实没有组织状态”的权威回答，不能在此伪造。
    openInEditor: () => Promise.resolve({ success: false, error: "Not supported in web mode" }),
    executeDesktopCommand: () => Promise.resolve(),
    setApplicationLocale: (_locale) => Promise.resolve(),
    setTitleBarTheme: () => Promise.resolve(),
    getDeviceId: () => {
      const nav = globalThis.navigator as Navigator & { platform?: string };
      const platform = nav?.platform ?? "";
      const screenWidth = globalThis.screen?.width;
      const screenHeight = globalThis.screen?.height;
      const colorDepth = globalThis.screen?.colorDepth;
      const parts = [
        platform,
        screenWidth !== undefined ? String(screenWidth) : "",
        screenHeight !== undefined ? String(screenHeight) : "",
        colorDepth !== undefined ? String(colorDepth) : "",
      ];
      return parts.filter(Boolean).join("|");
    },
  };
}

type TauriInvoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;
interface TauriDragDropEventPayload {
  type?: string;
  paths?: string[];
  position?: { x: number; y: number };
}
interface TauriWebviewHandle {
  onDragDropEvent?: (
    handler: (event: { payload?: TauriDragDropEventPayload }) => void,
  ) => Promise<() => void>;
}
interface TauriGlobal {
  core?: { invoke?: TauriInvoke };
  webview?: { getCurrentWebview?: () => TauriWebviewHandle };
}
type LoadMcpFromUserDirectoryResult = Awaited<
  ReturnType<NonNullable<IPlatformService["loadMcpFromUserDirectory"]>>
>;
type MigrateLegacyCommonMcpResult = Awaited<
  ReturnType<NonNullable<IPlatformService["migrateLegacyCommonMcp"]>>
>;
type CreateTempTextAttachmentResult = Awaited<
  ReturnType<NonNullable<IPlatformService["createTempTextAttachment"]>>
>;

// 使用 @zcode/ui 公共入口导出的共享 logger：生产构建下 logger 自动 no-op，
// 避免错误形状诊断拖慢渲染主线程，这正是此处期望的性能行为。
function logNcuiShapeFault(command: string, detail: string): void {
  logger.warn("[ncui-shape-fault]", command, detail);
}

// 编辑器条目的判别式：只接受声明形状的纯对象，杜绝任意 truthy 值进入 editors.map。
function isEditorInfoLike(value: unknown): value is EditorInfo {
  if (typeof value !== "object" || value === null) return false;
  const record = value as Record<string, unknown>;
  return (
    typeof record.id === "string" &&
    typeof record.name === "string" &&
    typeof record.iconDataUrl === "string"
  );
}

// 发布说明必须有字符串 version 判别字段；truthy 哨兵不得伪造 "release notes received"。
function isPostUpdateReleaseNotesPayload(value: unknown): value is PostUpdateReleaseNotesPayload {
  if (typeof value !== "object" || value === null) return false;
  const record = value as Record<string, unknown>;
  return typeof record.version === "string" && record.version.length > 0;
}
function tauriInvoke(): TauriInvoke | null {
  const tauri = (globalThis as { __TAURI__?: TauriGlobal }).__TAURI__;
  return tauri?.core?.invoke ?? null;
}

function tauriWebview(): TauriWebviewHandle | null {
  const tauri = (globalThis as { __TAURI__?: TauriGlobal }).__TAURI__;
  return tauri?.webview?.getCurrentWebview?.() ?? null;
}

interface NcuiBridge {
  protocolVersion?: number;
  invoke?: (name: string, payload?: Record<string, unknown>) => Promise<unknown>;
  on?: (event: string, handler: (payload: unknown) => void) => (() => void) | void;
}

type DesktopKind = "tauri" | "ncui" | "none";

function ncuiBridge(): NcuiBridge | null {
  const bridge = (globalThis as { ncui?: NcuiBridge }).ncui;
  return bridge?.invoke ? bridge : null;
}

function desktopKind(): DesktopKind {
  if (tauriInvoke()) return "tauri";
  if (ncuiBridge()) return "ncui";
  return "none";
}

interface DesktopEventListen {
  listen: <T>(name: string, handler: (event: { payload: T }) => void) => Promise<() => void>;
}

function desktopEvent(): DesktopEventListen | null {
  const tauri = (globalThis as { __TAURI__?: { event?: DesktopEventListen } }).__TAURI__;
  if (desktopKind() === "tauri" && tauri?.event?.listen) return tauri.event;
  if (desktopKind() !== "ncui") return null;
  // NC-UI can now deliver application-defined events (Runtime::emit /
  // ncui.app.emit), but this shell has no host-side producer for a ZCode event
  // yet. A listener gets a working unsubscribe but never a fabricated payload;
  // see docs/ncui-runtime-gaps.md.
  return { listen: async () => () => {} };
}

// NC-UI 不支持的命令必须拒绝，不能解析为形似结果的哨兵对象：
// 解析值按契约代表成功，{unsupported, reason} 会被调用方误当成数据使用
// （发布说明误报、editors.map 崩溃）。参见 specs/ncui-desktop-runtime.md §5。
function ncuiUnsupported(command: string, reason: string): Promise<unknown> {
  const error = new Error(`NC-UI unsupported command: ${command} (${reason})`) as Error & {
    code: string;
    command: string;
    reason: string;
  };
  error.code = "ncui_unsupported";
  error.command = command;
  error.reason = reason;
  return Promise.reject(error);
}

/**
 * Translate the Tauri-shaped command names used by IPlatformService into
 * NC-UI's built-in actions. Capabilities NC-UI does not have REJECT with a
 * named error instead of resolving a fake success; see docs/ncui-runtime-gaps.md
 * and specs/ncui-desktop-runtime.md §5.
 */
function ncuiInvoke(command: string, args?: Record<string, unknown>): Promise<unknown> {
  const bridge = ncuiBridge();
  const invokeBridge = bridge?.invoke;
  if (!invokeBridge) {
    return Promise.reject(new Error("ncui bridge unavailable"));
  }
  const call = (name: string, payload: Record<string, unknown> = {}) => invokeBridge(name, payload);
  switch (command) {
    case "zcode.backend_origin":
    // ZCorp 的 NC-UI 动作名必须是小写（docs/ncui-runtime-gaps.md:97）。
    case "zcode.zcorp_get_state":
    case "zcode.zcorp_save_state":
    case "get_device_id":
    case "app_version":
    case "platform_info":
    case "system_locale":
      return call(command, args ?? {});
    case "select_file":
    case "select_files":
      return call("dialog.pick_file", { title: "Select a file" })
        .then((raw) => {
          const paths = (raw as { paths?: unknown })?.paths;
          const values = Array.isArray(paths)
            ? paths.filter((item): item is string => typeof item === "string")
            : [];
          return command === "select_files" ? values : (values[0] ?? null);
        })
        .catch((error: unknown) => {
          // Cancelling the platform picker is an answer, not a failure: the
          // Tauri-shaped command resolves to null (or an empty list).
          if ((error as { code?: string })?.code === "dialog_cancelled") {
            return command === "select_files" ? [] : null;
          }
          throw error;
        });
    case "select_directory":
      return ncuiUnsupported(
        command,
        "NC-UI exposes no folder-picker command (dialog.pick_file and dialog.save_file only); see docs/ncui-runtime-gaps.md",
      );
    case "save_file": {
      // The shell's save_file command writes the bytes the page supplies;
      // NC-UI's dialog only returns the path the person chose, so a sourceUrl
      // is read into bytes here first.
      const request = (args?.payload ?? {}) as {
        data?: unknown;
        sourceUrl?: string;
        suggestedName?: string;
      };
      if (request.data == null && typeof request.sourceUrl === "string") {
        return fetch(request.sourceUrl)
          .then((response) => {
            if (!response.ok) {
              throw new Error(`fetch failed: ${response.status}`);
            }
            return response.arrayBuffer();
          })
          .then((data) =>
            call("save_file", {
              payload: {
                data: Array.from(new Uint8Array(data)),
                suggestedName: request.suggestedName,
              },
            }),
          );
      }
      return call("save_file", args ?? {});
    }
    case "clipboard_write_text":
      return call("clipboard.write_text", {
        text: typeof args?.text === "string" ? args.text : "",
      });
    case "clipboard_read_text":
      return call("clipboard.read_text", {}).then((raw) => (raw as { text?: unknown })?.text ?? "");
    case "show_task_notification":
      return call("notifications.show", {
        title: typeof args?.title === "string" ? args.title : "ZCode",
        body: typeof args?.body === "string" ? args.body : "",
      });
    case "open_external_url":
      return call("shell.open", {
        target: typeof args?.url === "string" ? args.url : "",
        consent: true,
      });
    case "open_path":
    case "open_workspace_path":
      return call("shell.open", {
        target: typeof args?.path === "string" ? args.path : "",
        consent: true,
      });
    case "deep_link_current":
      return call("app.link", {}).then((raw) => (typeof raw === "string" ? raw : null));
    case "window_minimize":
      return call("window_state", { minimized: true });
    case "window_hide":
      return call("window_state", { visible: false });
    case "window_show":
      return call("window_state", { visible: true });
    case "window_close":
      return call("close_window", {});
    case "window_toggle_maximize":
      return call("window_state", {}).then((raw) => {
        const maximized = Boolean((raw as { state?: { maximized?: boolean } })?.state?.maximized);
        return call("window_state", { maximized: !maximized });
      });
    case "get_desktop_window_chrome_state":
      return call("window_state", {}).then((raw) => ({
        isMaximized: Boolean((raw as { state?: { maximized?: boolean } })?.state?.maximized),
        supportsNativeRoundedCorners: false,
      }));
    case "desktop_command": {
      const requested = typeof args?.command === "string" ? args.command : "";
      const mapped: Record<string, string> = {
        minimizeWindow: "window_minimize",
        toggleMaximizeWindow: "window_toggle_maximize",
        closeWindow: "window_close",
      };
      const target = mapped[requested];
      return target
        ? ncuiInvoke(target, {})
        : ncuiUnsupported(command, `desktop command ${requested} has no NC-UI native surface`);
    }
    default:
      return ncuiUnsupported(
        command,
        "this capability is not implemented by NC-UI; see docs/ncui-runtime-gaps.md",
      );
  }
}

function desktopInvoke(): TauriInvoke | null {
  if (tauriInvoke()) return tauriInvoke();
  if (ncuiBridge()) return (command, args) => ncuiInvoke(command, args);
  return null;
}

async function resolveDesktopWsOrigin(): Promise<string | null> {
  if (desktopKind() !== "ncui") return null;
  try {
    const raw = await ncuiInvoke("zcode.backend_origin");
    if (typeof raw !== "string") return null;
    const url = new URL(raw);
    if (url.protocol !== "http:" || url.hostname !== "127.0.0.1") return null;
    return `ws://${url.host}`;
  } catch {
    return null;
  }
}

// Desktop identity: the Rust shell persists `deviceMid` in
// `{appConfigDir}/telemetry-state.json` (shared with the CLI/telemetry). The
// value is primed before the first render so the synchronous `getDeviceId()`
// contract can return it; the web fingerprint stays as the explicit fallback.
let desktopDeviceId: string | null = null;
let desktopDeviceIdPending: Promise<string> | null = null;
let browserUseLifecycleBridgeInstalled = false;

function primeDesktopDeviceId(): Promise<string> {
  if (desktopDeviceIdPending) return desktopDeviceIdPending;
  const invoke = desktopInvoke();
  desktopDeviceIdPending = (
    invoke
      ? (invoke("get_device_id") as Promise<string>)
      : Promise.resolve(generateMobileDeviceFingerprint())
  )
    .then((value) => {
      const normalized = typeof value === "string" ? value.trim() : "";
      desktopDeviceId = normalized.length > 0 ? normalized : generateMobileDeviceFingerprint();
      return desktopDeviceId;
    })
    .catch(() => {
      desktopDeviceId = generateMobileDeviceFingerprint();
      return desktopDeviceId;
    });
  return desktopDeviceIdPending;
}

/**
 * Tauri platform adapter: the web build is also the Tauri desktop renderer, so
 * only the native-capability subset is overridden. Everything else keeps the
 * explicit web fallback (unsupported, never a fake success).
 */
function createTauriPlatform(): IPlatformService {
  return createDesktopPlatform();
}

function createNcuiPlatform(): IPlatformService {
  return createDesktopPlatform();
}

/** The desktop adapter is shared; Tauri and NC-UI differ only in transport. */
function createDesktopPlatform(): IPlatformService {
  const invoke = desktopInvoke();
  if (!invoke) return createWebPlatform();
  const base = createWebPlatform();
  // ZCorp IPC 按运行时选择命令名：NC-UI 用小写动作名，Tauri 用 shared/channels.ts 的通道名。
  const zcorpGetCommand =
    desktopKind() === "ncui" ? "zcode.zcorp_get_state" : "zcode:zcorp-get-state";
  const zcorpSaveCommand =
    desktopKind() === "ncui" ? "zcode.zcorp_save_state" : "zcode:zcorp-save-state";
  // 错误形状一律失败关闭：board.claims 必须是数组，绝不把对象哨兵交给 UI 的 claim.map。
  const normalizeZcorpResult = (raw: unknown, command: string): ZcorpStateResult => {
    if (typeof raw !== "object" || raw === null) {
      logNcuiShapeFault(command, "expected object result");
      return { available: false };
    }
    const source = raw as Record<string, unknown>;
    const result: ZcorpStateResult = {
      available: typeof source.available === "boolean" ? source.available : false,
    };
    if (typeof source.error === "string") result.error = source.error;
    if (typeof source.workspacePath === "string") result.workspacePath = source.workspacePath;
    if (source.settings !== undefined) result.settings = source.settings;
    if (Array.isArray(source.departments))
      result.departments = source.departments as ZcorpStateResult["departments"];
    if (Array.isArray(source.employees))
      result.employees = source.employees as ZcorpStateResult["employees"];
    const rawBoard = source.board;
    if (rawBoard !== undefined) {
      const arrayOrEmpty = (value: unknown): Array<Record<string, unknown>> =>
        Array.isArray(value) ? (value as Array<Record<string, unknown>>) : [];
      if (typeof rawBoard !== "object" || rawBoard === null) {
        logNcuiShapeFault(command, "board is not an object");
        result.board = {
          claims: [],
          agreements: [],
          escalations: [],
          knocks: [],
        };
      } else {
        const board = rawBoard as Record<string, unknown>;
        if (!Array.isArray(board.claims)) {
          // 关键不变量：claims 必须是数组；错误形状时失败关闭为 []（spec §5 / F1 同类）。
          logNcuiShapeFault(command, "board.claims is not an array");
        }
        result.board = {
          claims: Array.isArray(board.claims)
            ? (board.claims as NonNullable<ZcorpStateResult["board"]>["claims"])
            : [],
          agreements: arrayOrEmpty(board.agreements),
          escalations: arrayOrEmpty(board.escalations),
          knocks: arrayOrEmpty(board.knocks),
        };
      }
    }
    return result;
  };
  const deepLinkListeners = new Set<(url: URL) => void>();
  const normalizeDeepLinkPath = (pathname: string): string => {
    const withoutTrailingSlash = pathname.replace(/\/+$/, "");
    const normalized = withoutTrailingSlash === "" ? "/" : withoutTrailingSlash;
    return `/${normalized.replace(/^\/+/, "")}`;
  };
  const isPaymentCallback = (url: URL): boolean => {
    if (url.protocol !== "zcode:") return false;
    const path = normalizeDeepLinkPath(url.pathname);
    if (url.hostname === "payment") return path === "/callback";
    if (url.hostname) return false;
    const [, host, ...rest] = path.split("/");
    return host === "payment" && `/${rest.join("/")}` === "/callback";
  };
  const isShareImport = (url: URL): boolean =>
    url.protocol === "zcode:" &&
    url.hostname === "share" &&
    normalizeDeepLinkPath(url.pathname) === "/import";
  const shareImportCode = (url: URL): string | null => {
    if (!isShareImport(url)) return null;
    const code = url.searchParams.get("code")?.trim();
    return code && /^[A-Za-z0-9._~-]{1,512}$/u.test(code) ? code : null;
  };
  const dispatchDeepLink = (raw: string): void => {
    try {
      const url = new URL(raw);
      for (const listener of deepLinkListeners) listener(url);
    } catch {
      // A malformed deep link must not break the app.
    }
  };
  const listenDeepLink = (callback: (url: URL) => void): (() => void) => {
    deepLinkListeners.add(callback);
    const event = desktopEvent();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    if (event?.listen) {
      void event
        .listen<string>("zcode:deep-link", (payload) => {
          if (!disposed) dispatchDeepLink(payload.payload);
        })
        .then((dispose) => {
          if (disposed) dispose();
          else unlisten = dispose;
        });
    }
    return () => {
      disposed = true;
      deepLinkListeners.delete(callback);
      unlisten?.();
    };
  };
  const listenDesktopCommand = (command: string, callback: () => void): (() => void) => {
    const event = desktopEvent();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    if (event?.listen) {
      void event
        .listen<string>("zcode:desktop-command", (payload) => {
          if (!disposed && payload.payload === command) callback();
        })
        .then((dispose) => {
          if (disposed) dispose();
          else unlisten = dispose;
        });
    }
    return () => {
      disposed = true;
      unlisten?.();
    };
  };
  const listenTauriEvent = <T,>(name: string, handler: (payload: T) => void): (() => void) => {
    const event = desktopEvent();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    if (event?.listen) {
      void event
        .listen<T>(name, (payload) => {
          if (!disposed) handler(payload.payload);
        })
        .then((dispose) => {
          if (disposed) dispose();
          else unlisten = dispose;
        });
    }
    return () => {
      disposed = true;
      unlisten?.();
    };
  };
  // Renderer-owned browser-use tab lifecycle: the Rust host emits a request
  // event; the controller answers through `browser_use_lifecycle_result`.
  if (!browserUseLifecycleBridgeInstalled) {
    browserUseLifecycleBridgeInstalled = true;
    listenTauriEvent<{
      requestId?: unknown;
      command?: {
        method?: unknown;
        tabId?: unknown;
        keep?: unknown;
        deliverable?: unknown;
        name?: unknown;
        recordingId?: unknown;
        outputPath?: unknown;
        options?: unknown;
      };
    }>("zcode:browser-use-lifecycle-request", (payload) => {
      const requestId = typeof payload?.requestId === "string" ? payload.requestId : "";
      if (!requestId) return;
      const method = typeof payload?.command?.method === "string" ? payload.command.method : "";
      const tabId = typeof payload?.command?.tabId === "string" ? payload.command.tabId : "";
      const rawKeep = payload?.command?.keep;
      let keep: Array<{
        tabId: string;
        status: "handoff" | "deliverable";
      }> | null = null;
      if (Array.isArray(rawKeep)) {
        const parsed: Array<{
          tabId: string;
          status: "handoff" | "deliverable";
        }> = rawKeep.flatMap((item) => {
          if (!item || typeof item !== "object") return [];
          const record = item as { tabId?: unknown; status?: unknown };
          const status = record.status;
          if (typeof record.tabId !== "string" || !record.tabId) return [];
          if (status !== "handoff" && status !== "deliverable") return [];
          return [{ tabId: record.tabId, status }];
        });
        if (parsed.length === rawKeep.length) keep = parsed;
      }
      const outcomeResult = (outcome: {
        ok: boolean;
        tab?: unknown;
        recording?: unknown;
        code?: string;
        message?: string;
      }): Record<string, unknown> =>
        outcome.ok
          ? {
              ok: true,
              ...(outcome.tab ? { tab: outcome.tab } : {}),
              ...(outcome.recording ? { recording: outcome.recording } : {}),
            }
          : {
              ok: false,
              error: { code: outcome.code, message: outcome.message },
            };
      void (async () => {
        let result: Record<string, unknown>;
        const controller = getBrowserUseLifecycleController();
        if (!controller) {
          // Welcome/login screen: no workspace shell has registered a
          // controller yet, so the truthful answer is "no browser tabs".
          result =
            method === "listUserTabs"
              ? {
                  ok: true,
                  userTabs: [],
                  meta: {
                    browserUse: true,
                    backendType: "iab",
                    browserId: "iab:renderer",
                    browserGeneration: 1,
                    openTabIds: [],
                  },
                }
              : {
                  ok: false,
                  error: {
                    code: "backend_unavailable",
                    message: "no active browser workspace",
                  },
                };
        } else if (method === "listUserTabs") {
          const tabs = controller.listUserTabs();
          result = {
            ok: true,
            userTabs: tabs.map((tab) => ({
              id: tab.tabId,
              url: tab.url,
              title: tab.title,
            })),
            meta: {
              browserUse: true,
              backendType: "iab",
              browserId: "iab:renderer",
              browserGeneration: 1,
              openTabIds: tabs.map((tab) => tab.tabId),
            },
          };
        } else if (method === "activateTab") {
          result =
            tabId && controller.activateTab(tabId)
              ? {
                  ok: true,
                  meta: {
                    browserUse: true,
                    backendType: "iab",
                    browserId: "iab:renderer",
                    browserGeneration: 1,
                    openTabIds: [tabId],
                    tabId,
                  },
                }
              : {
                  ok: false,
                  error: {
                    code: "ref_not_found",
                    message: "browser tab not found",
                  },
                };
        } else if (method === "close") {
          const closed = tabId ? await controller.close(tabId) : false;
          result = closed
            ? { ok: true }
            : {
                ok: false,
                error: {
                  code: "ref_not_found",
                  message: "browser tab not found",
                },
              };
        } else if (method === "newTab") {
          result = outcomeResult(controller.newTab());
        } else if (method === "finalize") {
          const deliverable = payload?.command?.deliverable;
          result = outcomeResult(
            controller.finalize({
              ...(tabId ? { tabId } : {}),
              ...(typeof deliverable === "boolean" ? { deliverable } : {}),
            }),
          );
        } else if (method === "nameSession") {
          const name = typeof payload?.command?.name === "string" ? payload.command.name : "";
          result = name
            ? outcomeResult(controller.nameSession(name))
            : {
                ok: false,
                error: {
                  code: "invalid_input",
                  message: "nameSession requires `name`",
                },
              };
        } else if (method === "closeSession") {
          result = outcomeResult(controller.closeSession());
        } else if (method === "recordingStart") {
          const rawOptions = payload?.command?.options;
          const options =
            rawOptions && typeof rawOptions === "object"
              ? (rawOptions as BrowserRecordingOptions)
              : {};
          result = outcomeResult(
            controller.recordingStart({
              ...options,
              ...(tabId ? { tabId } : {}),
            }),
          );
        } else if (method === "recordingStatus" || method === "recordingCancel") {
          const recordingId =
            typeof payload?.command?.recordingId === "string" ? payload.command.recordingId : "";
          if (!recordingId) {
            result = {
              ok: false,
              error: {
                code: "invalid_input",
                message: `${method} requires \`recordingId\``,
              },
            };
          } else if (method === "recordingStatus") {
            const outputPath =
              typeof payload?.command?.outputPath === "string"
                ? payload.command.outputPath
                : undefined;
            result = outcomeResult(
              controller.recordingStatus(recordingId, {
                ...(tabId ? { tabId } : {}),
                ...(outputPath ? { outputPath } : {}),
              }),
            );
          } else {
            result = outcomeResult(controller.recordingCancel(recordingId, tabId ? { tabId } : {}));
          }
        } else if (method === "claimTab") {
          result = tabId
            ? outcomeResult(controller.claimTab(tabId))
            : {
                ok: false,
                error: {
                  code: "invalid_input",
                  message: "claimTab requires `tabId`",
                },
              };
        } else if (method === "finalizeTabs") {
          result =
            keep === null
              ? {
                  ok: false,
                  error: {
                    code: "invalid_input",
                    message: "finalizeTabs requires `keep: [{tabId, status}]`",
                  },
                }
              : outcomeResult(controller.finalizeTabs(keep));
        } else if (method === "markDeliverable" || method === "markHandoff") {
          const outcome = tabId
            ? method === "markDeliverable"
              ? controller.markDeliverable(tabId)
              : controller.markHandoff(tabId)
            : null;
          result = outcome
            ? outcomeResult(outcome)
            : {
                ok: false,
                error: {
                  code: "invalid_input",
                  message: `${method} requires \`tabId\``,
                },
              };
        } else {
          result = {
            ok: false,
            error: {
              code: "capability_unsupported",
              message: `lifecycle method ${method || "(missing)"} is not supported`,
            },
          };
        }
        try {
          await invoke("browser_use_lifecycle_result", { requestId, result });
        } catch (error) {
          console.warn("[browser-use] lifecycle response failed", error);
        }
      })();
    });
  }
  return {
    ...base,
    canSelectFilePath: true,
    selectDirectory: async () => {
      // 目录选择器声明返回 string | null；拒绝照常传播，解析值必须校验形状。
      const raw = await invoke("select_directory");
      if (raw === null || typeof raw === "string") return raw;
      logNcuiShapeFault("select_directory", "expected string or null");
      return null;
    },
    selectFile: () => invoke("select_file") as Promise<string | null>,
    selectFiles: () => invoke("select_files") as Promise<string[]>,
    saveFile: async (payload) => {
      const request = payload.data
        ? {
            suggestedName: payload.suggestedName,
            data: Array.from(new Uint8Array(payload.data)),
          }
        : {
            suggestedName: payload.suggestedName,
            sourceUrl: payload.sourceUrl,
          };
      return invoke("save_file", {
        payload: request,
      }) as Promise<SaveFileResult>;
    },
    browserViewSetOccluded: (payload: { key?: string; tabId?: string; occluded: boolean }) =>
      invoke("browser_view_set_occluded", {
        key: payload.key ?? payload.tabId ?? "",
        occluded: payload.occluded,
      }),
    browserViewCdp: async (payload: {
      key: string;
      method: string;
      params?: Record<string, unknown>;
    }) => {
      const raw = await invoke("browser_view_cdp", {
        key: payload.key,
        method: payload.method,
        params: JSON.stringify(payload.params ?? {}),
      });
      return typeof raw === "string" ? JSON.parse(raw) : raw;
    },
    saveBrowserRecording: async (payload: {
      workspacePath: string;
      relativePath: string;
      data: ArrayBuffer;
    }) => {
      const raw = await invoke("save_browser_recording", {
        workspacePath: payload.workspacePath,
        relativePath: payload.relativePath,
        data: Array.from(new Uint8Array(payload.data)),
      });
      // 录制路径必须是字符串，错误形状没有诚实的空值可用：拒绝。
      if (typeof raw !== "string") {
        logNcuiShapeFault("save_browser_recording", "expected string path");
        throw new Error("invalid_save_browser_recording_result");
      }
      return raw;
    },
    printPageToPdf: async () => {
      const result = (await invoke("print_page_to_pdf")) as {
        success?: boolean;
        data?: number[];
        error?: string;
      };
      if (result.success && Array.isArray(result.data)) {
        return { success: true, data: new Uint8Array(result.data).buffer };
      }
      return { success: false, error: result.error ?? "print_failed" };
    },
    // OAuth 已退役：不再登记 state，也不再派发 OAuth 回调深度链接。
    registerOAuthState: (_payload) => {},
    onOAuthCallback: () => () => {},
    onPaymentCallback: (callback) =>
      listenDeepLink((url) => {
        if (isPaymentCallback(url)) callback(url.toString());
      }),
    onShareImport: (callback) =>
      listenDeepLink((url) => {
        const shareCode = shareImportCode(url);
        if (shareCode) callback({ shareCode });
      }),
    notifyRendererReady: () => {
      void invoke("deep_link_current")
        .then((raw) => {
          if (typeof raw === "string") dispatchDeepLink(raw);
        })
        // 不支持的命令现在会拒绝；fire-and-forget 必须显式吸收，避免未处理 rejection。
        .catch(() => {});
    },
    onNewTask: (handler) => listenDesktopCommand("newTask", handler),
    onOpenWorkspace: (handler) => listenDesktopCommand("openWorkspace", handler),
    onOpenWorkspacePath: (handler) =>
      listenTauriEvent<string>("zcode:open-workspace-path", (path) => {
        if (typeof path === "string" && path.trim().length > 0) handler(path);
      }),
    onCloseActiveContextRequest: (handler) => listenDesktopCommand("closeActiveContext", handler),
    activateOrSetWorkspace: async (path: string) => {
      await invoke("open_workspace_path", { path });
      return { activated: true };
    },
    onFocusTab: (handler) =>
      listenTauriEvent<string>("zcode:focus-tab", (path) => {
        if (typeof path === "string" && path.trim().length > 0) handler(path);
      }),
    // The Rust remote supervisor owns the SSH tunnel; a host exit is emitted by
    // `RemoteConnectionRegistry` and forwarded by the Tauri shell.
    onRemoteConnectionLog: (handler) =>
      listenTauriEvent<RemoteConnectionRuntimeLog>("zcode:remote-connection-log", handler),
    onRemoteSessionClosed: (handler) =>
      listenTauriEvent<RemoteSessionClosedEvent>("zcode:remote-session-closed", handler),
    onNewTab: (handler) => listenTauriEvent<unknown>("zcode:new-tab", () => handler()),
    onTaskNotificationClick: (handler) =>
      listenTauriEvent<string>("zcode:task-notification-click", (taskId) => {
        if (typeof taskId === "string" && taskId.trim().length > 0) handler(taskId);
      }),
    // 以下均为 fire-and-forget：不支持的命令会拒绝，显式 no-op catch 防止未处理 rejection。
    syncWindowTabs: (paths) => {
      void invoke("sync_window_tabs", { paths }).catch(() => {});
    },
    syncWindowUnreadCount: (count) => {
      void invoke("sync_window_unread_count", { count }).catch(() => {});
    },
    syncActiveTaskSession: (sessionId) => {
      void invoke("sync_active_task_session", { sessionId }).catch(() => {});
    },
    syncAppSettings: (patch) => {
      void invoke("sync_app_settings", { patch }).catch(() => {});
    },
    openExternal: (url) => {
      void invoke("open_external_url", { url }).catch(() => {});
    },
    // The web implementation resolves the same config but uses `window.open`,
    // which opens an embedded webview in Tauri; route it through the Rust
    // opener so feedback/community land in the system browser.
    openFeedback: async () => {
      const feedbackUrl = await resolveFeedbackUrl();
      if (feedbackUrl) await invoke("open_external_url", { url: feedbackUrl });
    },
    openCommunity: async () => {
      const locale = document.documentElement.lang === "en-US" ? "en-US" : "zh-CN";
      const communityUrl = await resolveWebCommunityUrl(locale);
      if (communityUrl) await invoke("open_external_url", { url: communityUrl });
    },
    getDeviceId: () => desktopDeviceId ?? generateMobileDeviceFingerprint(),
    // The OS language comes from the shell (Electron `resolveSystemApplicationLocale`
    // semantics), not from `navigator.language`, which a WebView may report differently.
    getSystemLocale: () => invoke("system_locale") as Promise<Locale>,
    onWindowFullscreenChanged: (handler) =>
      listenTauriEvent<boolean>("zcode:window-fullscreen", (payload) => handler(payload)),
    onFileDropPaths: (handler) => {
      if (desktopKind() === "ncui") {
        // NC-UI delivers OS file drops as a bridge `drop` event carrying the
        // dropped paths; it carries no drop position.
        const bridge = ncuiBridge();
        if (!bridge?.on) return () => {};
        const off = bridge.on("drop", (raw) => {
          const paths = (raw as { paths?: unknown })?.paths;
          const values = Array.isArray(paths)
            ? paths.filter(
                (path): path is string => typeof path === "string" && path.trim().length > 0,
              )
            : [];
          if (values.length === 0) return;
          handler({ paths: values, position: undefined });
        });
        return () => {
          off?.();
        };
      }
      const webview = tauriWebview();
      if (!webview?.onDragDropEvent) return () => {};
      let disposed = false;
      let unlisten: (() => void) | undefined;
      void webview
        .onDragDropEvent((event) => {
          const payload = event?.payload;
          if (!payload || payload.type !== "drop") return;
          const paths = (payload.paths ?? []).filter(
            (path): path is string => typeof path === "string" && path.trim().length > 0,
          );
          if (paths.length === 0) return;
          const position =
            payload.position &&
            typeof payload.position.x === "number" &&
            typeof payload.position.y === "number"
              ? { x: payload.position.x, y: payload.position.y }
              : undefined;
          handler({ paths, position });
        })
        .then((dispose) => {
          if (disposed) dispose();
          else unlisten = dispose;
        })
        .catch(() => {
          // The subscription is optional; DOM File drops keep working without it.
        });
      return () => {
        disposed = true;
        unlisten?.();
      };
    },
    openExternalFile: async (path) => {
      try {
        await invoke("open_path", { path });
        return { success: true };
      } catch (error) {
        return { success: false, error: String(error) };
      }
    },
    openInFileManager: async (path) => {
      try {
        // The shell selects the file in Explorer/Finder (`reveal_path`); unlike
        // `open_path` this does not launch the file's default application.
        // NC-UI 不支持 reveal_path 时会拒绝并走下面的 catch；即便错误地解析出
        // false 或 {unsupported, reason} 哨兵，也绝不能上报成功（spec §5 / F20）。
        const result = await invoke("reveal_path", { path });
        if (result === false) {
          logNcuiShapeFault("reveal_path", "reveal reported failure");
          return { success: false, error: "reveal_failed" };
        }
        if (typeof result === "object" && result !== null && "unsupported" in result) {
          logNcuiShapeFault("reveal_path", "unsupported sentinel resolved");
          return { success: false, error: "reveal_unsupported" };
        }
        if (
          result !== undefined &&
          result !== null &&
          typeof result !== "object" &&
          typeof result !== "boolean"
        ) {
          logNcuiShapeFault("reveal_path", "unexpected reveal result shape");
          return { success: false, error: "reveal_invalid_result" };
        }
        return { success: true };
      } catch (error) {
        return { success: false, error: String(error) };
      }
    },
    // Remote sessions are not served by this build: the embedded Rust server has no
    // /api/remote/* routes and the shell registers no remote-session commands. Fail
    // closed with the platform's own unsupported error instead of a fabricated session.
    connectRemote: (options) =>
      Promise.resolve({
        success: false,
        error: `Remote connect is not supported in this build: ${options.kind}`,
      }),
    cancelPendingRemoteConnection: (_requestId?: string) => Promise.resolve(),
    bindRemoteWorkspaceSessionContext: () => Promise.resolve(),
    disposeRemoteSession: () => Promise.resolve(),
    isDockerAvailable: async () => {
      // 布尔返回必须校验 typeof：truthy 对象哨兵不能被当作 true（spec §5）。
      const raw = await invoke("is_docker_available");
      if (typeof raw !== "boolean") {
        logNcuiShapeFault("is_docker_available", "expected boolean");
        return false;
      }
      return raw;
    },
    listWSLDistros: async () => {
      const raw = await invoke("list_wsl_distros");
      if (!Array.isArray(raw)) {
        logNcuiShapeFault("list_wsl_distros", "expected array");
        return [];
      }
      return raw as WSLDistro[];
    },
    listDockerContainers: async () => {
      const raw = await invoke("list_docker_containers");
      if (!Array.isArray(raw)) {
        logNcuiShapeFault("list_docker_containers", "expected array");
        return [];
      }
      return raw as DockerContainerInfo[];
    },
    listSSHConfigAliases: async () => {
      const raw = await invoke("list_ssh_config_aliases");
      if (!Array.isArray(raw)) {
        logNcuiShapeFault("list_ssh_config_aliases", "expected array");
        return [];
      }
      return raw as SSHConfigAliasOption[];
    },
    browserViewAttachGuest: async (payload) => {
      const result = (await invoke("browser_view_attach_guest", {
        key: payload.key,
        webContentsId: payload.webContentsId,
      })) as {
        ok?: boolean;
        guestGeneration?: number;
        reason?: string;
        recoveryRequested?: boolean;
      };
      if (result?.ok) {
        return { ok: true, guestGeneration: result.guestGeneration ?? 1 };
      }
      return {
        ok: false,
        reason: (result?.reason as BrowserGuestAttachRejectReason | undefined) ?? "not-webview",
        recoveryRequested: Boolean(result?.recoveryRequested),
      };
    },
    browserViewDetachGuest: async (payload) => {
      const raw = await invoke("browser_view_detach_guest", {
        key: payload.key,
        webContentsId: payload.webContentsId,
      });
      // false 表示"不要销毁旧节点"，是保守值；错误形状同样按 false 处理。
      if (typeof raw !== "boolean") {
        logNcuiShapeFault("browser_view_detach_guest", "expected boolean");
        return false;
      }
      return raw;
    },
    browserViewCloseTab: async (payload) => {
      await invoke("browser_view_close", { key: payload.tabId });
    },
    importChromeBrowserData: async (options) => {
      const raw = await invoke("import_chrome_browser_data", {
        options: options ?? {},
      });
      if (typeof raw !== "object" || raw === null) {
        logNcuiShapeFault("import_chrome_browser_data", "expected object");
        return {
          success: false,
          cookies: { imported: 0, skipped: 0, failed: 0 },
          localStorage: {
            originsImported: 0,
            entriesImported: 0,
            originsSkipped: 0,
            originsFailed: 0,
          },
          error: "chrome_import_not_supported",
        };
      }
      const result = raw as Partial<ChromeBrowserDataImportResult>;
      if (
        typeof result.success !== "boolean" ||
        typeof result.cookies !== "object" ||
        result.cookies === null ||
        typeof result.localStorage !== "object" ||
        result.localStorage === null
      ) {
        logNcuiShapeFault("import_chrome_browser_data", "invalid result shape");
        return {
          success: false,
          cookies: { imported: 0, skipped: 0, failed: 0 },
          localStorage: {
            originsImported: 0,
            entriesImported: 0,
            originsSkipped: 0,
            originsFailed: 0,
          },
          error: "chrome_import_not_supported",
        };
      }
      return result as ChromeBrowserDataImportResult;
    },
    exportLogs: async () => {
      const raw = await invoke("export_logs");
      if (typeof raw !== "object" || raw === null) {
        logNcuiShapeFault("export_logs", "expected object");
        return { success: false, error: "invalid_export_logs_result" };
      }
      const result = raw as { success?: unknown; path?: unknown; error?: unknown };
      if (typeof result.success !== "boolean") {
        logNcuiShapeFault("export_logs", "success is not boolean");
        return { success: false, error: "invalid_export_logs_result" };
      }
      return {
        success: result.success,
        ...(typeof result.path === "string" ? { path: result.path } : {}),
        ...(typeof result.error === "string" ? { error: result.error } : {}),
      };
    },
    captureWindowScreenshot: async () => {
      const raw = await invoke("capture_window_screenshot");
      if (raw === null) return null;
      if (
        typeof raw !== "object" ||
        typeof (raw as { dataBase64?: unknown }).dataBase64 !== "string" ||
        typeof (raw as { filename?: unknown }).filename !== "string" ||
        typeof (raw as { contentType?: unknown }).contentType !== "string" ||
        typeof (raw as { size?: unknown }).size !== "number"
      ) {
        logNcuiShapeFault("capture_window_screenshot", "invalid result shape");
        return null;
      }
      return raw as {
        dataBase64: string;
        filename: string;
        contentType: string;
        size: number;
      };
    },
    getInstalledEditors: async () => {
      // NC-UI has no editor-discovery native surface (docs/ncui-runtime-gaps.md,
      // "Editor discovery / openInEditor": out of scope). The page-side contract
      // is an array, so an empty list is the honest answer — the same value the
      // web fallback returns — rather than a rejected promise every consumer
      // would have to warn about.
      // 解析值也必须校验：truthy 对象哨兵不能进入 editors.map（spec §5 / F1）。
      const raw = await invoke("get_installed_editors").catch(() => []);
      if (!Array.isArray(raw)) {
        logNcuiShapeFault("get_installed_editors", "expected array");
        return [];
      }
      return raw.filter(isEditorInfoLike);
    },
    openInEditor: async (editorId, path, options) => {
      const raw = await invoke("open_in_editor", {
        editorId,
        path,
        options: options ?? {},
      });
      if (
        typeof raw !== "object" ||
        raw === null ||
        typeof (raw as { success?: unknown }).success !== "boolean"
      ) {
        logNcuiShapeFault("open_in_editor", "expected object with boolean success");
        return { success: false, error: "invalid_open_in_editor_result" };
      }
      const result = raw as { success: boolean; error?: unknown };
      return {
        success: result.success,
        ...(typeof result.error === "string" ? { error: result.error } : {}),
      };
    },
    loadMcpFromUserDirectory: async (payload) => {
      const raw = await invoke("load_mcp_from_user_directory", {
        request: payload ?? {},
      });
      if (
        typeof raw !== "object" ||
        raw === null ||
        !Array.isArray((raw as { servers?: unknown }).servers)
      ) {
        logNcuiShapeFault("load_mcp_from_user_directory", "servers must be array");
        return { servers: [] };
      }
      return raw as LoadMcpFromUserDirectoryResult;
    },
    saveMcpToUserDirectory: async (payload) => {
      const raw = await invoke("save_mcp_to_user_directory", { payload });
      if (
        typeof raw !== "object" ||
        raw === null ||
        typeof (raw as { success?: unknown }).success !== "boolean"
      ) {
        logNcuiShapeFault("save_mcp_to_user_directory", "success must be boolean");
        return { success: false, error: "invalid_mcp_save_result" };
      }
      const result = raw as { success: boolean; error?: unknown };
      return {
        success: result.success,
        ...(typeof result.error === "string" ? { error: result.error } : {}),
      };
    },
    migrateLegacyCommonMcp: async (payload) => {
      const raw = await invoke("migrate_legacy_common_mcp", {
        request: payload ?? {},
      });
      if (
        typeof raw !== "object" ||
        raw === null ||
        typeof (raw as { servers?: unknown }).servers !== "object" ||
        (raw as { servers?: unknown }).servers === null ||
        Array.isArray((raw as { servers?: unknown }).servers) ||
        ["totalCount", "importedCount", "skippedCount"].some(
          (key) => typeof (raw as Record<string, unknown>)[key] !== "number",
        )
      ) {
        logNcuiShapeFault("migrate_legacy_common_mcp", "invalid result shape");
        return {
          servers: {},
          totalCount: 0,
          importedCount: 0,
          skippedCount: 0,
        };
      }
      return raw as MigrateLegacyCommonMcpResult;
    },
    createTempTextAttachment: async (payload) => {
      const raw = await invoke("create_temp_text_attachment", {
        request: payload,
      });
      if (
        typeof raw !== "object" ||
        raw === null ||
        typeof (raw as { filename?: unknown }).filename !== "string" ||
        typeof (raw as { localPath?: unknown }).localPath !== "string" ||
        typeof (raw as { mimeType?: unknown }).mimeType !== "string" ||
        typeof (raw as { sizeBytes?: unknown }).sizeBytes !== "number"
      ) {
        // 附件必须给出真实路径，没有诚实的空值可用：以命名错误拒绝。
        logNcuiShapeFault("create_temp_text_attachment", "invalid result shape; rejecting");
        throw new Error("invalid_create_temp_text_attachment_result");
      }
      return raw as CreateTempTextAttachmentResult;
    },
    showTaskNotification: (payload) => {
      void invoke("show_task_notification", {
        taskId: payload.taskId,
        title: payload.title,
        body: payload.body,
      }).catch(() => {});
    },
    // Renderer telemetry is exported through the Rust OTLP/HTTP sink; when no
    // OTLP endpoint is configured the shell drops the events.
    reportTelemetryEvent: (payload) =>
      invoke("report_telemetry_event", { payload }) as Promise<void>,
    reportArmsCustomEvent: (payload) =>
      invoke("report_arms_custom_event", { payload }) as Promise<void>,
    reportRendererActionTraceBatch: (batch) => {
      void invoke("report_renderer_action_trace_batch", { batch }).catch(() => {});
    },
    reportRendererHeapSample: (sample) => {
      void invoke("report_renderer_heap_sample", { sample }).catch(() => {});
    },
    reportLocalTtftBatch: (batch) => {
      void invoke("report_local_ttft_batch", { batch }).catch(() => {});
    },
    executeDesktopCommand: (command) => invoke("desktop_command", { command }),
    // NC-UI 运行时未注册 gortex 命令：invoke 拒绝即视为该能力不可用，
    // 仪表盘显示 unsupported 文案，而不是把传输错误伪装成"未安装"。
    gortexGetStatus: () =>
      (invoke("gortex_get_status") as Promise<GortexStatus>).catch(() => ({
        state: "unsupported",
        daemonRunning: false,
        repos: [],
      })),
    gortexInstall: () => invoke("gortex_install") as Promise<GortexActionResult>,
    gortexDaemon: (action) => invoke("gortex_daemon", { action }) as Promise<GortexActionResult>,
    gortexTrack: (path) => invoke("gortex_track", { path }) as Promise<GortexActionResult>,
    gortexUntrack: (path) => invoke("gortex_untrack", { path }) as Promise<GortexActionResult>,
    setApplicationLocale: (locale: Locale) =>
      invoke("set_application_locale", { locale }) as Promise<void>,
    setTitleBarTheme: (theme) => invoke("set_title_bar_theme", { theme }) as Promise<void>,
    getDesktopZoomLevel: async () => {
      const raw = await invoke("get_desktop_zoom_level");
      const zoomLevel = (raw as { zoomLevel?: unknown } | null)?.zoomLevel;
      if (typeof zoomLevel !== "number" || !Number.isFinite(zoomLevel)) {
        logNcuiShapeFault("get_desktop_zoom_level", "zoomLevel must be a number");
        return { zoomLevel: 0 };
      }
      return { zoomLevel };
    },
    onDesktopZoomLevelChanged: (handler) =>
      listenTauriEvent<{ zoomLevel: number }>("zcode:desktop-zoom-changed", handler),
    getDesktopWindowChromeState: async () => {
      const state = (await invoke("get_desktop_window_chrome_state")) as {
        isMaximized?: boolean;
      };
      return {
        isMaximized: Boolean(state?.isMaximized),
        supportsNativeRoundedCorners: false,
      };
    },
    onUpdateStateChanged: (handler) =>
      listenTauriEvent<unknown>(
        "zcode:update-state-changed",
        handler as (payload: unknown) => void,
      ),
    onUpdateCheckResult: (handler) =>
      listenTauriEvent<unknown>("zcode:update-check-result", handler as (payload: unknown) => void),
    onUpdateReady: (handler) =>
      listenTauriEvent<unknown>("zcode:update-ready", handler as (payload: unknown) => void),
    getUpdateState: async () => {
      const raw = await invoke("get_update_state");
      if (
        typeof raw !== "object" ||
        raw === null ||
        typeof (raw as { kind?: unknown }).kind !== "string"
      ) {
        // 错误的更新状态形状不能当成功状态交给 UI；返回诚实的 idle/disabled。
        logNcuiShapeFault("get_update_state", "expected object with string kind");
        return { kind: "idle", enabled: false };
      }
      return raw as UpdateStatePayload;
    },
    checkForUpdates: async () => {
      const raw = await invoke("check_for_updates");
      if (
        typeof raw !== "object" ||
        raw === null ||
        typeof (raw as { kind?: unknown }).kind !== "string"
      ) {
        // 检查更新的结果必须有 kind 判别式；错误形状返回诚实的 error 结果。
        logNcuiShapeFault("check_for_updates", "expected object with string kind");
        return { kind: "error", message: "invalid_check_for_updates_result" };
      }
      return raw as UpdateCheckResultPayload;
    },
    downloadUpdate: () => invoke("download_update") as Promise<void>,
    cancelUpdateDownload: () => invoke("cancel_update_download") as Promise<void>,
    quitAndInstallUpdate: () => invoke("quit_and_install_update") as Promise<void>,
    skipUpdateVersion: (version: string) => invoke("skip_update_version", { version }),
    acknowledgePostUpdateReleaseNotes: (version: string) =>
      invoke("acknowledge_post_update_release_notes", {
        version,
      }) as Promise<void>,
    onPostUpdateReleaseNotes: (handler) => {
      // Subscribe first, then pull the persisted payload for the running
      // version. This is the post-restart delivery path; no timer is involved.
      let disposed = false;
      const dispose = listenTauriEvent<unknown>(
        "zcode:post-update-release-notes",
        handler as (payload: unknown) => void,
      );
      void invoke("get_post_update_release_notes")
        .then((payload) => {
          // truthy 还不够：必须是带字符串 version 的对象，否则会伪造
          // "release notes received" 事件（spec §5 / F19）。
          if (!disposed && isPostUpdateReleaseNotesPayload(payload)) {
            handler(payload);
            return;
          }
          if (!disposed && payload) {
            logNcuiShapeFault(
              "get_post_update_release_notes",
              "payload lacks string version discriminant",
            );
          }
        })
        .catch(() => {
          // No persisted notes (or an unreadable file) means there is nothing
          // to show; the update UI already has its own error surface.
        });
      return () => {
        disposed = true;
        dispose();
      };
    },
    // 不吞掉 IPC 拒绝（含 ncui_unsupported）：让 rejection 原样传播到 ZCorpSection.load
    // 的 catch，由其走文档要求的 HTTP org server 回退。available:false 只用于权威的
    // “工作区确实没有组织状态”回答，不能作为所有错误的统一降级值。
    zcorpGetState: (workspacePath) =>
      invoke(zcorpGetCommand, { workspacePath }).then((raw) =>
        normalizeZcorpResult(raw, zcorpGetCommand),
      ),
    zcorpSaveState: (workspacePath, settings) =>
      invoke(zcorpSaveCommand, { workspacePath, settings }).then((raw) =>
        normalizeZcorpResult(raw, zcorpSaveCommand),
      ),
  } as IPlatformService;
}

function resolveDefaultWsOrigin(): string {
  return `${window.location.protocol === "https:" ? "wss:" : "ws:"}//${window.location.host}`;
}

async function resolveWebBootstrap(): Promise<WebBootstrapResult> {
  const params = new URLSearchParams(window.location.search);
  const remoteId = params.get("remote");
  const desktopOrigin = await resolveDesktopWsOrigin();
  const wsOrigin = desktopOrigin ?? resolveDefaultWsOrigin();
  // `/ws` stays the web-remote-replayable surface, matching the TS server. The
  // trusted desktop shell (Tauri) asks for its continuous profile explicitly; a
  // plain browser must never inherit the host-only connection mode.
  const desktopMode = desktopInvoke() !== null ? "?client_mode=desktop-continuous" : "";
  const wsUrl = remoteId ? `${wsOrigin}/ws/remote/${remoteId}` : `${wsOrigin}/ws${desktopMode}`;

  if (remoteId) {
    return { wsUrl };
  }

  try {
    const response = await fetch(`${desktopOrigin ?? ""}/api/server-info`, {
      cache: "no-store",
    });
    if (!response.ok) {
      return { wsUrl };
    }
    const serverInfo = (await response.json()) as {
      workspaces?: Array<{ path?: string; workspaceIdentity?: string }>;
    };
    const workspace = Array.isArray(serverInfo.workspaces) ? serverInfo.workspaces[0] : undefined;
    return {
      wsUrl,
      ...(workspace?.path ? { initialWorkspaceAbsPath: workspace.path } : {}),
      ...(workspace?.workspaceIdentity
        ? { initialWorkspaceIdentity: workspace.workspaceIdentity }
        : {}),
    };
  } catch {
    return { wsUrl };
  }
}

function WebBootstrapErrorScreen({ message }: { message: string }) {
  return (
    <div className="h-dvh min-h-dvh w-screen bg-background text-foreground">
      <div className="mx-auto flex h-full w-full max-w-lg items-center px-4">
        <section className="w-full rounded-xl border border-card-border bg-card p-5">
          <div className="flex items-center gap-3">
            <span className="size-2 rounded-full bg-destructive" />
            <h1 className="text-ui-xs font-medium">
              {/^zh\b/i.test(navigator.language)
                ? "Web Ã¥ÂÂ¯Ã¥Å Â¨Ã¥Â¤Â±Ã¨Â´Â¥"
                : "Web bootstrap failed"}
            </h1>
          </div>
          <p className="mt-2 break-all text-ui-xs/relaxed text-foreground-subtle">{message}</p>
          <button
            type="button"
            className="mt-4 rounded-lg border border-border bg-surface px-3 py-2 text-ui-xs text-foreground-subtle hover:bg-surface-hover"
            onClick={() => {
              window.location.reload();
            }}
          >
            {/^zh\b/i.test(navigator.language) ? "Ã©â€¡ÂÃ¨Â¯â€¢" : "Retry"}
          </button>
        </section>
      </div>
    </div>
  );
}

export function isNcagPath(pathname: string): boolean {
  const normalized = pathname.replace(/\/+$/, "");
  return normalized === "/nc-ag" || normalized === "/cn/nc-ag";
}

function renderWebBootstrapError(error: unknown): void {
  document.title = "ZCode - Web";
  root.render(
    <WebBootstrapErrorScreen message={error instanceof Error ? error.message : String(error)} />,
  );
}

async function bootstrapWebApp() {
  if (isConversationSharePath(window.location.pathname)) {
    await renderConversationSharePage();
    return;
  }

  // NC-AG operational dashboard (`/nc-ag`): a real page served by the same backend.
  if (isNcagPath(window.location.pathname)) {
    document.title = "NC-AG Orchestrator";
    root.render(
      <AppErrorBoundary>
        <NcagApp />
      </AppErrorBoundary>,
    );
    return;
  }

  let bootstrap: WebBootstrapResult;
  try {
    bootstrap = await resolveWebBootstrap();
  } catch (error) {
    renderWebBootstrapError(error);
    return;
  }

  try {
    const services = await connectViaWebSocket(bootstrap.wsUrl, {
      onClose: () => {},
    });
    const runtimeKind = desktopKind();
    const platform =
      runtimeKind === "tauri"
        ? createTauriPlatform()
        : runtimeKind === "ncui"
          ? createNcuiPlatform()
          : createWebPlatform();
    if (runtimeKind !== "none") setStreamClientId(await primeDesktopDeviceId());
    document.title = runtimeKind === "none" ? "ZCode - Web + Server" : "ZCode";

    root.render(
      <AppErrorBoundary>
        <ZCodeIntlProvider
          settingService={services.settingService}
          broadcastService={services.broadcastService}
        >
          <Root
            services={services}
            platform={platform}
            initialWorkspaceAbsPath={bootstrap.initialWorkspaceAbsPath}
            initialWorkspaceIdentity={bootstrap.initialWorkspaceIdentity}
            initialTaskId={bootstrap.initialTaskId}
            restoreSession={bootstrap.restoreSession}
            allowOpenWorkspace={bootstrap.allowOpenWorkspace}
            preferDirectoryBrowser
            supportsEmbeddedBrowser={false}
            allowRemoteWorkspace={false}
          />
        </ZCodeIntlProvider>
      </AppErrorBoundary>,
    );
  } catch (error) {
    renderWebBootstrapError(error);
  }
}

void bootstrapWebApp();
