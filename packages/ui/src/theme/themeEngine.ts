import type {
  ResolvedThemeTokens,
  ThemeDefinition,
  ThemeDefinitionMode,
  ThemePaletteInput,
  ThemeTokenMap,
} from "./types.js";
import { validateThemeDefinition } from "./types.js";
import { BUILT_IN_THEMES } from "./builtInThemes.js";

/**
 * 主题引擎：把主题定义（JSON）展开成完整 CSS 自定义属性表，并注入到文档。
 * 静态 styles.css 里的主题变量保留为首屏/无 JS 兜底；运行时注入层通过
 * `:root[data-zcode-theme]` / `.dark[data-zcode-theme]` 的更高优先级覆盖兜底值。
 */

const THEME_STYLE_ELEMENT_ID = "zcode-runtime-theme";
const THEME_DATA_ATTRIBUTE = "data-zcode-theme";
export const CUSTOM_THEMES_STORAGE_KEY = "zcode-custom-themes";
export const ACTIVE_CUSTOM_THEME_STORAGE_KEY = "zcode-active-custom-theme";

function mix(color: string, percent: number, into: string): string {
  return `color-mix(in oklab, ${color} ${percent}%, ${into})`;
}

function alpha(color: string, percent: number): string {
  return `color-mix(in oklab, ${color} ${percent}%, transparent)`;
}

