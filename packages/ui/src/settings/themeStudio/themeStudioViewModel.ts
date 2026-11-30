import { BUILT_IN_THEMES, DEFAULT_THEME_ID, ZAI_MONO_THEME_ID } from "@/theme/builtInThemes.js";
import {
  exportThemeJson,
  importThemeJson,
  resolveDefinitionTokens,
  withUniqueId,
  ThemeImportError,
} from "@/theme/themeEngine.js";
import type { ThemeDefinition } from "@/theme/types.js";
import type { Theme } from "@/useTheme.js";
import { normalizeThemePreference } from "@/useTheme.js";

/** 主题卡片预览用的关键色。 */
export interface ThemeSwatches {
  background: string;
  foreground: string;
  brand: string;
  header: string;
  surface: string;
}

export function getThemeSwatches(
  definition: ThemeDefinition,
  mode: "light" | "dark",
): ThemeSwatches {
  const tokens = resolveDefinitionTokens(definition)[mode];
  return {
    background: tokens["--color-background"] ?? "#ffffff",
    foreground: tokens["--color-foreground"] ?? "#000000",
    brand: tokens["--color-brand"] ?? "#0ea5e9",
    header: tokens["--color-header"] ?? tokens["--color-background"] ?? "#ffffff",
    surface: tokens["--color-surface"] ?? "rgba(0,0,0,0.04)",
  };
}

/**
 * 内置 default / zai-mono 就是静态兜底主题：激活它们等于清除自定义注入层。
 * 其余主题通过 customThemeId 生效。
 */
export function isThemeActive(
  definition: ThemeDefinition,
  customThemeId: string | null,
  themePreference: Theme,
): boolean {
  const isBaseTheme =
    definition.source === "builtin" &&
    (definition.id === DEFAULT_THEME_ID || definition.id === ZAI_MONO_THEME_ID);
  if (isBaseTheme) {
    if (customThemeId !== null) return false;
    const normalized = normalizeThemePreference(themePreference);
    const activeBaseId =
      normalized === "light" || normalized === "dark" ? DEFAULT_THEME_ID : ZAI_MONO_THEME_ID;
    return definition.id === activeBaseId;
  }
  return customThemeId === definition.id;
}

export function downloadThemeJson(definition: ThemeDefinition): void {
  const blob = new Blob([exportThemeJson(definition)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `zcode-theme-${definition.id}.json`;
  anchor.click();
  URL.revokeObjectURL(url);
}

export class ThemeFileReadError extends Error {}

export async function readThemeFile(file: File): Promise<ThemeDefinition> {
  const text = await file.text();
  try {
    return importThemeJson(text);
  } catch (error) {
    if (error instanceof ThemeImportError) {
      throw new ThemeFileReadError(error.message);
    }
    throw new ThemeFileReadError("Not valid JSON");
  }
}

/** 导入前做 id 唯一化；与内置主题或既有自定义主题冲突时自动加后缀。 */
export function prepareImportedTheme(
  definition: ThemeDefinition,
  existingCustomThemes: readonly ThemeDefinition[],
): ThemeDefinition {
  const existingIds = new Set<string>([
    ...BUILT_IN_THEMES.map((theme) => theme.id),
    ...existingCustomThemes.map((theme) => theme.id),
  ]);
  return withUniqueId({ ...definition, source: "custom" }, existingIds);
}
