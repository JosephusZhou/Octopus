import { StrictMode } from "react";
import { act, fireEvent, render } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Tooltip } from "@/components/Tooltip";

type Box = { top: number; left: number; right: number; bottom: number };

let boxes = new WeakMap<Element, Box>();
/** 浮层尺寸由测试指定：jsdom 不排版，offsetWidth/Height 恒为 0 */
let popSize = { w: 320, h: 44 };

function rectOf(el: Element): DOMRect {
  const b = boxes.get(el) ?? { top: 0, left: 0, right: 0, bottom: 0 };
  return {
    ...b,
    x: b.left,
    y: b.top,
    width: b.right - b.left,
    height: b.bottom - b.top,
    toJSON: () => b,
  } as DOMRect;
}

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
    configurable: true,
    get(this: HTMLElement) {
      return this.classList.contains("tooltip-pop") ? popSize.w : 0;
    },
  });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
    configurable: true,
    get(this: HTMLElement) {
      return this.classList.contains("tooltip-pop") ? popSize.h : 0;
    },
  });
});

beforeEach(() => {
  boxes = new WeakMap<Element, Box>();
  popSize = { w: 320, h: 44 };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return rectOf(this);
  });
});

function Demo({ tip, boundary }: { tip?: string; boundary?: string }) {
  return (
    <div className="modal">
      <Tooltip content={tip} placement="bottom" boundary={boundary}>
        <button type="button" disabled>
          Codex
        </button>
      </Tooltip>
    </div>
  );
}

/** 弹窗 480px 宽；anchor 放在网格左侧一列，长文案浮层默认会向左伸出弹窗外 */
function setup(anchor: Box, tip?: string, boundary = ".modal") {
  const { container } = render(
    <StrictMode>
      <Demo tip={tip} boundary={boundary} />
    </StrictMode>,
  );
  boxes.set(container.querySelector(".modal")!, {
    top: 100,
    left: 400,
    right: 880,
    bottom: 600,
  });
  const anchorEl = container.querySelector(".tooltip-anchor")!;
  boxes.set(anchorEl, anchor);
  return { container, anchorEl, button: container.querySelector("button")! };
}

function hover(el: Element) {
  act(() => {
    // 走 mouseover：React 的 onMouseEnter 由 mouseover/mouseout 派生，能覆盖到外层 anchor
    fireEvent.mouseOver(el);
  });
}

function popBox() {
  const pop = document.querySelector(".tooltip-pop") as HTMLElement | null;
  if (!pop) return null;
  return {
    left: Number.parseFloat(pop.style.left),
    top: Number.parseFloat(pop.style.top),
  };
}

describe("Tooltip 边界收拢", () => {
  it("左侧按钮的长浮层不会伸出弹窗左边界", () => {
    setup({ top: 300, left: 424, right: 560, bottom: 340 }, "该 Agent 读取全局目录，不能单独取消");
    hover(document.querySelector("button")!);

    const pos = popBox();
    expect(pos, "禁用按钮也应弹出浮层").not.toBeNull();
    expect(pos!.left).toBeGreaterThanOrEqual(400 + 8);
    expect(pos!.left + popSize.w).toBeLessThanOrEqual(880 - 8);
  });

  it("靠弹窗底部的按钮把浮层翻到上方且仍留在弹窗内", () => {
    setup({ top: 540, left: 424, right: 560, bottom: 580 }, "该 Agent 暂无标准 Skills 目录");
    hover(document.querySelector("button")!);

    const pos = popBox();
    expect(pos).not.toBeNull();
    expect(pos!.top + popSize.h).toBeLessThanOrEqual(600 - 8);
    expect(pos!.top).toBeGreaterThanOrEqual(100 + 8);
  });

  it("浮层比弹窗还宽时贴左边界，不越出右边", () => {
    popSize = { w: 470, h: 44 };
    setup({ top: 300, left: 424, right: 560, bottom: 340 }, "很长的提示文案");
    hover(document.querySelector("button")!);

    const pos = popBox();
    expect(pos).not.toBeNull();
    expect(pos!.left).toBeGreaterThanOrEqual(400 + 8);
    expect(pos!.left + popSize.w).toBeLessThanOrEqual(880);
  });

  it("不给 boundary 时靠视口避让：贴左边的标签浮层不被窗口左边裁掉", () => {
    // 技能卡片底部的「全局」标签：离窗口左边很近，长文案必须往右收拢
    setup({ top: 300, left: 260, right: 300, bottom: 320 }, "已应用到 ~/.agents/skills", undefined);
    hover(document.querySelector("button")!);

    const pos = popBox();
    expect(pos).not.toBeNull();
    expect(pos!.left).toBeGreaterThanOrEqual(8);
    expect(pos!.left + popSize.w).toBeLessThanOrEqual(window.innerWidth - 8);
    // 浮层挂在 body 上，不受祖先 overflow 裁剪
    expect(document.querySelector(".tooltip-pop")!.parentElement).toBe(document.body);
  });

  it("没有提示内容时不弹浮层，但包裹层结构不变（不重建子元素）", () => {
    const { container, anchorEl, button } = setup({ top: 300, left: 424, right: 560, bottom: 340 });
    hover(button);
    expect(popBox()).toBeNull();
    expect(container.querySelector(".tooltip-anchor")).toBe(anchorEl);
  });
});
