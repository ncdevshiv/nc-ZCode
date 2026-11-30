/* eslint-disable max-lines -- 工具展示 */
import {
  useCallback,
  useMemo,
  type KeyboardEvent as ReactKeyboardEvent,
  type RefObject,
} from "react";
import {
  TID_CHAT_MODE_SELECT_ITEM,
  TID_CHAT_MODE_SELECT_TRIGGER,
  TID_CHAT_THOUGHT_LEVEL_SELECT_ITEM,
  TID_CHAT_THOUGHT_LEVEL_SELECT_TRIGGER,
  testId,
  type ZCodeApiRetryStatus,
  type ZCodeConfigOption,
  type ZCodeConfigSelectValue,
  type ZCodeProvider,
} from "@zcode/shared";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";
import { Select } from "antd";
import {
  isCoarseTouchDevice,
  shouldRestoreChatInputFocusAfterPickerClose,
} from "@/lib/pickerFocus.js";
import { cn } from "@/components/lib/utils.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { logger } from "@/logger.js";
import {
  ChevronDownIcon,
  HandIcon,
  NotepadText,
  ShieldAlertIcon,
  ShieldCheckIcon,
  type LucideIcon,
} from "lucide-react";
import { ZCODE_MODE_OPTION_DESCRIPTION_IDS, ZCODE_MODE_OPTION_LABEL_IDS } from "./display-help.js";
import { RollingToolbarLabel } from "@/chat-input-toolbar/RollingToolbarLabel.js";

export {
  ChatContextUsage,
  getContextCompressionCommand,
  getRenderableTaskUsage,
} from "@/chat-input-toolbar/contextUsage.js";

// 旧 selectTriggerVariants 的 variant/size 词汇保留给调用方；antd Select 只认
// outlined/borderless/filled 与 small/middle/large，映射在 ConfigSelect 内完成。
type ConfigSelectTriggerVariant =
  | "input"
  | "default"
  | "outline"
  | "secondary"
  | "ghost"
  | "destructive";
type ConfigSelectTriggerSize = "xs" | "sm" | "default" | "lg";

function toAntdSelectVariant(
  variant: ConfigSelectTriggerVariant,
): "outlined" | "borderless" | "filled" {
  if (variant === "ghost") return "borderless";
  if (variant === "secondary") return "filled";
  // input/default/outline/destructive 在 antd 没有等价纯色变体，统一 outlined。
  return "outlined";
}

function toAntdSelectSize(size: ConfigSelectTriggerSize): "small" | "middle" {
  return size === "xs" || size === "sm" ? "small" : "middle";
}

/** Radix Select 在受控值与子项注册竞争时可能发出空值等未渲染值；直接上抛会把
 * 系统事件误当成用户选择（如 Automations 编辑页仅打开详情就被标记未保存修改）。
 * 用户只能点到已渲染的 option，值域外的选择回调一律丢弃。 */
function isConfigSelectValueInOptions(option: ZCodeConfigOption, value: string): boolean {
  return option.options?.some((entry) => String(entry.value) === value) ?? false;
}

function getConfigSelectTriggerTestId(option: ZCodeConfigOption): string | undefined {
  if (option.category === "thought_level") {
    return TID_CHAT_THOUGHT_LEVEL_SELECT_TRIGGER;
  }
  // 模式选择器 e2e 锚点（v4 switchCollaborationMode 链路断言用）。
  if (option.category === "mode") {
    return TID_CHAT_MODE_SELECT_TRIGGER;
  }

  return undefined;
}

function getConfigSelectItemTestId(
  option: ZCodeConfigOption,
  entry: ZCodeConfigSelectValue,
): string | undefined {
  if (option.category === "thought_level") {
    return testId(TID_CHAT_THOUGHT_LEVEL_SELECT_ITEM, entry.value);
  }
  if (option.category === "mode") {
    return testId(TID_CHAT_MODE_SELECT_ITEM, entry.value);
  }

  return undefined;
}