/** 近似相对亮度（WCAG），用于给 success/warning 等底色选可读前景。 */
function luminanceOf(color: string): number | null {
  const match = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(color.trim());
  if (!match || !match[1]) return null;
  let value = match[1];
  if (value.length === 3) {
    value = value
      .split("")
      .map((ch) => ch + ch)
      .join("");
  }
  const r = parseInt(value.slice(0, 2), 16) / 255;
  const g = parseInt(value.slice(2, 4), 16) / 255;
  const b = parseInt(value.slice(4, 6), 16) / 255;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function readableForeground(background: string, mode: ThemeDefinitionMode): string {
  const luminance = luminanceOf(background);
  if (luminance === null) {
    return mode === "dark" ? "#0d0d0d" : "#ffffff";
  }
  return luminance > 0.55 ? "#0d0d0d" : "#ffffff";
}

const DEFAULT_CHART_COLORS: [string, string, string, string, string, string] = [
  "#0ea5e9",
  "#10b981",
  "#8b5cf6",
  "#f43f5e",
  "#f59e0b",
  "#06b6d4",
];

/**
 * 把紧凑调色板展开成完整语义 token 表。
 * 派生公式与 styles.css 中内置主题保持同族，保证导入的主题观感协调。
 */
export function expandPalette(
  palette: ThemePaletteInput,
  mode: ThemeDefinitionMode,
): ThemeTokenMap {
  const bg = palette.background;
  const fg = palette.foreground;
  const brand = palette.brand;
  const dark = mode === "dark";

  const surface = palette.surface ?? alpha(fg, dark ? 5 : 3);
  const card = palette.card ?? mix(fg, dark ? 6 : 4, bg);
  const popover = palette.popover ?? card;
  const border = palette.border ?? alpha(fg, dark ? 12 : 10);
  const success = palette.success ?? (dark ? "#22c55e" : "#16a34a");
  const warning = palette.warning ?? (dark ? "#eab308" : "#d97706");
  const destructive = palette.destructive ?? (dark ? "#ef4444" : "#dc2626");
  const primary = palette.primary ?? brand;
  const charts = palette.chart ?? DEFAULT_CHART_COLORS;
  const accent = palette.accent ?? mix(brand, dark ? 16 : 10, bg);
  const inverseForeground = dark ? "#0d0d0d" : "#ffffff";

  const tokens: ThemeTokenMap = {
    "--animated-gradient-text-strong": fg,
    "--animated-gradient-text-soft": alpha(fg, 22),

    "--color-background": bg,
    "--color-background-alt": alpha(bg, 70),
    "--color-background-win-alt": mix(fg, 10, bg),
    "--color-brand": brand,
    "--color-accent": accent,

    "--color-foreground": fg,
    "--color-foreground-subtle": alpha(fg, 60),
    "--color-foreground-subtlest": alpha(fg, dark ? 35 : 40),
    "--color-foreground-inverse": palette.primaryForeground ?? inverseForeground,

    "--color-border": border,
    "--color-border-hover": alpha(fg, dark ? 28 : 20),
    "--color-hover": alpha(fg, dark ? 6 : 5),
    "--color-selected": alpha(fg, 10),

    "--color-header": palette.header ?? mix(fg, dark ? 5 : 3, bg),
    "--color-panel": palette.panel ?? mix(fg, dark ? 6 : 4, bg),
    "--color-sidebar": palette.sidebar ?? mix(fg, dark ? 3 : 2, bg),

    "--color-surface": surface,
    "--color-surface-hover": palette.surface
      ? alpha(palette.surface, 60)
      : alpha(fg, dark ? 10 : 5),

    "--color-card": card,
    "--color-card-selected": mix(brand, 14, card),
    "--color-card-border": border,

    "--color-popover": popover,
    "--color-popover-foreground": fg,
    "--color-popover-header": mix(fg, 4, popover),
    "--color-popover-border": border,

    "--color-input": palette.input ?? card,
    "--color-input-focused": mix(fg, 2, bg),
    "--color-input-border": border,
    "--color-input-border-hover": alpha(fg, dark ? 28 : 20),
    "--color-input-border-focused": brand,

    "--color-tab": mix(fg, dark ? 6 : 4, bg),
    "--color-tab-active": bg,
    "--color-tab-border": border,

    "--color-menu": popover,
    "--color-menu-hover": mix(fg, 6, popover),

    "--color-primary": primary,
    "--color-primary-foreground": palette.primaryForeground ?? readableForeground(primary, mode),
    "--color-secondary": palette.secondary ?? alpha(fg, 12),

    "--color-tag": palette.tag ?? mix(fg, dark ? 16 : 12, bg),
    "--color-tooltip": mix(fg, dark ? 8 : 4, bg),
    "--color-tooltip-foreground": fg,
    "--color-toast": card,

    "--color-success": success,
    "--color-success-foreground": readableForeground(success, mode),
    "--color-warning": warning,
    "--color-warning-foreground": readableForeground(warning, mode),
    "--color-destructive": destructive,
    "--color-destructive-foreground": readableForeground(destructive, mode),
    "--color-feedback-privacy-hint": warning,

    "--color-diff-added": success,
    "--color-diff-added-foreground": readableForeground(success, mode),
    "--color-diff-removed": destructive,
    "--color-diff-removed-foreground": readableForeground(destructive, mode),

    "--color-git-none": fg,
    "--color-git-modified": warning,
    "--color-git-added": success,
    "--color-git-deleted": destructive,
    "--color-git-renamed": brand,
    "--color-git-untracked": success,
    "--color-git-ignored": alpha(fg, dark ? 35 : 40),
    "--color-git-descendant": warning,

    "--color-idle-task": charts[2],
    "--color-idle-task-surface": mix(charts[2], dark ? 16 : 10, bg),

    "--color-interaction-ask-surface": accent,
    "--color-interaction-ask-foreground": mix(brand, 75, fg),
    "--color-interaction-ask-fill": alpha(success, 20),
    "--color-interaction-confirmation-surface": mix(success, dark ? 16 : 12, bg),
    "--color-interaction-confirmation-foreground": success,

    "--color-usage-chart-1": charts[0],
    "--color-usage-chart-2": charts[1],
    "--color-usage-chart-3": charts[2],
    "--color-usage-chart-4": charts[3],
    "--color-usage-chart-5": charts[4],
    "--color-usage-chart-6": charts[5],

    "--color-usage-heatmap-0": mix(charts[0], 0, surface),
    "--color-usage-heatmap-1": mix(charts[0], 24, surface),
    "--color-usage-heatmap-2": mix(charts[0], 42, surface),
    "--color-usage-heatmap-3": mix(charts[0], 62, surface),
    "--color-usage-heatmap-4": mix(charts[0], 82, surface),

    "--color-context-breakdown-1": charts[0],
    "--color-context-breakdown-2": mix(charts[0], 78, bg),
    "--color-context-breakdown-3": mix(charts[0], 58, bg),
    "--color-context-breakdown-4": mix(charts[0], 42, bg),
    "--color-context-breakdown-5": mix(charts[0], 30, bg),
    "--color-context-breakdown-6": mix(charts[0], 20, bg),
    "--color-context-breakdown-7": mix(charts[0], 12, bg),

    "--color-workflow-rule": alpha(fg, 6),
    "--color-workflow-trace": alpha(fg, 32),
    "--color-workflow-trace-strong": alpha(fg, 58),

    "--color-find-highlight": mix(warning, dark ? 30 : 22, bg),
    "--color-find-highlight-active": mix(warning, dark ? 70 : 55, bg),
  };
  return tokens;
}

/** 取得主题两个模式的完整 token 表（tokens 优先，否则展开 palette）。 */
export function resolveDefinitionTokens(definition: ThemeDefinition): ResolvedThemeTokens {
  if (definition.tokens) {
    return { light: definition.tokens.light, dark: definition.tokens.dark };
  }
  if (definition.palette) {
    return {
      light: expandPalette(definition.palette.light, "light"),
      dark: expandPalette(definition.palette.dark, "dark"),
    };
  }
  throw new Error(`Theme "${definition.id}" has neither tokens nor palette`);
}

function serializeTokens(selector: string, tokens: ThemeTokenMap): string {
  const declarations = Object.entries(tokens)
    .map(([name, value]) => `  ${name}: ${value};`)
    .join("\n");
  return `${selector} {\n${declarations}\n}`;
}

export function buildThemeCss(definition: ThemeDefinition): string {
  const { light, dark } = resolveDefinitionTokens(definition);
  const scope = `[${THEME_DATA_ATTRIBUTE}="${definition.id}"]`;
  return [
    `/* runtime theme: ${definition.name} (${definition.id}) */`,
    serializeTokens(`:root${scope}`, light),
    serializeTokens(`.dark${scope}`, dark),
  ].join("\n");
}

function ensureStyleElement(): HTMLStyleElement {
  const existing = document.getElementById(THEME_STYLE_ELEMENT_ID);
  if (existing instanceof HTMLStyleElement) {
    return existing;
  }
  const element = document.createElement("style");
  element.id = THEME_STYLE_ELEMENT_ID;
  document.head.append(element);
  return element;
}

/** 应用（注入）一个主题定义；同时写入 data-zcode-theme 标记。 */
export function applyThemeDefinition(definition: ThemeDefinition): void {
  if (typeof document === "undefined") return;
  const styleElement = ensureStyleElement();
  styleElement.textContent = buildThemeCss(definition);
  document.documentElement.setAttribute(THEME_DATA_ATTRIBUTE, definition.id);
}

/** 清除运行时主题注入，回到静态兜底主题。 */
export function clearAppliedThemeDefinition(): void {
  if (typeof document === "undefined") return;
  const element = document.getElementById(THEME_STYLE_ELEMENT_ID);
  if (element) {
    element.textContent = "";
  }
  document.documentElement.removeAttribute(THEME_DATA_ATTRIBUTE);
}

// ============================================================================
// 主题注册表（内置 + 用户自定义持久化）
// ============================================================================

function readSafeStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeSafeStorage(key: string, value: string): void {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // 存储不可用（隐私模式等）时主题仍可在当前会话生效，只是不持久化。
  }
}

