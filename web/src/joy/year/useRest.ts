import { useEffect, type RefObject } from "react";

/** Marks something `data-away` while it is nowhere near the screen, so what moves in it can hold still (lights.css). */
export function useRest(ref: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof IntersectionObserver !== "function") return;
    // A little early, so it is moving again before it is seen.
    const io = new IntersectionObserver((seen) => el.toggleAttribute("data-away", !seen.some((s) => s.isIntersecting)), { rootMargin: "160px 0px" });
    io.observe(el);
    return () => io.disconnect();
  }, [ref]);
}
