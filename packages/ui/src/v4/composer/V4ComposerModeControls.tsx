import { memo, useCallback, useMemo } from "react";
import { LightbulbIcon, XIcon, ChevronDownIcon } from "lucide-react";
import {
  TID_CHAT_MODE_SELECT_TRIGGER,
  TID_CHAT_MODE_SELECT_ITEM,
  TID_V4_COMPOSER_INPUT,
  ZCODE_AGENT_PROVIDER,
  getZCodeAgentAvailableModes,
  testId,
  type ZCodeConfigOption,
} from "@zcode/shared";
import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import { Button } from "@/components/ui/button.js";
import { cn } from "@/components/lib/utils.js";
import {
  getModeOptionDisplayLabel,
  getModeOptionDescriptionMessageId,
  resolveModeOptionIcon,
} from "@/chat-input-toolbar/display.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { isCoarseTouchDevice } from "@/lib/pickerFocus.js";
import { useShortcutCommandLabel } from "@/shortcuts/useShortcutBindings.js";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";
import {
  getNextConfigSelectValue,
  useToolbarShortcutBindings,
} from "@/v4/composer/toolbarShortcuts.js";
import type { V4ComposerToolbarProps } from "@/v4/composer/V4ComposerToolbar.js";

function noop(): void {}

