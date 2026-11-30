/**
 * UI 交互埋点（ghost-confirm 排查）：把「用户到底点了哪个按钮/图标、何时点的、
 * 指针按下→click 触发用了多久」记进 window 上的有界环形缓冲。
 *
 * 为什么不用 React onClick 里埋：要的是「点没点到、点到的是不是 confirm 按钮、
 * 指针按下那一刻的时间戳」这条底层事实——React handler 没触发时（事件被拦截、
 * 元素被遮挡、pointer-events:none）onClick 一行都不会留痕。所以在 document 上用
 * capture 阶段监听 pointerdown/pointerup/click/keydown，先于 React 拿到原生事件。
 *
 * 性能：只挂 3 个 capture 监听器（非每个组件一个），handler 内只做标签名/属性/
 * performance.now() 这类常数级取值，push 进有界数组（超限丢弃最旧），无 React
 * 重渲染、无布局读取、无 JSON 序列化。生产默认开启（renderer logger 关闭也有效），
 * 可用 window.__zcodeUiTraceDisable = true 临时停用。
 */

/** 单条 UI 交互事件。t 是 performance.now() 毫秒（同页单调递增，可与其他 t 直接相减求耗时）。 */
export interface UiInteractionEvent {
  /** 事件类型：指针按下/抬起/click，或键盘 Enter/Space 激活 */
  type: "pointerdown" | "pointerup" | "click" | "key-activate";
  /** performance.now() 时间戳（ms） */
  t: number;
  /** 目标元素描述：tag#id.class[data-testid][aria-label]"text" */
  target: string;
  /** pointerdown→click 的间隔（仅 click 事件带，ms） */
  pressToClickMs?: number;
  /** 指针坐标（client），便于判断是否点到被遮挡元素 */
  x?: number;
  y?: number;
}

import { pushToRing } from "@/diagnostics/ringBuffer.js";

const MAX_UI_EVENTS = 120;

type UiTraceWindow = Window & {
  __zcodeUiInteractionTraceE2E?: UiInteractionEvent[];
  __zcodeUiTraceDisable?: boolean;
};

function appendEvent(window: Window, event: UiInteractionEvent): void {
  const host = window as UiTraceWindow;
  if (host.__zcodeUiTraceDisable) return;
  // 环形裁剪口径收口到共享 helper（DRY）；保留 __zcodeUiTraceDisable 熄灯开关。
  pushToRing(() => window, "__zcodeUiInteractionTraceE2E", event, MAX_UI_EVENTS);
}

/** 把元素压成一行可读描述；icon 按钮常无文本，靠 aria-label / data-testid / title 辨识。 */
function describeElement(element: Element | null): string {
  if (!element) return "<null>";
  const tag = element.tagName.toLowerCase();
  const id = element.id ? `#${element.id}` : "";
  const testId = element.getAttribute("data-testid");
  const ariaLabel = element.getAttribute("aria-label");
  const interactionId = element.getAttribute("data-interaction-id");
  const title = element.getAttribute("title");
  const role = element.getAttribute("role");
  const classes = typeof element.className === "string" && element.className.trim()
    ? `.${element.className.trim().split(/\s+/).slice(0, 3).join(".")}`
    : "";
  const text = (element.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 32);
  const attrs = [
    testId ? `[data-testid=${testId}]` : "",
    interactionId ? `[data-interaction-id=${interactionId}]` : "",
    ariaLabel ? `[aria-label=${ariaLabel}]` : "",
    title ? `[title=${title}]` : "",
    role ? `[role=${role}]` : "",
  ]
    .filter(Boolean)
    .join("");
  // 无文本的图标按钮：显式标注 <no-text> 便于一眼识别。
  const textPart = text ? `"${text}"` : "<no-text>";
  return `${tag}${id}${classes}${attrs}${textPart}`;
}

/** 该元素/其祖先是否是需要埋点的交互目标（按钮、链接、图标按钮、表单控件、role=button 等）。 */
function isInteractive(element: Element | null): boolean {
  if (!element || typeof element.closest !== "function") return false;
  return element.closest(
    'button, a[href], input, select, textarea, label, summary, [role="button"], [role="menuitem"], [role="tab"], [role="option"], [role="checkbox"], [role="radio"], [data-interactive], [data-testid]',
  ) !== null;
}

let installed = false;

/** 最近一次交互目标的时间戳（pointerdown 或 key-activate），供 click→send 延迟归因。 */
let lastInteractionAt: number | null = null;

/** 距上次交互目标的毫秒数；从未交互返回 null。 */
export function getMsSinceLastInteraction(): number | null {
  if (lastInteractionAt === null) return null;
  return performance.now() - lastInteractionAt;
}

/** 幂等安装；在 renderer 入口（createRoot 之前）调用一次即可覆盖整页。 */
export function installUiInteractionTrace(): void {
  if (installed) return;
  if (typeof window === "undefined" || typeof document === "undefined") return;
  installed = true;

  // pointerdown→click 的间隔用 pointerdown 时间配对，暴露「按下到触发」的延迟/丢失。
  let lastPointerDownAt: number | null = null;

  document.addEventListener(
    "pointerdown",
    (event) => {
      if (!isInteractive(event.target as Element | null)) return;
      lastInteractionAt = performance.now();
      lastPointerDownAt = lastInteractionAt;
      appendEvent(window, {
        type: "pointerdown",
        t: lastPointerDownAt,
        target: describeElement(event.target as Element | null),
        x: event.clientX,
        y: event.clientY,
      });
    },
    { capture: true, passive: true },
  );

  document.addEventListener(
    "pointerup",
    (event) => {
      if (!isInteractive(event.target as Element | null)) return;
      appendEvent(window, {
        type: "pointerup",
        t: performance.now(),
        target: describeElement(event.target as Element | null),
      });
    },
    { capture: true, passive: true },
  );

  document.addEventListener(
    "click",
    (event) => {
      const target = event.target as Element | null;
      if (!isInteractive(target)) return;
      const now = performance.now();
      appendEvent(window, {
        type: "click",
        t: now,
        target: describeElement(target),
        ...(lastPointerDownAt !== null ? { pressToClickMs: now - lastPointerDownAt } : {}),
      });
      // click 之后清空配对，避免下一次无 pointerdown 的 click 复用旧时间。
      lastPointerDownAt = null;
    },
    { capture: true, passive: true },
  );

  // 键盘激活按钮（Enter/Space）：无指针事件的纯键盘路径也要留痕。
  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Enter" && event.key !== " " && event.key !== "Spacebar") return;
      const target = event.target as Element | null;
      if (!isInteractive(target)) return;
      lastInteractionAt = performance.now();
      appendEvent(window, {
        type: "key-activate",
        t: performance.now(),
        target: describeElement(target),
      });
    },
    { capture: true, passive: true },
  );
}

// 导入即安装：只要该模块被打进 renderer bundle，整页交互埋点自动生效，无需各组件配合。
installUiInteractionTrace();
