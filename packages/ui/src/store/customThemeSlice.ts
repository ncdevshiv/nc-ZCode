import type { ThemeDefinition } from "@/theme/types.js";
import {
  applyCustomThemeById,
  getActiveCustomThemeId,
  loadCustomThemes,
  saveCustomThemes,
  setActiveCustomThemeId as persistActiveCustomThemeId,
} from "@/theme/themeEngine.js";

/**
 * 自定义主题切片：主题定义持久化在 localStorage，激活 id 随 store 广播跨窗口同步。
 * 从 store/index.ts 拆出，避免主 store 文件继续膨胀。
 */
export interface CustomThemeSliceState {
  /** 已安装的自定义主题（JSON 定义） */
  customThemes: ThemeDefinition[];
  /** 当前生效的自定义主题 id；null 表示使用内置主题 */
  customThemeId: string | null;
  setActiveCustomTheme: (id: string | null) => void;
  /** 新增或更新（同 id 覆盖）自定义主题，返回最终入库的定义 */
  upsertCustomTheme: (definition: ThemeDefinition) => ThemeDefinition;
  removeCustomTheme: (id: string) => void;
}

export function createCustomThemeSlice(
  set: (partial: Partial<CustomThemeSliceState>) => void,
  get: () => CustomThemeSliceState,
): CustomThemeSliceState {
  return {
    customThemes: loadCustomThemes(),
    customThemeId: getActiveCustomThemeId(),
    setActiveCustomTheme: (id) => {
      persistActiveCustomThemeId(id);
      applyCustomThemeById(id, get().customThemes);
      set({ customThemeId: id });
    },
    upsertCustomTheme: (definition) => {
      const existing = get().customThemes;
      const next = existing.some((theme) => theme.id === definition.id)
        ? existing.map((theme) => (theme.id === definition.id ? definition : theme))
        : [...existing, definition];
      saveCustomThemes(next);
      set({ customThemes: next });
      return definition;
    },
    removeCustomTheme: (id) => {
      const next = get().customThemes.filter((theme) => theme.id !== id);
      saveCustomThemes(next);
      set({ customThemes: next });
      if (get().customThemeId === id) {
        persistActiveCustomThemeId(null);
        applyCustomThemeById(null);
        set({ customThemeId: null });
      }
    },
  };
}

/** 启动/恢复时应用 store 中记录的激活自定义主题。 */
export function applyStoredCustomTheme(
  state: Pick<CustomThemeSliceState, "customThemeId" | "customThemes">,
): void {
  applyCustomThemeById(state.customThemeId, state.customThemes);
}
