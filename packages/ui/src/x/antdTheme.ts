/**
 * ZCode 主题 → antd ThemeConfig 桥接层。
 *
 * antd v6 走纯 CSS 变量架构：token 会落成 `--ant-*` 自定义属性。
 * 这里不复制调色板，而是运行时读取 documentElement 上已解析的 `--color-*`
 * 语义 token（zai-light / zai-dark / default / 自定义主题全部生效），
 * 保证 antd 与既有 Tailwind 表面永远同源。
 */
import { theme as antdTheme, type ThemeConfig } from "antd";
import type { ResolvedTheme } from "@/useTheme.js";

/** antd 用到但 ZCode 没有同名语义 token 的兜底值；正常路径不会命中。 */
const FALLBACK_LIGHT = {
  background: "#fafafa",
  foreground: "#171717",
  foregroundSubtle: "rgba(23, 23, 23, 0.64)",
  foregroundSubtlest: "rgba(23, 23, 23, 0.42)",
  card: "#ffffff",
  popover: "#ffffff",
  tooltip: "#ffffff",
  border: "rgba(0, 0, 0, 0.12)",
  primary: "#171717",
  brand: "#0284c7",
  accent: "#f0f9ff",
  secondary: "rgba(0, 0, 0, 0.06)",
  tag: "rgba(0, 0, 0, 0.04)",
  hover: "rgba(0, 0, 0, 0.05)",
  selected: "rgba(0, 0, 0, 0.1)",
  success: "#16a34a",
  warning: "#d97706",
  destructive: "#dc2626",
} as const;

const FALLBACK_DARK = {
  background: "#0a0a0a",
  foreground: "#e5e5e5",
  foregroundSubtle: "rgba(229, 229, 229, 0.64)",
  foregroundSubtlest: "rgba(229, 229, 229, 0.42)",
  card: "#171717",
  popover: "#1f1f1f",
  tooltip: "#262626",
  border: "rgba(255, 255, 255, 0.14)",
  primary: "#e5e5e5",
  brand: "#38bdf8",
  accent: "rgba(56, 189, 248, 0.12)",
  secondary: "rgba(255, 255, 255, 0.08)",
  tag: "rgba(255, 255, 255, 0.08)",
  hover: "rgba(255, 255, 255, 0.06)",
  selected: "rgba(255, 255, 255, 0.1)",
  success: "#22c55e",
  warning: "#eab308",
  destructive: "#ef4444",
} as const;

function readColorVar(name: string, fallback: string): string {
  if (typeof document === "undefined") return fallback;
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return value || fallback;
}

function readFontSizeVar(): number {
  if (typeof document === "undefined") return 14;
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--ui-font-size").trim();
  const px = Number.parseFloat(raw);
  return Number.isFinite(px) && px > 0 ? px : 14;
}

type FallbackKey = keyof typeof FALLBACK_LIGHT;

/**
 * 把当前生效的 ZCode 主题 token 映射成 antd ThemeConfig。
 * resolved 只决定明暗算法；颜色一律来自运行时 CSS 变量，
 * 因此自定义主题（data-zcode-theme 注入层）无需额外适配。
 * 语义色的 hover/active/bg 派生交给 antd algorithm，避免把中性主色刷成死色。
 */
export function buildZCodeAntdTheme(resolved: ResolvedTheme): ThemeConfig {
  const fallback = resolved === "dark" ? FALLBACK_DARK : FALLBACK_LIGHT;
  const color = (name: string, key: FallbackKey) => readColorVar(name, fallback[key]);

  return {
    algorithm: resolved === "dark" ? antdTheme.darkAlgorithm : antdTheme.defaultAlgorithm,
    token: {
      // ZCode 的主行动色是中性 --color-primary（近黑/近白），品牌强调走 --color-brand。
      colorPrimary: color("--color-primary", "primary"),
      colorLink: color("--color-brand", "brand"),
      colorInfo: color("--color-brand", "brand"),
      colorSuccess: color("--color-success", "success"),
      colorWarning: color("--color-warning", "warning"),
      colorError: color("--color-destructive", "destructive"),
      colorText: color("--color-foreground", "foreground"),
      colorTextSecondary: color("--color-foreground-subtle", "foregroundSubtle"),
      colorTextTertiary: color("--color-foreground-subtlest", "foregroundSubtlest"),
      colorTextQuaternary: color("--color-foreground-subtlest", "foregroundSubtlest"),
      colorBgLayout: color("--color-background", "background"),
      colorBgContainer: color("--color-card", "card"),
      colorBgElevated: color("--color-popover", "popover"),
      colorBgSpotlight: color("--color-tooltip", "tooltip"),
      colorBgMask: resolved === "dark" ? "rgba(0, 0, 0, 0.55)" : "rgba(0, 0, 0, 0.45)",
      colorBgTextHover: color("--color-hover", "hover"),
      colorBgTextActive: color("--color-selected", "selected"),
      colorFill: color("--color-secondary", "secondary"),
      colorFillSecondary: color("--color-tag", "tag"),
      colorFillTertiary: color("--color-hover", "hover"),
      colorFillQuaternary: color("--color-hover", "hover"),
      colorBorder: color("--color-border", "border"),
      colorBorderSecondary: color("--color-border", "border"),
      colorSplit: color("--color-border", "border"),
      // 与 DESIGN.md 的容器层级对齐：控件 lg / 普通容器 xl / 浮层 2xl。
      borderRadius: 8,
      borderRadiusLG: 12,
      borderRadiusSM: 6,
      borderRadiusXS: 4,
      fontSize: readFontSizeVar(),
      fontFamily:
        "-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif",
      fontFamilyCode:
        "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, 'Liberation Mono', 'Courier New', 'Microsoft YaHei UI', 'PingFang SC', 'Noto Sans CJK SC', monospace",
      lineHeight: 1.7,
      controlHeight: 32,
      wireframe: false,
      motion: true,
    },
    components: {
      Menu: {
        // DESIGN.md 密度基线：侧栏导航沿用原 h-8 ghost 按钮的高度与内边距。
        itemHeight: 32,
        itemPaddingInline: "8px",
        // antd 默认 itemBg=colorBgContainer 会在侧栏结构面上画出卡片色块；
        // 菜单壳保持透明，悬停/选中态仍由 itemHoverBg/itemSelectedBg 提供。
        itemBg: "transparent",
        // DESIGN.md 菜单项圆角为 rounded-md(6px)，antd 默认 itemBorderRadius=12 过圆。
        itemBorderRadius: 6,
      },
    },
  };
}
