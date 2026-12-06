import { describe, expect, it } from "bun:test";
import { render, screen } from "@testing-library/react";

import { useCountUp } from "@/hooks/useCountUp";

function Probe({ n }: { n: number }) {
  return <p>{useCountUp(n)}</p>;
}

describe("useCountUp", () => {
  it("shows the first value as it is, never starting from zero", () => {
    render(<Probe n={1234} />);
    expect(screen.getByText("1234")).toBeTruthy();
  });

  it("ends on the new value after a change", async () => {
    const { rerender } = render(<Probe n={100} />);
    rerender(<Probe n={500} />);
    // findBy waits outside act() while the animation frames roll the number on.
    expect(await screen.findByText("500", {}, { timeout: 2000 })).toBeTruthy();
  });
});
