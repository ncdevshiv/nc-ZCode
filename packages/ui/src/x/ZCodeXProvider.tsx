/**
 * ZCodeXProvider —— Ant Design X / antd 的应用级 Provider。
 *
 * 职责：
 * - 用当前生效的 ZCode 主题（明/暗 + 自定义主题 CSS 变量）生成 antd ThemeConfig；
 * - 把应用 locale 映射为 antd locale；
 * - 通过 XProvider 同时下发 antd ConfigProvider 与 X 组件配置。
 *
 * 挂载位置：必须位于 StoreProvider 之内（读取 theme / locale / customThemeId）。
 */
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { XProvider } from "@ant-design/x";
import { useZCodeStoreWithDefault } from "@/store/StoreProvider.js";
import { resolveTheme, type Theme } from "@/useTheme.js";
import { buildZCodeAntdTheme } from "./antdTheme.js";
import { zcodeXLocaleEnUS, zcodeXLocaleZhCN } from "./locales.js";

const DEFAULT_THEME: Theme = "zai-dark";
const DEFAULT_LOCALE = "zh-CN";

function useResolvedScheme(theme: Theme): "light" | "dark" {
  const [systemDark, setSystemDark] = useState(() =>
    typeof window !== "undefined"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : false,
  );

  useEffect(() => {
    if (theme !== "system") return;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (event: MediaQueryListEvent) => setSystemDark(event.matches);
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, [theme]);

  if (theme === "system") return systemDark ? "dark" : "light";
  return resolveTheme(theme);
}

export function ZCodeXProvider({ children }: { children: ReactNode }) {
  const theme = useZCodeStoreWithDefault((state) => state.theme, DEFAULT_THEME);
  // customThemeId 只作为重算信号：真正的颜色由运行时 CSS 变量提供。
  const customThemeId = useZCodeStoreWithDefault((state) => state.customThemeId, null);
  const locale = useZCodeStoreWithDefault((state) => state.locale, DEFAULT_LOCALE);
  const resolved = useResolvedScheme(theme);

  const antdTheme = useMemo(
    () => buildZCodeAntdTheme(resolved),
    // customThemeId 参与依赖：切换自定义主题时注入层已更新，重读 CSS 变量。
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [resolved, theme, customThemeId],
  );

  const antdLocale = useMemo(() => {
    const normalized = locale.toLowerCase();
    // XProvider 的 locale 同时喂给 antd ConfigProvider 与 X 组件文案，
    // 需要 xLocale + antd Locale 的合并对象。
    return normalized.startsWith("zh") ? zcodeXLocaleZhCN : zcodeXLocaleEnUS;
  }, [locale]);

  return (
    <XProvider theme={antdTheme} locale={antdLocale}>
      {children}
    </XProvider>
  );
}
