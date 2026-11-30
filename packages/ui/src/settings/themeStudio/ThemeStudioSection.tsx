import { Check, Download, Trash2, Upload } from "lucide-react";
import { useMemo, useRef } from "react";
import { Button } from "@/components/ui/button.js";
import { Card, CardContent } from "@/components/ui/card.js";
import { toast } from "@/components/ui/toast.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { useZCodeStore } from "@/store/StoreProvider.js";
import { BUILT_IN_THEMES, DEFAULT_THEME_ID, ZAI_MONO_THEME_ID } from "@/theme/builtInThemes.js";
import type { ThemeDefinition } from "@/theme/types.js";
import { normalizeThemePreference } from "@/useTheme.js";
import {
  downloadThemeJson,
  getThemeSwatches,
  isThemeActive,
  prepareImportedTheme,
  readThemeFile,
} from "@/settings/themeStudio/themeStudioViewModel.js";

/** 单个主题的迷你预览：同一主题的 light / dark 两格并排。 */
function ThemeModePreview({
  definition,
  mode,
  label,
}: {
  definition: ThemeDefinition;
  mode: "light" | "dark";
  label: string;
}) {
  const swatches = getThemeSwatches(definition, mode);
  return (
    <div
      className="flex-1 rounded-md border border-border p-2 transition-colors duration-300"
      style={{ backgroundColor: swatches.background, color: swatches.foreground }}
    >
      <div className="flex items-center justify-between">
        <span className="text-ui-2xs font-semibold uppercase tracking-wf-label opacity-70">
          {label}
        </span>
        <span
          className="size-2 rounded-full transition-colors duration-300"
          style={{ backgroundColor: swatches.brand }}
        />
      </div>
      <div
        className="mt-1.5 h-1.5 w-3/4 rounded-full transition-colors duration-300"
        style={{ backgroundColor: swatches.header }}
      />
      <div
        className="mt-1 h-1.5 w-1/2 rounded-full transition-colors duration-300"
        style={{ backgroundColor: swatches.surface }}
      />
    </div>
  );
}

function ThemeCard({
  definition,
  active,
  isCustom,
  useLabel,
  inUseLabel,
  exportLabel,
  deleteLabel,
  lightLabel,
  darkLabel,
  builtInLabel,
  customLabel,
  onUse,
  onExport,
  onDelete,
}: {
  definition: ThemeDefinition;
  active: boolean;
  isCustom: boolean;
  useLabel: string;
  inUseLabel: string;
  exportLabel: string;
  deleteLabel: string;
  lightLabel: string;
  darkLabel: string;
  builtInLabel: string;
  customLabel: string;
  onUse: () => void;
  onExport: () => void;
  onDelete: () => void;
}) {
  return (
    <div
      className={
        "flex flex-col gap-2 rounded-lg border bg-card p-3 transition-colors duration-200 " +
        (active ? "border-brand" : "border-border hover:border-border-hover")
      }
    >
      <div className="flex gap-1.5">
        <ThemeModePreview definition={definition} mode="light" label={lightLabel} />
        <ThemeModePreview definition={definition} mode="dark" label={darkLabel} />
      </div>
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-ui-base font-medium text-foreground">
          {definition.name}
        </span>
        <span className="rounded-sm bg-surface px-1.5 py-0.5 text-ui-2xs text-foreground-subtle">
          {isCustom ? customLabel : builtInLabel}
        </span>
      </div>
      {definition.description ? (
        <p className="line-clamp-2 text-ui-sm leading-5 text-foreground-subtle">
          {definition.description}
        </p>
      ) : null}
      <div className="mt-auto flex items-center gap-1.5 pt-1">
        <Button
          type="button"
          size="sm"
          variant={active ? "secondary" : "default"}
          className="h-7 flex-1 rounded-md"
          disabled={active}
          onClick={onUse}
        >
          {active ? <Check className="size-3.5" /> : null}
          {active ? inUseLabel : useLabel}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="ghost"
          className="h-7 rounded-md px-2"
          aria-label={exportLabel}
          title={exportLabel}
          onClick={onExport}
        >
          <Download className="size-3.5" />
        </Button>
        {isCustom ? (
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="h-7 rounded-md px-2 text-destructive hover:text-destructive"
            aria-label={deleteLabel}
            title={deleteLabel}
            onClick={onDelete}
          >
            <Trash2 className="size-3.5" />
          </Button>
        ) : null}
      </div>
    </div>
  );
}

