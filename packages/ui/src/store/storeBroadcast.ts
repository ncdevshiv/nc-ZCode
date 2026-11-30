import type { IBroadcastService } from "@zcode/services";
import type { Theme } from "../useTheme.js";
import { applyTheme } from "../useTheme.js";
import { applyStoredCustomTheme } from "@/store/customThemeSlice.js";
import { applyUiFontSizePx } from "@/lib/uiFontSize.js";
import {
  normalizeInterfaceMode,
  type InterfaceMode,
} from "@/lib/interfaceMode.js";
import { logger } from "@/logger.js";

/**
 * 跨窗口状态同步切片。
 *
 * 只有 BROADCAST_FIELDS 里的字段会广播；广播解析后调用 store 的对应 setter，
 * 确保副作用（localStorage、DOM）与本地修改走同一条路径。
 */
const BROADCAST_FIELDS = new Set([
  "theme",
  "locale",
  "uiFontSizePx",
  "interfaceMode",
  "customThemeId",
]);

type BroadcastField =
  | "theme"
  | "locale"
  | "uiFontSizePx"
  | "interfaceMode"
  | "customThemeId";

/** 广播频道名前缀 */
export const STATE_CHANNEL_PREFIX = "state:";

export interface StoreBroadcastDeps {
  broadcastService: IBroadcastService;
  useStore: {
    subscribe: (
      listener: (
        state: Record<string, unknown>,
        prevState: Record<string, unknown>,
      ) => void,
    ) => unknown;
    getState: () => Record<string, unknown> & {
      setTheme: (theme: Theme) => void;
      setActiveCustomTheme: (id: string | null) => void;
      setLocale: (locale: string) => void;
      setInterfaceMode: (mode: InterfaceMode) => void;
      setUiFontSizePx: (px: number) => void;
    };
  };
}

/**
 * 订阅 store 变化并广播跨窗口字段；同时监听其他窗口的广播并应用。
 * 返回解绑函数（测试或 HMR 需要时使用）。
 */
export function attachStoreBroadcast({
  broadcastService,
  useStore,
}: StoreBroadcastDeps): () => void {
  /** 标记：正在应用来自广播的更新，此时不再重复广播（防止循环） */
  let applyingBroadcast = false;

  // Zustand v5 的 setState 在 replace=true/false 上使用了不同重载，
  // 之前直接包一层并透传 replace，会在严格类型下落到互不兼容的签名分支。
  // 这里改成订阅状态变化后再广播，只比较真正需要跨窗口同步的字段，逻辑更直观，也避免重载冲突。
  const unsubscribe = useStore.subscribe((state, prevState) => {
    if (applyingBroadcast) {
      return;
    }

    for (const field of BROADCAST_FIELDS as Set<BroadcastField>) {
      if (state[field] === prevState[field]) {
        continue;
      }

      broadcastService.send({
        channel: `${STATE_CHANNEL_PREFIX}${field}`,
        payload: state[field],
      });
    }
  });

  // 监听来自其他窗口的广播
  const disposeMessage = broadcastService.onMessage((msg) => {
    if (!msg.channel.startsWith(STATE_CHANNEL_PREFIX)) return;

    const field = msg.channel.slice(
      STATE_CHANNEL_PREFIX.length,
    ) as BroadcastField;
    if (!BROADCAST_FIELDS.has(field)) return;

    applyingBroadcast = true;
    try {
      // 调用对应的 setter，确保副作用（localStorage、DOM）也执行
      const state = useStore.getState();
      if (field === "theme" && typeof msg.payload === "string") {
        state.setTheme(msg.payload as Theme);
      } else if (
        field === "customThemeId" &&
        (msg.payload === null || typeof msg.payload === "string")
      ) {
        state.setActiveCustomTheme(msg.payload);
      } else if (field === "locale" && typeof msg.payload === "string") {
        state.setLocale(msg.payload);
      } else if (
        field === "interfaceMode" &&
        (msg.payload === "office" || msg.payload === "coding")
      ) {
        state.setInterfaceMode(normalizeInterfaceMode(msg.payload));
      } else if (field === "uiFontSizePx" && typeof msg.payload === "number") {
        state.setUiFontSizePx(msg.payload);
      }
    } finally {
      applyingBroadcast = false;
    }
  });

  return () => {
    (unsubscribe as unknown as () => void)();
    (disposeMessage as unknown as () => void)();
  };
}

export interface SystemThemeSyncDeps {
  getTheme: () => Theme;
  onStoreThemeChange: (
    listener: (state: { theme: Theme }) => void,
  ) => () => void;
}

/**
 * system 主题需要持续订阅系统亮暗变化，不能只在切换到 system 的瞬间应用一次。
 * 否则用户后续切系统主题时，DOM 上的 dark class 不会同步更新，看起来就像“跟随系统失效”。
 */
export function createSystemThemeSync({
  getTheme,
  onStoreThemeChange,
}: SystemThemeSyncDeps): {
  sync: (theme: Theme) => void;
  dispose: () => void;
} {
  let cleanupSystemThemeListener: (() => void) | null = null;

  const sync = (theme: Theme) => {
    cleanupSystemThemeListener?.();
    cleanupSystemThemeListener = null;

    if (theme !== "system" || typeof window === "undefined") {
      return;
    }

    const mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    const handleSystemThemeChange = () => {
      if (getTheme() !== "system") {
        return;
      }
      applyTheme("system");
    };

    if (typeof mediaQuery.addEventListener === "function") {
      mediaQuery.addEventListener("change", handleSystemThemeChange);
      cleanupSystemThemeListener = () => {
        mediaQuery.removeEventListener("change", handleSystemThemeChange);
      };
      return;
    }

    // 某些 Electron / Chromium 组合仍然只支持旧版 MediaQueryList listener API。
    // 如果这里只调用 addEventListener，system 模式切系统主题时会完全收不到通知。
    mediaQuery.addListener(handleSystemThemeChange);
    cleanupSystemThemeListener = () => {
      mediaQuery.removeListener(handleSystemThemeChange);
    };
  };

  const unsubscribeStore = onStoreThemeChange((state) => {
    sync(state.theme);
  });

  return {
    sync,
    dispose: () => {
      unsubscribeStore();
      cleanupSystemThemeListener?.();
      cleanupSystemThemeListener = null;
    },
  };
}

/** 启动时应用一次主题/自定义主题/字号；供 createZCodeStore 复用。 */
export function applyInitialStoreSideEffects(
  getState: () => {
    theme: Theme;
    customThemeId: string | null;
    customThemes: Record<string, unknown>;
    uiFontSizePx: number;
  },
  resolveTheme: (theme: Theme) => "dark" | "light",
): void {
  const state = getState();
  applyTheme(state.theme);
  applyStoredCustomTheme(state as never); // 启动时应用已激活的自定义主题注入层。
  applyUiFontSizePx(state.uiFontSizePx);
  document.documentElement.classList.toggle(
    "dark",
    resolveTheme(state.theme) === "dark",
  );
}

export { logger as storeLogger };
