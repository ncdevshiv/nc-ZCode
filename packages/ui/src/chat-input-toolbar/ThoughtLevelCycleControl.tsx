import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import {
  TID_CHAT_THOUGHT_LEVEL_SELECT_ITEM,
  TID_CHAT_THOUGHT_LEVEL_SELECT_TRIGGER,
  testId,
  type ZCodeConfigOption,
  type ZCodeProvider,
} from "@zcode/shared";
import { BrainIcon, ChevronDownIcon } from "lucide-react";
import { Select } from "antd";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";
import { cn } from "@/components/lib/utils.js";
import { Button } from "@/components/ui/button.js";
import type { useZCodeIntl } from "@/i18n/IntlProvider.js";
import {
  isCoarseTouchDevice,
  shouldRestoreChatInputFocusAfterPickerClose,
} from "@/lib/pickerFocus.js";
import {
  getThoughtLevelLabel,
  isNoThoughtLevel,
} from "@/chat-input-toolbar/thoughtLevelOptions.js";
import { RollingToolbarLabel } from "@/chat-input-toolbar/RollingToolbarLabel.js";

type ThoughtLevelInteractionMode = "select" | "cycle";

export function ThoughtLevelCycleControl({
  disabled,
  disabledReason,
  interactionMode = "select",
  indicatorClassName,
  intl,
  labelVisibilityClassName = "hidden @xl/composer:inline-flex",
  option,
  provider,
  showInvalidCurrentValue = false,
  restoreFocusSelector = '[data-testid="chat-input"]',
  shortcutLabel,
  triggerClassName,
  triggerRef,
  open,
  onOpenChange,
  onCurrentValueCommit,
  onValueChange,
}: {
  disabled?: boolean;
  disabledReason?: string;
  interactionMode?: ThoughtLevelInteractionMode;
  indicatorClassName?: string;
  intl: ReturnType<typeof useZCodeIntl>["intl"];
  labelVisibilityClassName?: string;
  option: ZCodeConfigOption;
  provider?: ZCodeProvider;
  showInvalidCurrentValue?: boolean;
  restoreFocusSelector?: string | null;
  shortcutLabel?: string;
  triggerClassName?: string;
  triggerRef: RefObject<HTMLSpanElement | null>;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  onCurrentValueCommit?: (value: string) => void;
  onValueChange: (value: string) => void;
}) {
  const labelRef = useRef<HTMLSpanElement | null>(null);
  const pendingCurrentValueCommitRef = useRef<string | null>(null);
  const [inlineLabelVisible, setInlineLabelVisible] = useState(true);

  const updateInlineLabelVisible = useCallback((element: HTMLSpanElement | null) => {
    if (!element) {
      return;
    }
    const style = window.getComputedStyle(element);
    const visible =
      style.display !== "none" &&
      style.visibility !== "hidden" &&
      element.getClientRects().length > 0;
    setInlineLabelVisible(visible);
  }, []);

  // RAF-based debounce to coalesce resize events
  let rafId: number | null = null;
  const debouncedUpdateInlineLabelVisible = () => {
    if (rafId !== null) return;
    rafId = requestAnimationFrame(() => {
      rafId = null;
      updateInlineLabelVisible(labelRef.current);
    });
  };

  const entries = option.type === "select" ? (option.options ?? []) : [];

  const selectedEntryIndex = entries.findIndex((entry) => entry.value === option.currentValue);
  const currentValueIsValid = selectedEntryIndex >= 0;
  const shouldShowInvalidCurrentValue =
    showInvalidCurrentValue &&
    !currentValueIsValid &&
    Boolean(String(option.currentValue ?? "").trim());
  const currentIndex = Math.max(0, selectedEntryIndex);
  const currentEntry = entries[currentIndex] ?? entries[0];
  const isFixedThoughtLevel = entries.length === 1 && currentValueIsValid;

  const currentLabel = shouldShowInvalidCurrentValue
    ? String(option.currentValue)
    : currentValueIsValid && currentEntry
      ? getThoughtLevelLabel(intl, provider, option, currentEntry)
      : intl.formatMessage({ id: "chat.toolbar.thoughtLevel.placeholder" });
  const tooltipTitle = intl.formatMessage({
    id: "chat.toolbar.thoughtLevel.tooltip",
  });
  const effectiveTooltipTitle =
    disabledReason ?? (inlineLabelVisible ? tooltipTitle : currentLabel);

  useEffect(() => {
    const labelElement = labelRef.current;
    if (!labelElement) {
      return;
    }

    updateInlineLabelVisible(labelElement);

    const observer =
      typeof ResizeObserver === "undefined"
        ? null
        : new ResizeObserver(() => {
            debouncedUpdateInlineLabelVisible();
          });
    observer?.observe(labelElement);
    if (labelElement.parentElement) {
      observer?.observe(labelElement.parentElement);
    }
    window.addEventListener("resize", debouncedUpdateInlineLabelVisible);

    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", debouncedUpdateInlineLabelVisible);
      if (rafId !== null) cancelAnimationFrame(rafId);
    };
  }, [currentLabel, labelVisibilityClassName]);

  // 配置顺序不再经过名称排序，关闭项可能位于任意位置；只计算当前项之前的非关闭项。
  // 未选／失效及关闭值始终为零进度，不能把缺失选择投影成首档。
  const thinkingEntries = entries.filter((entry) => !isNoThoughtLevel(entry));
  const activeDotCount =
    !currentValueIsValid || !currentEntry || isNoThoughtLevel(currentEntry)
      ? 0
      : thinkingEntries.indexOf(currentEntry) + 1;
  const dotCount = Math.max(1, thinkingEntries.length);
  const progressPercent = (activeDotCount / dotCount) * 100;

  if (option.type !== "select" || entries.length === 0 || !currentEntry) {
    return null;
  }

  const handleClick = () => {
    const nextIndex = !currentValueIsValid ? 0 : (currentIndex + 1) % entries.length;
    const nextEntry = entries[nextIndex];
    if (!nextEntry) {
      return;
    }
    onValueChange(nextEntry.value);
  };

  const handleSelectOpenChange = (nextOpen: boolean) => {
    if (nextOpen) {
      pendingCurrentValueCommitRef.current = null;
    } else {
      const committedValue = pendingCurrentValueCommitRef.current;
      pendingCurrentValueCommitRef.current = null;
      if (committedValue) {
        onCurrentValueCommit?.(committedValue);
      }
      // 等价旧 SelectContent onCloseAutoFocus：关闭后焦点回到触发器；
      // 桌面端直接恢复到聊天输入框（rc-select 默认不主动归还焦点）。
      // 无 restoreFocusSelector 时保持 antd 默认，触屏不打断当前焦点。
      if (
        restoreFocusSelector &&
        shouldRestoreChatInputFocusAfterPickerClose({
          isCoarseTouchDevice: isCoarseTouchDevice(),
        })
      ) {
        const input = document.querySelector<HTMLElement>(restoreFocusSelector);
        input?.focus();
      }
    }
    onOpenChange?.(nextOpen);
  };

  const triggerContent = (
    <>
      <BrainIcon
        className={cn(
          "pointer-events-none size-4 text-current",
          // "inline-flex @lg/composer:hidden",
        )}
      />
      <span
        className={cn(
          "relative w-1 self-stretch overflow-hidden rounded-full bg-current/10",
          "hidden @sm/composer:inline-flex @xl/composer:hidden",
        )}
        aria-hidden="true"
      >
        <span
          className={cn(
            "absolute bottom-0 left-0 w-full rounded-full bg-success transition-[height] duration-300 ease-[cubic-bezier(0.34,1.56,0.64,1)]",
            progressPercent > 0 ? "min-h-1" : undefined,
          )}
          style={{ height: `${progressPercent}%` }}
        />
      </span>
      <span ref={labelRef} className={cn("min-w-0 whitespace-nowrap", labelVisibilityClassName)}>
        <RollingToolbarLabel label={currentLabel} />
      </span>
    </>
  );

  if (isFixedThoughtLevel) {
    return (
      <ControlHintTooltip title={effectiveTooltipTitle} triggerRef={triggerRef}>
        <span
          className={cn(
            "inline-flex h-7 items-center gap-1 rounded-lg px-1.5 py-1.5 text-ui-base text-foreground",
            triggerClassName,
          )}
          aria-label={currentLabel}
          data-thought-level-fixed="true"
          data-testid={TID_CHAT_THOUGHT_LEVEL_SELECT_TRIGGER}
        >
          {/* 单档模型（如 Kimi K3）没有可切换状态，不能继续渲染带箭头的 Select。*/}
          {triggerContent}
        </span>
      </ControlHintTooltip>
    );
  }

  if (interactionMode === "select") {
    return (
      <ControlHintTooltip
        title={effectiveTooltipTitle}
        shortcut={shortcutLabel}
        triggerRef={triggerRef}
      >
        {/* antd Select 的 ref 是命令式句柄而非 DOM 节点，Tooltip/cloneElement
            需要真实元素做锚点与 triggerRef 落点，故包一层 span。 */}
        <span className="inline-flex shrink-0">
          <Select
            open={open}
            onOpenChange={handleSelectOpenChange}
            value={String(option.currentValue)}
            onChange={(value) => {
              // antd 对未渲染值同样可能回调；只接受已渲染 entries 中的值。
              if (!entries.some((entry) => entry.value === value)) {
                return;
              }
              onValueChange(value);
            }}
            onSelect={(next) => {
              // antd onSelect 对同值重选也会触发（onChange 不会），覆盖鼠标与键盘；
              // 等价旧 SelectItem 上的 armCurrentValueCommit 交互——重选当前值视为显式确认。
              if (String(next) === String(option.currentValue)) {
                pendingCurrentValueCommitRef.current = String(next);
              }
            }}
            disabled={disabled}
            variant="borderless"
            size="middle"
            suffixIcon={
              <ChevronDownIcon
                className={cn(
                  "pointer-events-none size-3.5 text-foreground-subtle",
                  indicatorClassName,
                )}
              />
            }
            className={cn("gap-1 rounded-lg text-ui-base", triggerClassName)}
            aria-label={currentLabel}
            data-chat-toolbar-popover-trigger="true"
            data-testid={TID_CHAT_THOUGHT_LEVEL_SELECT_TRIGGER}
            // 旧实现 popper 触发器宽度 + 顶部左对齐展开。
            placement="topLeft"
            options={entries.map((entry) => ({
              value: entry.value,
              label: getThoughtLevelLabel(intl, provider, option, entry),
            }))}
            labelRender={() => (
              <span className="inline-flex h-full min-w-0 items-center gap-1">
                {triggerContent}
              </span>
            )}
            optionRender={(opt) => (
              <span
                className="first-letter:uppercase"
                data-testid={testId(TID_CHAT_THOUGHT_LEVEL_SELECT_ITEM, String(opt.value))}
              >
                {opt.label}
              </span>
            )}
          />
        </span>
      </ControlHintTooltip>
    );
  }

  return (
    <ControlHintTooltip
      title={effectiveTooltipTitle}
      shortcut={shortcutLabel}
      triggerRef={triggerRef}
    >
      <Button
        type="button"
        variant="ghost"
        size="default"
        disabled={disabled}
        data-chat-toolbar-popover-trigger="true"
        data-testid={TID_CHAT_THOUGHT_LEVEL_SELECT_TRIGGER}
        className={cn("gap-1 rounded-lg px-1.5 py-1.5 text-ui-base", triggerClassName)}
        aria-label={currentLabel}
        onClick={handleClick}
      >
        {triggerContent}
      </Button>
    </ControlHintTooltip>
  );
}
