import { useLayoutEffect, useRef } from "react";

/** Give a new milestone one beat, never a page load, correction or unchanged refresh. */
export function useGain(count: number) {
  const ref = useRef<HTMLSpanElement>(null);
  const previous = useRef(count);
  useLayoutEffect(() => {
    const gained = count > previous.current;
    previous.current = count;
    if (!gained || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    const beat = ref.current?.animate?.([
      { transform: "scale(1)" }, { transform: "scale(1.25)", offset: 0.36 },
      { transform: "scale(.95)", offset: 0.73 }, { transform: "scale(1)" },
    ], { duration: 360, easing: "ease-out" });
    void beat?.finished.catch(() => {}); // A quick undo or navigation cancels the beat.
    return () => beat?.cancel();
  }, [count]);
  return ref;
}
