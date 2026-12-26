import { useRef, type PointerEvent } from "react";

/** How far down, in pixels, lets go of the sheet. */
const FAR = 90;

/**
 * A sheet's top edge can be pulled down to close it, by touch only. It follows the finger, and
 * springs back when the pull was short or the sheet asks something first.
 */
export function useSwipeDown(close: () => void) {
  const from = useRef<number | null>(null);
  const move = (e: PointerEvent, y: number, ease: boolean) => {
    const el = e.currentTarget.closest<HTMLElement>("[role=dialog]");
    if (!el) return;
    el.style.transition = ease ? "translate 180ms var(--ease-state)" : "none";
    el.style.translate = y > 0 ? `0 ${y}px` : "";
  };
  const end = (e: PointerEvent, closes: boolean) => {
    if (from.current === null) return;
    const pulled = e.clientY - from.current;
    from.current = null;
    move(e, 0, true);
    if (closes && pulled > FAR) close();
  };
  return {
    onPointerDown: (e: PointerEvent) => {
      if (e.pointerType !== "touch" || (e.target as Element).closest("button")) return;
      from.current = e.clientY;
      e.currentTarget.setPointerCapture?.(e.pointerId);
    },
    onPointerMove: (e: PointerEvent) => {
      if (from.current !== null) move(e, e.clientY - from.current, false);
    },
    onPointerUp: (e: PointerEvent) => end(e, true),
    onPointerCancel: (e: PointerEvent) => end(e, false),
  };
}