export function loadCustomThemes(): ThemeDefinition[] {
  const raw = readSafeStorage(CUSTOM_THEMES_STORAGE_KEY);
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const themes: ThemeDefinition[] = [];
    for (const entry of parsed) {
      try {
        const definition = validateThemeDefinition(entry);
        themes.push({ ...definition, source: "custom" });
      } catch {
        // 单条损坏不影响其它主题。
      }
    }
    return themes;
  } catch {
    return [];
  }
}

export function saveCustomThemes(themes: readonly ThemeDefinition[]): void {
  writeSafeStorage(CUSTOM_THEMES_STORAGE_KEY, JSON.stringify(themes));
}

export function getActiveCustomThemeId(): string | null {
  return readSafeStorage(ACTIVE_CUSTOM_THEME_STORAGE_KEY);
}

export function setActiveCustomThemeId(id: string | null): void {
  if (id === null) {
    try {
      window.localStorage.removeItem(ACTIVE_CUSTOM_THEME_STORAGE_KEY);
    } catch {
      // ignore
    }
    return;
  }
  writeSafeStorage(ACTIVE_CUSTOM_THEME_STORAGE_KEY, id);
}

/** 导出为主题 JSON 文本（缩进两格，便于 diff 与手工编辑）。 */
export function exportThemeJson(definition: ThemeDefinition): string {
  const payload = {
    id: definition.id,
    name: definition.name,
    description: definition.description,
    version: definition.version,
    ...(definition.tokens ? { tokens: definition.tokens } : {}),
    ...(definition.palette ? { palette: definition.palette } : {}),
  };
  return JSON.stringify(payload, null, 2);
}

export class ThemeImportError extends Error {}

/** 解析导入的 JSON；失败抛出 ThemeImportError（message 可直接展示给用户）。 */
export function importThemeJson(text: string): ThemeDefinition {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new ThemeImportError("Not valid JSON");
  }
  try {
    return validateThemeDefinition(parsed);
  } catch (error) {
    throw new ThemeImportError(error instanceof Error ? error.message : "Invalid theme");
  }
}

/** 导入 id 冲突时追加后缀，保证注册表 id 唯一。 */
export function withUniqueId(
  definition: ThemeDefinition,
  existingIds: ReadonlySet<string>,
): ThemeDefinition {
  if (!existingIds.has(definition.id)) return definition;
  let suffix = 2;
  while (existingIds.has(`${definition.id}-${suffix}`)) {
    suffix += 1;
  }
  return { ...definition, id: `${definition.id}-${suffix}` };
}

/** 在内置 + 自定义注册表中查找主题。 */
export function findThemeDefinition(
  id: string,
  customThemes: readonly ThemeDefinition[] = [],
): ThemeDefinition | undefined {
  return (
    BUILT_IN_THEMES.find((theme) => theme.id === id) ??
    customThemes.find((theme) => theme.id === id)
  );
}

/**
 * 按 id 应用主题；id 不存在（如被删除）时清除注入，回到静态兜底主题。
 * 返回是否实际应用了一个主题定义。
 */
export function applyCustomThemeById(
  id: string | null,
  customThemes: readonly ThemeDefinition[] = [],
): boolean {
  if (!id) {
    clearAppliedThemeDefinition();
    return false;
  }
  const definition = findThemeDefinition(id, customThemes);
  if (!definition) {
    clearAppliedThemeDefinition();
    return false;
  }
  applyThemeDefinition(definition);
  return true;
}
