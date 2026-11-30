/**
 * 主题定义的纯类型与校验。
 * 主题是一份 JSON 数据：既支持「紧凑调色板 palette」（引擎按 styles.css 同款公式展开成完整 token），
 * 也支持「完整 token 表 tokens」（内置主题使用，保证与现有视觉完全一致）。
 * 每个主题必须同时提供 light 与 dark 两套定义。
 */

/** CSS 自定义属性名 → 值（值可以是任意合法 CSS 颜色/表达式，如 color-mix(...)）。 */
export type ThemeTokenMap = Record<string, string>;

/** 紧凑调色板：用户/导入者只需要给出核心色，其余 token 由引擎派生。 */
export interface ThemePaletteInput {
  /** 页面背景 */
  background: string;
  /** 主前景文字色 */
  foreground: string;
  /** 品牌强调色（链接、激活指示、主按钮） */
  brand: string;
  /** 弱强调面（选中高亮、品牌浅底） */
  accent?: string;
  /** 低海拔容器面 */
  surface?: string;
  /** 内容卡片背景 */
  card?: string;
  /** 浮层背景 */
  popover?: string;
  /** 输入框背景 */
  input?: string;
  /** 顶栏背景 */
  header?: string;
  /** 侧栏背景 */
  sidebar?: string;
  /** 面板背景 */
  panel?: string;
  /** 边框色 */
  border?: string;
  success?: string;
  warning?: string;
  destructive?: string;
  primary?: string;
  primaryForeground?: string;
  secondary?: string;
  tag?: string;
  /** 用量图表六个序列色 */
  chart?: [string, string, string, string, string, string];
}

export type ThemeDefinitionMode = "light" | "dark";

export interface ThemeDefinition {
  /** 稳定 id（导入时冲突会自动加后缀） */
  id: string;
  name: string;
  description?: string;
  version: 1;
  source: "builtin" | "custom";
  /** 完整 token 表（与 palette 二选一；同时存在时 tokens 优先） */
  tokens?: { light: ThemeTokenMap; dark: ThemeTokenMap };
  /** 紧凑调色板（引擎展开为完整 token 表） */
  palette?: { light: ThemePaletteInput; dark: ThemePaletteInput };
}

export interface ResolvedThemeTokens {
  light: ThemeTokenMap;
  dark: ThemeTokenMap;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0;
}

function isColorValue(value: unknown): value is string {
  return isNonEmptyString(value) && value.length <= 200;
}

function validatePalette(value: unknown, label: string): ThemePaletteInput {
  if (!isRecord(value)) {
    throw new Error(`${label}: palette must be an object`);
  }
  for (const key of ["background", "foreground", "brand"] as const) {
    if (!isColorValue(value[key])) {
      throw new Error(`${label}: palette.${key} must be a color string`);
    }
  }
  const chart = value.chart;
  if (chart !== undefined) {
    if (
      !Array.isArray(chart) ||
      chart.length !== 6 ||
      !chart.every((entry) => isColorValue(entry))
    ) {
      throw new Error(`${label}: palette.chart must be an array of 6 colors`);
    }
  }
  return value as unknown as ThemePaletteInput;
}

/**
 * 校验并规范化一份主题 JSON。失败时抛出带原因的 Error，由调用方转成用户提示。
 */
export function validateThemeDefinition(input: unknown): ThemeDefinition {
  if (!isRecord(input)) {
    throw new Error("Theme must be a JSON object");
  }
  if (!isNonEmptyString(input.id) || !/^[a-z0-9][a-z0-9-_]{0,63}$/i.test(input.id.trim())) {
    throw new Error("Theme.id must be 1-64 chars of letters, digits, '-' or '_'");
  }
  if (!isNonEmptyString(input.name)) {
    throw new Error("Theme.name must be a non-empty string");
  }
  if (input.version !== 1) {
    throw new Error("Theme.version must be 1");
  }

  const hasTokens = isRecord(input.tokens);
  const hasPalette = isRecord(input.palette);
  if (!hasTokens && !hasPalette) {
    throw new Error("Theme requires either `tokens` or `palette` with light and dark modes");
  }

  const definition: ThemeDefinition = {
    id: input.id.trim(),
    name: input.name.trim(),
    version: 1,
    source: input.source === "builtin" ? "builtin" : "custom",
  };
  if (isNonEmptyString(input.description)) {
    definition.description = input.description.trim();
  }

  if (hasTokens) {
    const tokens = input.tokens as Record<string, unknown>;
    if (!isRecord(tokens.light) || !isRecord(tokens.dark)) {
      throw new Error("Theme.tokens requires light and dark token maps");
    }
    definition.tokens = {
      light: tokens.light as ThemeTokenMap,
      dark: tokens.dark as ThemeTokenMap,
    };
  }
  if (hasPalette) {
    const palette = input.palette as Record<string, unknown>;
    definition.palette = {
      light: validatePalette(palette.light, "Theme.palette.light"),
      dark: validatePalette(palette.dark, "Theme.palette.dark"),
    };
  }
  if (!definition.tokens && !definition.palette) {
    throw new Error("Theme requires light and dark definitions");
  }
  return definition;
}