/** 设置 → 外观 → 主题库：选择、导入、导出 JSON 主题。 */
export function ThemeStudioSection() {
  const { intl } = useZCodeIntl();
  const theme = useZCodeStore((state) => state.theme);
  const setTheme = useZCodeStore((state) => state.setTheme);
  const customThemes = useZCodeStore((state) => state.customThemes);
  const customThemeId = useZCodeStore((state) => state.customThemeId);
  const setActiveCustomTheme = useZCodeStore((state) => state.setActiveCustomTheme);
  const upsertCustomTheme = useZCodeStore((state) => state.upsertCustomTheme);
  const removeCustomTheme = useZCodeStore((state) => state.removeCustomTheme);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const allThemes = useMemo<ThemeDefinition[]>(
    () => [...BUILT_IN_THEMES, ...customThemes],
    [customThemes],
  );

  const handleUseTheme = (definition: ThemeDefinition) => {
    if (definition.id === DEFAULT_THEME_ID) {
      setTheme("light");
      setActiveCustomTheme(null);
      return;
    }
    if (definition.id === ZAI_MONO_THEME_ID) {
      setTheme(normalizeThemePreference(theme));
      setActiveCustomTheme(null);
      return;
    }
    setActiveCustomTheme(definition.id);
  };

  const handleImportFile = async (file: File) => {
    try {
      const definition = await readThemeFile(file);
      const prepared = prepareImportedTheme(definition, customThemes);
      upsertCustomTheme(prepared);
      toast(
        intl.formatMessage({ id: "settings.themeStudio.importSuccess" }, { name: prepared.name }),
      );
    } catch (error) {
      toast(
        intl.formatMessage(
          { id: "settings.themeStudio.importFailed" },
          { reason: error instanceof Error ? error.message : String(error) },
        ),
        { variant: "warning" },
      );
    }
  };

  return (
    <Card className="border border-border bg-card py-0 shadow-none">
      <CardContent className="space-y-3 px-4 py-4">
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div className="min-w-0">
            <h4 className="text-ui-base font-semibold text-foreground">
              {intl.formatMessage({ id: "settings.themeStudio.title" })}
            </h4>
            <p className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
              {intl.formatMessage({ id: "settings.themeStudio.description" })}
            </p>
          </div>
          <Button
            type="button"
            size="sm"
            variant="outline"
            className="h-8 rounded-md bg-background"
            onClick={() => fileInputRef.current?.click()}
          >
            <Upload className="size-3.5" />
            {intl.formatMessage({ id: "settings.themeStudio.import" })}
          </Button>
          <input
            ref={fileInputRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            onChange={(event) => {
              const file = event.currentTarget.files?.[0];
              event.currentTarget.value = "";
              if (file) {
                void handleImportFile(file);
              }
            }}
          />
        </div>
        <div className="grid gap-3 [grid-template-columns:repeat(auto-fill,minmax(15rem,1fr))]">
          {allThemes.map((definition) => (
            <ThemeCard
              key={definition.id}
              definition={definition}
              active={isThemeActive(definition, customThemeId, theme)}
              isCustom={definition.source === "custom"}
              useLabel={intl.formatMessage({ id: "settings.themeStudio.use" })}
              inUseLabel={intl.formatMessage({ id: "settings.themeStudio.inUse" })}
              exportLabel={intl.formatMessage({ id: "settings.themeStudio.export" })}
              deleteLabel={intl.formatMessage({ id: "settings.themeStudio.delete" })}
              lightLabel={intl.formatMessage({ id: "settings.themeStudio.lightMode" })}
              darkLabel={intl.formatMessage({ id: "settings.themeStudio.darkMode" })}
              builtInLabel={intl.formatMessage({ id: "settings.themeStudio.builtIn" })}
              customLabel={intl.formatMessage({ id: "settings.themeStudio.custom" })}
              onUse={() => handleUseTheme(definition)}
              onExport={() => downloadThemeJson(definition)}
              onDelete={() => removeCustomTheme(definition.id)}
            />
          ))}
        </div>
      </CardContent>
    </Card>
  );
}
