import { useCallback, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

/**
 * 智能浮层（JS 实现，替代易出问题的 CSS 伪元素 data-tooltip 方案）。
 *
 * 为什么不用 `[data-tooltip]::after`：
 *  - CSS 伪元素浮层无法感知周边元素和视口边界，长内容在元素密集区必然遮挡/裁剪；
 *  - `max-width: min(…, calc(100vw - …))` 依赖 viewport 单位，在 WKWebView（Tauri）
 *    下解析异常会导致异常折行；
 *  - `transform: translateY(-50%)` + `transition: opacity` 在 WebKit 合成器下可能
 *    产生文字残影/重影。
 *
 * 本组件用 fixed 定位 + getBoundingClientRect 精确计算位置，宽度由 JS 限制在
 * 视口内，自动避让视口左右边缘，不依赖任何 viewport 单位与 transform 定位。
 */
export function Tooltip({
  content,
  children,
  placement = "right",
  boundary,
}: {
  /** 为空时只渲染 anchor 包裹层、不弹浮层；anchor 结构恒定，content 变化不会导致子元素重建 */
  content?: ReactNode;
  children: ReactNode;
  placement?: "right" | "bottom";
  /** 可选容器选择器（如 ".modal"）：传入后浮层收拢在该容器内，而不是只避让视口 */
  boundary?: string;
}) {
  const anchorRef = useRef<HTMLSpanElement>(null);
  const popRef = useRef<HTMLDivElement>(null);
  const [hovered, setHovered] = useState(false);
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const hasContent = content !== undefined && content !== null && content !== "";
  const visible = hovered && hasContent;

  const place = useCallback(() => {
    const anchor = anchorRef.current;
    const pop = popRef.current;
    if (!anchor || !pop) return;
    const rect = anchor.getBoundingClientRect();
    const margin = 8;
    const gap = 8;
    // 避让边界：默认视口；给了 boundary 则是最近的祖先容器（如弹窗），浮层不得越出它。
    const boundEl = boundary ? anchor.closest(boundary) : null;
    const bound = boundEl ? boundEl.getBoundingClientRect() : null;
    const minLeft = (bound ? bound.left : 0) + margin;
    const maxRight = (bound ? bound.right : window.innerWidth) - margin;
    const minTop = (bound ? bound.top : 0) + margin;
    const maxBottom = (bound ? bound.bottom : window.innerHeight) - margin;
    // 浮层最大宽度（纯 JS，规避 WKWebView 的 100vw 解析问题）：
    // right 贴边模式用满可用宽度；bottom 模式限制为较窄上限，长 URL/文本在此换行。
    const availWidth = Math.max(120, maxRight - minLeft);
    const maxWidth = placement === "bottom" ? Math.min(320, availWidth) : availWidth;
    if (pop.style.maxWidth !== `${maxWidth}px`) {
      pop.style.maxWidth = `${maxWidth}px`;
    }
    const pw = pop.offsetWidth;
    const ph = pop.offsetHeight;

    let top: number;
    let left: number;
    if (placement === "bottom") {
      // 下方居中：水平相对触发元素居中并收拢进边界，避免左右溢出；
      // 下方空间不足时翻到上方；上下都放不下时贴边界顶。长文本由 .tooltip-pop 的 normal 换行承接。
      top = rect.bottom + gap;
      if (top + ph > maxBottom) {
        top = rect.top - gap - ph;
        if (top < minTop) top = minTop;
      }
      left = rect.left + rect.width / 2 - pw / 2;
      left = Math.max(minLeft, Math.min(left, maxRight - pw));
    } else {
      // 优先放在触发元素右侧；右侧空间不足时放左侧；两侧都不足时贴边
      left = rect.right + gap;
      if (left + pw > maxRight) {
        left = rect.left - gap - pw;
        if (left < minLeft) {
          left = Math.max(minLeft, maxRight - pw);
        }
      }
      // 垂直居中于触发元素，超出边界上下边缘时收拢
      top = rect.top + rect.height / 2 - ph / 2;
      if (top < minTop) top = minTop;
      if (top + ph > maxBottom) {
        top = Math.max(minTop, maxBottom - ph);
      }
    }
    setPos({ top, left });
  }, [placement, boundary]);

  // 用 layout 阶段算位置：浮层已挂到 DOM，直接量尺寸，避免先画在 (0,0) 再跳走。
  useLayoutEffect(() => {
    if (!visible) return;
    place();
    // 浮层内容变化后重算一次（内容可能在渲染后才确定尺寸）
    const raf = requestAnimationFrame(place);
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [visible, place]);

  return (
    <>
      <span
        ref={anchorRef}
        className="tooltip-anchor"
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
      >
        {children}
      </span>
      {visible &&
        createPortal(
          <div
            ref={popRef}
            className="tooltip-pop"
            style={{ top: pos?.top ?? 0, left: pos?.left ?? 0 }}
            role="tooltip"
          >
            {content}
          </div>,
          document.body,
        )}
    </>
  );
}