export function ChatApiRetryStatus({
  apiRetry,
  intl,
  locale,
}: {
  apiRetry: ZCodeApiRetryStatus | null;
  intl: ReturnType<typeof useZCodeIntl>["intl"];
  locale: string;
}) {
  const retryLabel = useMemo(() => {
    if (!apiRetry) {
      return null;
    }

    // 当前 ZCode Agent 只会推送某一刻的 retryDelayMs 快照，不会每秒递减。
    // 继续把这个值渲染成“X 秒后继续”会给用户造成倒计时在卡住的错觉。
    // 这里先收敛成稳定的重试状态文案，只展示第几次重试。
    const formatter = new Intl.NumberFormat(locale);
    return intl.formatMessage(
      { id: "chat.apiRetryStatus" },
      {
        attempt: formatter.format(apiRetry.attempt),
        maxRetries: formatter.format(apiRetry.maxRetries),
      },
    );
  }, [apiRetry, intl, locale]);

  if (!apiRetry || !retryLabel) {
    return null;
  }

  const retryTitle =
    apiRetry.errorStatus == null ? retryLabel : `${retryLabel} · HTTP ${apiRetry.errorStatus}`;

  return (
    <span
      className="inline-flex h-7 items-center whitespace-nowrap px-1 text-ui-base"
      title={retryTitle}
    >
      {/* Retry 需要保留 ToolCall/Thinking 的字号、扫光节奏和低透明度移动低谷，
      但作为次级运行状态不应使用同等的纯黑/纯白峰值；这里只将峰值降到 secondary 文本色。 */}
      <span className="animated-gradient-text animated-gradient-text-subtle font-medium">
        {retryLabel}
      </span>
    </span>
  );
}

export function getModeOptionDisplayLabel(
  intl: ReturnType<typeof useZCodeIntl>["intl"],
  provider: ZCodeProvider | undefined,
  entry: Pick<ZCodeConfigSelectValue, "name" | "value">,
): string {
  const labelMessageId = getModeOptionLabelMessageId(provider, entry);
  if (!labelMessageId) {
    return entry.name;
  }

  return intl.formatMessage({ id: labelMessageId });
}

function getModeOptionLabelMessageId(
  provider: ZCodeProvider | undefined,
  entry: Pick<ZCodeConfigSelectValue, "value">,
): string | null {
  if (!provider) {
    return null;
  }

  return ZCODE_MODE_OPTION_LABEL_IDS[provider]?.[entry.value] ?? null;
}

export function getModeOptionDescriptionMessageId(
  provider: ZCodeProvider | undefined,
  entry: Pick<ZCodeConfigSelectValue, "value">,
): string | null {
  if (!provider) {
    return null;
  }

  return ZCODE_MODE_OPTION_DESCRIPTION_IDS[provider]?.[entry.value] ?? null;
}

export function getConfigOptionEntryLabel(
  intl: ReturnType<typeof useZCodeIntl>["intl"],
  provider: ZCodeProvider | undefined,
  option: ZCodeConfigOption,
  entry: ZCodeConfigSelectValue,
): string {
  if (option.category === "mode") {
    return getModeOptionDisplayLabel(intl, provider, entry);
  }

  return entry.name;
}

function getConfigOptionEntryDescription(
  intl: ReturnType<typeof useZCodeIntl>["intl"],
  provider: ZCodeProvider | undefined,
  option: ZCodeConfigOption,
  entry: ZCodeConfigSelectValue,
): string | undefined {
  if (option.category !== "mode") {
    return entry.description;
  }

  const descriptionMessageId = getModeOptionDescriptionMessageId(provider, entry);
  if (descriptionMessageId) {
    return intl.formatMessage({ id: descriptionMessageId });
  }

  return entry.description;
}

function isHighPermissionModeValue(value: unknown): boolean {
  return value === "yolo";
}

export function resolveModeOptionIcon(value: unknown): LucideIcon {
  if (isHighPermissionModeValue(value)) {
    return ShieldAlertIcon;
  }

  // build 对应常规确认模式，使用确认图标。
  if (typeof value === "string" && value.toLocaleLowerCase() === "build") return HandIcon;
  if (typeof value === "string" && value.toLocaleLowerCase() === "plan") return NotepadText;

  if (typeof value === "string" && /^(auto|agent|autoEdit|edit)$/i.test(value)) {
    return ShieldCheckIcon;
  }

  return HandIcon;
}