/** Plan 是独立勾选项，三种权限仍为单选；只编辑草稿，不向 Runtime 发切换命令。 */
function V4ComposerModeSwitchImpl({
  provider,
  draftConfig,
  disabled,
  activeConfigPicker,
  onConfigPickerOpenChange,
  onSwitchMode,
}: Pick<
  V4ComposerToolbarProps,
  | "workspacePath"
  | "workspaceIdentity"
  | "provider"
  | "draftConfig"
  | "disabled"
  | "activeConfigPicker"
  | "onConfigPickerOpenChange"
  | "onSwitchMode"
>) {
  const { intl } = useZCodeIntl();
  const displayProvider = provider ?? ZCODE_AGENT_PROVIDER;
  const modeShortcutLabel = useShortcutCommandLabel("cycleSessionMode");
  const modes = getZCodeAgentAvailableModes();
  const permissions = modes.filter((mode) => mode.id !== "plan");
  const selected = permissions.find((mode) => mode.id === draftConfig?.mode);
  const label = (mode: (typeof modes)[number]) =>
    getModeOptionDisplayLabel(intl, displayProvider, { value: mode.id, name: mode.name });
  const plan = modes.find((mode) => mode.id === "plan")!;
  const planLabel = label(plan);
  // Plan 拆成独立勾选项后仍需保留原菜单说明，复用相同的国际化映射。
  const planDescriptionId = getModeOptionDescriptionMessageId(displayProvider, { value: plan.id });
  const modeOption = useMemo<ZCodeConfigOption>(
    () => ({
      id: "mode",
      name: "Mode",
      category: "mode",
      type: "select",
      currentValue: draftConfig?.mode ?? "build",
      options: getZCodeAgentAvailableModes()
        .filter((mode) => mode.id !== "plan")
        .map((mode) => ({ value: mode.id, name: mode.name })),
    }),
    [draftConfig?.mode],
  );
  const cycle = useCallback(() => {
    const next = getNextConfigSelectValue(modeOption);
    if (next) onSwitchMode(next);
  }, [modeOption, onSwitchMode]);
  useToolbarShortcutBindings({
    hasAnyOption: Boolean(selected),
    toolbarDisabled: disabled,
    modelMenuDisabled: true,
    modeOption,
    onCycleSessionMode: cycle,
    onOpenModelMenu: noop,
    onCycleThoughtLevel: noop,
  });
  if (!selected) return null;
  const Icon = resolveModeOptionIcon(selected.id);
  const twoLineLabel = (title: string, descriptionId: string | null | undefined) => (
    <span className="flex min-w-0 flex-col gap-0.5">
      <span>{title}</span>
      {descriptionId ? (
        <span className="text-ui-sm text-foreground-subtle">
          {intl.formatMessage({ id: descriptionId })}
        </span>
      ) : null}
    </span>
  );
  const modeMenuItems: MenuProps["items"] = [
    {
      key: "plan",
      icon: <LightbulbIcon className="mt-0.5 size-4.5 shrink-0" />,
      label: twoLineLabel(planLabel, planDescriptionId),
      "data-testid": testId(TID_CHAT_MODE_SELECT_ITEM, "plan"),
    },
    { type: "divider" },
    ...permissions.map((mode) => {
      const ModeIcon = resolveModeOptionIcon(mode.id);
      const descriptionId = getModeOptionDescriptionMessageId(displayProvider, {
        value: mode.id,
      });
      return {
        key: mode.id,
        icon: <ModeIcon className="mt-0.5 size-4.5 shrink-0" />,
        label: twoLineLabel(label(mode), descriptionId),
        "data-testid": testId(TID_CHAT_MODE_SELECT_ITEM, mode.id),
      };
    }),
  ];
  return (
    <div className="flex min-w-0 items-center gap-1">
      <Dropdown
        trigger={["click"]}
        // 原 side="top" + align="start" → antd 左上弹出。
        placement="topLeft"
        open={activeConfigPicker === "mode"}
        onOpenChange={(open) => {
          onConfigPickerOpenChange("mode", open);
          // 原 onCloseAutoFocus preventDefault + 手动聚焦输入框：antd 关闭后同样改聚焦到 composer。
          if (!open && !isCoarseTouchDevice()) {
            requestAnimationFrame(() => {
              document
                .querySelector<HTMLElement>(`[data-testid="${TID_V4_COMPOSER_INPUT}"]`)
                ?.focus();
            });
          }
        }}
        classNames={{ root: "w-64" }}
        // 原 CheckboxItem/RadioItem 均未 preventDefault：选中即关。antd 单选 selectable 同样点击即关，
        // plan 勾选态与当前 mode 一起进入 selectedKeys 受控表达。
        menu={{
          selectable: true,
          selectedKeys: [selected.id, ...(draftConfig?.planEnabled ? ["plan"] : [])],
          items: modeMenuItems,
          onClick: ({ key }) => {
            const keyString = String(key);
            if (keyString === "plan") {
              onSwitchMode(draftConfig?.planEnabled ? "plan-off" : "plan");
            } else {
              onSwitchMode(keyString);
            }
          },
        }}
      >
        {/* ControlHintTooltip 不转发 ref/触发器属性，用 inline-flex span 承接 Dropdown 触发器。 */}
        <span className="inline-flex">
          <ControlHintTooltip
            title={intl.formatMessage({ id: "chat.toolbar.mode.label" })}
            shortcut={modeShortcutLabel}
            open={activeConfigPicker === "mode" ? false : undefined}
          >
            <Button
              variant="ghost"
              size="sm"
              disabled={disabled}
              data-testid={TID_CHAT_MODE_SELECT_TRIGGER}
              data-composer-collapse-priority="0"
              aria-label={intl.formatMessage({ id: "chat.toolbar.mode.label" })}
              className={cn(
                "group/mode size-7 gap-1 rounded-lg p-0 text-ui-base @xl/composer:w-auto @xl/composer:px-2 data-[composer-compact=true]:w-7 data-[composer-compact=true]:px-0",
                selected.id === "yolo" && "text-warning hover:text-warning",
              )}
            >
              <Icon className="size-4" />
              <span className="hidden @xl/composer:inline group-data-[composer-compact=true]/mode:hidden">
                {label(selected)}
              </span>
              <ChevronDownIcon className="hidden size-3.5 @xl/composer:block group-data-[composer-compact=true]/mode:hidden" />
            </Button>
          </ControlHintTooltip>
        </span>
      </Dropdown>
      {draftConfig?.planEnabled && (
        <span data-testid="v4-composer-plan-marker" className="flex items-center gap-1">
          <span
            role="separator"
            aria-orientation="vertical"
            className="h-3 w-px shrink-0 bg-border"
          />
          <ControlHintTooltip title={intl.formatMessage({ id: "chat.plan.removeMarker" })}>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={disabled}
              data-composer-collapse-priority="2"
              onClick={() => onSwitchMode("plan-off")}
              aria-label={intl.formatMessage({ id: "chat.plan.removeMarker" })}
              className="group/plan size-7 gap-1 rounded-lg p-0 text-ui-base @xl/composer:w-auto @xl/composer:px-2 text-foreground-subtle hover:text-foreground-subtle data-[composer-compact=true]:w-7 data-[composer-compact=true]:px-0"
            >
              <LightbulbIcon className="size-4 group-hover/plan:hidden group-focus-visible/plan:hidden" />
              <XIcon className="hidden size-4 group-hover/plan:block group-focus-visible/plan:block" />
              <span className="hidden @xl/composer:inline group-data-[composer-compact=true]/plan:hidden">
                {intl.formatMessage({ id: "mode.plan" })}
              </span>
            </Button>
          </ControlHintTooltip>
        </span>
      )}
    </div>
  );
}
export const V4ComposerModeSwitch = memo(V4ComposerModeSwitchImpl);
