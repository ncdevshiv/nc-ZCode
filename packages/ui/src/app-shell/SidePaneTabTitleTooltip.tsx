import { useEffect, useState, type ReactNode } from "react";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";

const SIDE_PANE_TAB_TOOLTIP_DELAY_MS = 1_500;

export function SidePaneTabTitleTooltip({
  children,
  isDragging,
  title,
}: {
  children: ReactNode;
  isDragging: boolean;
  title: string;
}) {
  const [isOpen, setIsOpen] = useState(false);

  useEffect(() => {
    if (isDragging) {
      // 拖拽开始后清掉已打开状态，避免拖拽结束时在旧 tab 上恢复 tooltip。
      setIsOpen(false);
    }
  }, [isDragging]);

  return (
    <ControlHintTooltip
      title={title}
      side="bottom"
      // 旧 Radix TooltipProvider delayDuration=1500 迁移到 antd mouseEnterDelay：
      // tab 条扫过时不闪提示，停留 1.5s 才展开。
      delayDurationMs={SIDE_PANE_TAB_TOOLTIP_DELAY_MS}
      // ControlHintTooltip 默认给普通按钮加 shrink-0；side tab 必须保留等宽收缩能力。
      triggerClassName="shrink"
      open={isOpen && !isDragging}
      onOpenChange={(open) => setIsOpen(isDragging ? false : open)}
    >
      {children}
    </ControlHintTooltip>
  );
}