export function ConfigSelect({
  option,
  onValueChange,
  open,
  onOpenChange,
  disabled,
  tooltipTitle,
  shortcutLabel,
  triggerRef,
  triggerClassName,
  indicatorClassName,
  triggerVariant = "ghost",
  triggerSize = "lg",
  leadingIcon: LeadingIcon,
  labelVisibilityClassName = "hidden @xl/composer:inline-flex",
  provider,
  restoreFocusSelector = '[data-testid="chat-input"]',
}: {
  option: ZCodeConfigOption;
  onValueChange: (value: string) => void;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  disabled?: boolean;
  tooltipTitle: string;
  shortcutLabel?: string;
  triggerRef?: RefObject<HTMLSpanElement | null>;
  triggerClassName?: string;
  indicatorClassName?: string;
  triggerVariant?: ConfigSelectTriggerVariant;
  triggerSize?: ConfigSelectTriggerSize;
  leadingIcon?: LucideIcon;
  labelVisibilityClassName?: string;
  provider?: ZCodeProvider;
  restoreFocusSelector?: string | null;
}) {
  const { intl } = useZCodeIntl();

  // 注意：handleContentKeyDown 必须在 early return 之前调用。
  // 之前 `if (option.type !== "select" ...) return null` 写在 useCallback 之前，
  // 当 option 在 select/非 select 之间切换（或 options 数组从空变非空）时，
  // 本组件这次渲染执行的 hook 数量和上次不一致，React 会抛
  // "Rendered fewer hooks than expected" 导致工具栏区域崩溃。
  // 修复方式：early return 下移到所有 hook 之后，保证 hook 调用顺序稳定。
  const handleContentKeyDown = useCallback((event: ReactKeyboardEvent<HTMLElement>) => {
    if (event.key !== "Tab") {
      return;
    }

    // antd Select 焦点常驻 selector（combobox 模式），aria-activedescendant 直接给出
    // 高亮 option 的 DOM id；依次回退到已选中项与第一个可选项，等价旧 Radix
    // highlighted → checked → first 的查找链。弹层关闭时这些属性不存在，
    // 直接放行让 Tab 走原生焦点移动。
    const input = event.currentTarget.querySelector<HTMLElement>("[aria-activedescendant]");
    const activeDescendantId = input?.getAttribute("aria-activedescendant");
    const listId = input?.getAttribute("aria-controls");
    const list = listId ? document.getElementById(listId) : null;
    const target =
      (activeDescendantId ? document.getElementById(activeDescendantId) : null) ??
      list?.querySelector<HTMLElement>('[aria-selected="true"]') ??
      list?.querySelector<HTMLElement>('[role="option"]');

    if (!target) {
      return;
    }

    event.preventDefault();
    target.click();
  }, []);

  // early return 必须在所有 hook 之后（见上方注释说明的崩溃原因）
  if (option.type !== "select" || !option.options?.length) {
    return null;
  }

  const shouldUseToolbarFloatingSelect =
    option.category === "mode" || option.category === "thought_level";
  const shouldShowHighPermissionModeIcon =
    option.category === "mode" && isHighPermissionModeValue(option.currentValue);
  const ResolvedLeadingIcon =
    option.category === "mode" ? resolveModeOptionIcon(option.currentValue) : LeadingIcon;
  const resolvedTriggerClassName = cn(
    triggerClassName,
    shouldShowHighPermissionModeIcon &&
      // 高权限模式需要在工具栏中持续保持 warning 文字颜色，避免用户忽略当前风险级别。
      // 图标只负责替换为 shield-alert，颜色状态仍由 trigger 统一承载，保证 hover/展开态不闪回默认色。
      "text-warning hover:text-warning aria-expanded:text-warning",
  );
  const resolvedLeadingIconClassName = cn(
    "pointer-events-none size-4 text-current",
    shouldShowHighPermissionModeIcon && "text-warning",
  );

  // 旧实现：mode/thought_level 浮动菜单统一 popper 向上展开（4px 间距），mode 固定 w-64。
  // antd Select 恒为 popper 模式；placement="topLeft" 对应 side=top align=start，
  // mode 的固定宽度经 popupClassName + popupMatchSelectWidth=false 复刻。
  const selectPlacement = shouldUseToolbarFloatingSelect ? ("topLeft" as const) : undefined;
  const selectPopupMatchWidth = option.category !== "mode";
  // 选项数组提前取出：optionRender 闭包内 TS 不保留 optional narrowing。
  const selectOptions = option.options;
  const triggerTestId = getConfigSelectTriggerTestId(option);
  const currentEntry = option.options.find((entry) => entry.value === option.currentValue);
  const currentValueLabel = currentEntry
    ? getConfigOptionEntryLabel(intl, provider, option, currentEntry)
    : String(option.currentValue ?? "");
  const thoughtLevelTextClassName =
    option.category === "thought_level" ? "first-letter:uppercase" : undefined;

  const handleOpenChange = (nextOpen: boolean) => {
    onOpenChange?.(nextOpen);
    // 等价旧 SelectContent onCloseAutoFocus：关闭后焦点回到触发器；
    // 桌面端恢复到目标输入框（rc-select 默认不主动归还焦点）。
    // 无 restoreFocusSelector 时保持 antd 默认，触屏不打断当前焦点。
    if (
      !nextOpen &&
      restoreFocusSelector &&
      shouldRestoreChatInputFocusAfterPickerClose({
        isCoarseTouchDevice: isCoarseTouchDevice(),
      })
    ) {
      const input = document.querySelector<HTMLElement>(restoreFocusSelector);
      logger.debug("[ConfigSelect] picker focus handoff", {
        category: option.category,
        restoreFocusSelector,
        targetFound: Boolean(input),
      });
      input?.focus();
    }
  };

  return (
    <ControlHintTooltip title={tooltipTitle} shortcut={shortcutLabel} triggerRef={triggerRef}>
      {/* antd Select 的 ref 是命令式句柄而非 DOM 节点，Tooltip cloneElement
          需要真实元素做锚点与 triggerRef 落点，故包一层 span。 */}
      <span className="inline-flex shrink-0">
        <Select
          open={open}
          onOpenChange={handleOpenChange}
          value={String(option.currentValue)}
          onChange={(value) => {
            // 见 isConfigSelectValueInOptions：值域外的回调来自内部竞争，不是用户选择。
            if (!isConfigSelectValueInOptions(option, value)) {
              logger.warn("[ConfigSelect] 忽略值域外的选择回调", {
                category: option.category,
                value,
              });
              return;
            }
            onValueChange(value);
          }}
          disabled={disabled}
          variant={toAntdSelectVariant(triggerVariant)}
          size={toAntdSelectSize(triggerSize)}
          suffixIcon={
            <ChevronDownIcon
              className={cn(
                "pointer-events-none size-3.5 text-foreground-subtle",
                indicatorClassName,
              )}
            />
          }
          className={resolvedTriggerClassName}
          aria-label={tooltipTitle}
          data-testid={triggerTestId}
          onKeyDown={handleContentKeyDown}
          placement={selectPlacement}
          popupMatchSelectWidth={selectPopupMatchWidth}
          // mode 两行选项需要可变行高；选项都很少，统一关闭虚拟列表。
          virtual={false}
          classNames={option.category === "mode" ? { popup: { root: "w-64" } } : undefined}
          options={selectOptions.map((entry) => ({
            value: entry.value,
            label: getConfigOptionEntryLabel(intl, provider, option, entry),
          }))}
          labelRender={() => (
            <span className="inline-flex min-w-0 items-center gap-1.5">
              {ResolvedLeadingIcon ? (
                <ResolvedLeadingIcon className={resolvedLeadingIconClassName} />
              ) : null}
              <span className={labelVisibilityClassName}>
                {/* mode 菜单项是“图标 + 标题 + 描述”的复合内容；
                    触发器只回填标题，描述不进按钮。 */}
                {option.category === "mode" ? (
                  <RollingToolbarLabel label={currentValueLabel} />
                ) : (
                  <span className={thoughtLevelTextClassName}>{currentValueLabel}</span>
                )}
              </span>
            </span>
          )}
          optionRender={(opt) => {
            const entry = selectOptions.find((item) => item.value === String(opt.value));
            const itemTestId = entry ? getConfigSelectItemTestId(option, entry) : undefined;
            if (option.category === "mode" && entry) {
              const ModeIcon = resolveModeOptionIcon(entry.value);
              const optionLabel = getConfigOptionEntryLabel(intl, provider, option, entry);
              const optionDescription = getConfigOptionEntryDescription(
                intl,
                provider,
                option,
                entry,
              );
              return (
                <div className="flex min-w-0 items-start gap-3 py-1" data-testid={itemTestId}>
                  <ModeIcon className="mt-0.5 size-4.5 shrink-0 text-foreground" />
                  <span className="flex min-w-0 flex-col gap-0.5">
                    <span className="truncate text-ui-base/relaxed text-foreground">
                      {optionLabel}
                    </span>
                    {optionDescription?.trim() ? (
                      <span className="line-clamp-2 text-ui-sm/relaxed text-foreground-subtle whitespace-nowrap">
                        {optionDescription}
                      </span>
                    ) : null}
                  </span>
                </div>
              );
            }
            return (
              <span className={thoughtLevelTextClassName} data-testid={itemTestId}>
                {opt.label}
              </span>
            );
          }}
        />
      </span>
    </ControlHintTooltip>
  );
}
