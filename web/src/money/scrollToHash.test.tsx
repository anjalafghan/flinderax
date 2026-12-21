import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render } from "@testing-library/react";

import { useScrollToHashOnce } from "./scrollToHash";

afterEach(cleanup);

function Probe({ hash, tick, withTarget }: { hash: string; tick: number; withTarget: boolean }) {
  useScrollToHashOnce(hash, [tick]);
  return withTarget ? <div id="questions" /> : <div />;
}

describe("useScrollToHashOnce", () => {
  test("scrolls when the target first appears, not again on later refreshes", () => {
    let calls = 0;
    Element.prototype.scrollIntoView = () => void calls++;
    const { rerender } = render(<Probe hash="#questions" tick={0} withTarget={false} />);
    expect(calls).toBe(0);
    rerender(<Probe hash="#questions" tick={1} withTarget />);
    expect(calls).toBe(1);
    rerender(<Probe hash="#questions" tick={2} withTarget />);
    rerender(<Probe hash="#questions" tick={3} withTarget />);
    expect(calls).toBe(1);
  });

  test("a different hash scrolls again", () => {
    let calls = 0;
    Element.prototype.scrollIntoView = () => void calls++;
    const { rerender } = render(<Probe hash="#questions" tick={0} withTarget />);
    rerender(<Probe hash="#other" tick={1} withTarget />);
    expect(calls).toBe(1);
  });
});
