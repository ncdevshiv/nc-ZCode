import {
  cloneElement,
  isValidElement,
  useCallback,
  type ComponentProps,
  type ReactNode,
  type Ref,
} from "react";
import { Tooltip } from "antd";
import { cn } from "@/components/lib/utils.js";
import { isAppleKeyboardPlatform } from "@/lib/keyboardShortcuts.js";

interface ControlHintTooltipProps {
  children: ReactNode;
  title: ReactNode;
  description?: string;
  shortcut?: string;
  standalone?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  sideOffset?: number;
  /** 悬停触发延迟（毫秒）；对应旧 Radix TooltipProvider delayDuration，antd 内部按秒计。
   *  默认 0 与旧根 Provider 的零延迟配置一致，密集操作区（消息动作行）不引入手感回退。 */
  delayDurationMs?: number;
  className?: string;
  triggerClassName?: string;
  triggerRef?: Ref<HTMLElement>;
}

type TriggerChildProps = {
  className?: string;
  ref?: Ref<HTMLElement>;
};

const shortcutKbdBaseClassName =
  "rounded-md h-4 inline-flex items-center bg-tooltip-tag px-1.5 text-ui-xs font-medium text-tooltip-tag-foreground";

function setRef<T>(ref: Ref<T> | undefined, value: T | null) {
  if (!ref) {
    return;
  }
  if (typeof ref === "function") {
    ref(value);
    return;
  }
  ref.current = value;
}

// Radix side/align 组合到 antd 12 方位 placement；center 对应无方位后缀。
function resolveTooltipPlacement(
  side: NonNullable<ControlHintTooltipProps["side"]>,
  align: NonNullable<ControlHintTooltipProps["align"]>,
): ComponentProps<typeof Tooltip>["placement"] {
  if (side === "top") {
    return align === "start" ? "topLeft" : align === "end" ? "topRight" : "top";
  }
  if (side === "bottom") {
    return align === "start" ? "bottomLeft" : align === "end" ? "bottomRight" : "bottom";
  }
  if (side === "left") {
    return align === "start" ? "leftTop" : align === "end" ? "leftBottom" : "left";
  }
  return align === "start" ? "rightTop" : align === "end" ? "rightBottom" : "right";
}

export function ControlHintTooltip({
  children,
  title,
  description,
  shortcut,
  open,
  onOpenChange,
  side = "top",
  align = "center",
  delayDurationMs = 0,
  className,
  triggerClassName,
  triggerRef,
}: ControlHintTooltipProps) {
  const useAppleShortcutFont = isAppleKeyboardPlatform();
  const shortcutFontClassName = useAppleShortcutFont ? "tracking-normal" : "font-mono";
  const shortcutFontStyle = useAppleShortcutFont
    ? {
        fontFamily:
          '-apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", "Helvetica Neue", sans-serif',
      }
    : undefined;
  const isTriggerElement = isValidElement<TriggerChildProps>(children);
  const childRef = isTriggerElement ? children.props.ref : undefined;
  // 触发器 ref 必须稳定：每次 render 重建 callback ref 会触发 detach/attach
  // 状态更新循环（Radix asChild 时代修过的同类问题，antd clone 同样依赖 ref 稳定）。
  const composedTriggerRef = useCallback(
    (value: HTMLElement | null) => {
      setRef(childRef, value);
      setRef(triggerRef, value);
    },
    [childRef, triggerRef],
  );
  const trigger = isTriggerElement ? (
    cloneElement(children, {
      // 直接合到真实触发器，避免外层包裹节点破坏事件/ref 落点。
      className: cn("shrink-0", children.props.className, triggerClassName),
      ref: composedTriggerRef,
    })
  ) : (
    <span
      ref={triggerRef as Ref<HTMLSpanElement>}
      className={cn("inline-flex shrink-0", triggerClassName)}
    >
      {children}
    </span>
  );

  const content = description ? (
    <div className="flex w-full flex-col items-start gap-1.5 text-left">
      <div className="flex w-full items-start justify-between gap-3">
        <span className="text-ui-sm font-medium leading-4 text-tooltip-foreground">{title}</span>
        {shortcut ? (
          <kbd
            data-slot="kbd"
            className={cn(shortcutKbdBaseClassName, shortcutFontClassName, "shrink-0")}
            style={shortcutFontStyle}
          >
            {shortcut}
          </kbd>
        ) : null}
      </div>
      <span className="max-w-64 text-ui-sm/relaxed text-tooltip-foreground/80">{description}</span>
    </div>
  ) : (
    // 无描述的提示过去同时受 max-w-xs 和 nowrap 约束，长中英文文案会越界裁剪。
    // 短提示继续按内容宽度展示，超过视口安全宽度时允许自然换行；显式换行用于结构化提示。
    <span className="flex items-center gap-2 text-left">
      <span className="text-ui-sm font-medium whitespace-pre-line break-words text-tooltip-foreground">
        {title}
      </span>
      {shortcut ? (
        <kbd
          data-slot="kbd"
          className={cn(shortcutKbdBaseClassName, shortcutFontClassName, "shrink-0")}
          style={shortcutFontStyle}
        >
          {shortcut}
        </kbd>
      ) : null}
    </span>
  );

  return (
    <Tooltip
      title={content}
      placement={resolveTooltipPlacement(side, align)}
      open={open}
      onOpenChange={onOpenChange}
      mouseEnterDelay={delayDurationMs / 1000}
      // antd 默认气泡是纯色无边框；用主题变量对齐既有 tooltip 视觉（亮/暗主题均走 --color-tooltip）。
      color="var(--color-tooltip)"
      styles={{
        container: {
          border: "1px solid var(--color-border)",
          color: "var(--color-tooltip-foreground)",
        },
      }}
      // 旧实现的 max-w 约束迁移到气泡容器：antd container 宽度跟随内容，
      // 在 classNames.container 上限宽并保留调用方 className。
      classNames={{
        container: cn("max-w-[min(28rem,calc(100vw-1rem))]", description && "max-w-72", className),
      }}
    >
      {trigger}
    </Tooltip>
  );
}
