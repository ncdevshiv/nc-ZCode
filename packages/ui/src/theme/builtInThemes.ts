import type { ThemeDefinition } from "./types.js";
import {
  defaultDarkTokens,
  defaultLightTokens,
  zaiDarkTokenOverrides,
  zaiLightTokenOverrides,
} from "./builtInThemeTokens.js";

/**
 * 内置主题注册表。default / zai-mono 的 token 与 styles.css 静态兜底一致；
 * ocean / sunset 演示「紧凑调色板」路径（引擎按公式展开完整 token）。
 * 每个主题必须同时提供 light 与 dark 两套定义。
 */

export const DEFAULT_THEME_ID = "default";
export const ZAI_MONO_THEME_ID = "zai-mono";

export const BUILT_IN_THEMES: readonly ThemeDefinition[] = [
  {
    id: DEFAULT_THEME_ID,
    name: "Default",
    description: "Sky-accent light and dark themes shipped as the visual fallback.",
    version: 1,
    source: "builtin",
    tokens: { light: defaultLightTokens, dark: defaultDarkTokens },
  },
  {
    id: ZAI_MONO_THEME_ID,
    name: "Zai Mono",
    description: "Monochrome brand with the signature blue accent, light and dark.",
    version: 1,
    source: "builtin",
    tokens: {
      light: { ...defaultLightTokens, ...zaiLightTokenOverrides },
      dark: { ...defaultDarkTokens, ...zaiDarkTokenOverrides },
    },
  },
  {
    id: "ocean",
    name: "Ocean",
    description: "Calm deep-sea blues for long sessions, in light and dark.",
    version: 1,
    source: "builtin",
    palette: {
      light: {
        background: "#f3f8fb",
        foreground: "#1b2a38",
        brand: "#0e7db8",
        accent: "#dcf0fb",
        card: "#ffffff",
        success: "#0f9d6a",
        warning: "#d97706",
        destructive: "#dc2626",
      },
      dark: {
        background: "#0b1622",
        foreground: "#d7e5f0",
        brand: "#4cc3ff",
        accent: "#0d2c42",
        card: "#132435",
        popover: "#16283b",
        success: "#34d399",
        warning: "#fbbf24",
        destructive: "#f87171",
      },
    },
  },
  {
    id: "sunset",
    name: "Sunset",
    description: "Warm ember accents with soft paper backgrounds, light and dark.",
    version: 1,
    source: "builtin",
    palette: {
      light: {
        background: "#fbf7f3",
        foreground: "#33261e",
        brand: "#e2622b",
        accent: "#fdeadd",
        card: "#ffffff",
        success: "#15803d",
        warning: "#b45309",
        destructive: "#dc2626",
      },
      dark: {
        background: "#1b1410",
        foreground: "#f2e6dc",
        brand: "#ff8a4c",
        accent: "#3a2317",
        card: "#291d15",
        popover: "#2d2018",
        success: "#4ade80",
        warning: "#fbbf24",
        destructive: "#f87171",
      },
    },
  },
];
