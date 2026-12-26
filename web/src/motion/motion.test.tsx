import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render } from "@testing-library/react";

import { moveBetween } from "./move";
import { forgetSeen, lastSeen } from "./last-seen";
import { useGain } from "./useGain";
import { RollingMoney } from "./RollingMoney";

afterEach(() => {
  cleanup();
  forgetSeen();
});

describe("moveBetween", () => {
  test("places and tabs move sideways, pages in and out", () => {
    expect(moveBetween("/", "/money")).toBe("left");
    expect(moveBetween("/joy/kept", "/money")).toBe("right");
    expect(moveBetween("/money", "/money/cards")).toBe("left");
    expect(moveBetween("/money/cards", "/money/cards/abc")).toBe("in");
    expect(moveBetween("/money/cards/abc", "/money/cards")).toBe("out");
  });
});

describe("RollingMoney", () => {
  test("shows the figure plainly the first time", () => {
    const { container } = render(<RollingMoney id="safe" paise={539700} />);
    expect(container.innerHTML).toBe("₹5,397");
  });

  test("a change is readable at once, and says by how much", () => {
    const { container, rerender } = render(<RollingMoney id="safe" paise={539700} />);
    rerender(<RollingMoney id="safe" paise={526700} />);
    expect(container.querySelector(".roll-text")?.textContent).toBe("₹5,267");
    expect(container.querySelector(".roll-by")?.getAttribute("data-by")).toBe("−₹130");
    // Only the digits that differ move.
    expect([...container.querySelectorAll(".roll-in")].map((e) => e.textContent).join("")).toBe("26");
  });

  test("it moves from what another visit showed, and a sign-out forgets it", () => {
    render(<RollingMoney id="safe" paise={100} />).unmount();
    expect(lastSeen<number>("safe")).toBe(100);
    expect(render(<RollingMoney id="safe" paise={200} />).container.querySelector(".roll")).not.toBeNull();
    forgetSeen();
    cleanup();
    expect(render(<RollingMoney id="safe" paise={300} />).container.querySelector(".roll")).toBeNull();
  });
});


test("a milestone plays on an increase only and stops on undo", () => {
  function Milestone({ count }: { count: number }) {
    const ref = useGain(count);
    return <span ref={ref}>{count}</span>;
  }
  const { container, rerender } = render(<Milestone count={1} />);
  const el = container.querySelector("span")!;
  expect(el.getAnimations()).toHaveLength(0);
  rerender(<Milestone count={2} />);
  expect(el.getAnimations()).toHaveLength(1);
  rerender(<Milestone count={1} />);
  expect(el.getAnimations()).toHaveLength(0);
});

test("a reduced-motion milestone updates without a beat", () => {
  const original = window.matchMedia;
  window.matchMedia = () => ({ matches: true }) as MediaQueryList;
  try {
    function Milestone({ count }: { count: number }) {
      const ref = useGain(count);
      return <span ref={ref}>{count}</span>;
    }
    const { container, rerender } = render(<Milestone count={0} />);
    rerender(<Milestone count={1} />);
    expect(container.textContent).toBe("1");
    expect(container.querySelector("span")!.getAnimations()).toHaveLength(0);
  } finally {
    window.matchMedia = original;
  }
});
