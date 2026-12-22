import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render } from "@testing-library/react";

import { moveBetween } from "./move";
import { forgetSeen, lastSeen } from "./last-seen";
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
