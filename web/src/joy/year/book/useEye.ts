// Real depth while you scroll: each marked list is a room seen from where your eyes are, so shelves show
// their tops below eye level and their undersides above it, and hanging prints swing with the scroll.
import { useEffect, type RefObject } from "react";

/** How far a print swings, in degrees, however fast the scroll. */
const MOST_SWING = 16;

/** Drives every `[data-room]` inside `root`. Style is written only for rooms on screen, and no frames run while the page is still. */
export function useEye(root: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const el = root.current;
    if (!el || typeof IntersectionObserver !== "function" || typeof requestAnimationFrame !== "function") return;
    const seen = new Set<HTMLElement>();
    let raf = 0;
    let last = window.scrollY;
    let swing = 0;
    let speed = 0;
    let eye = 0.5;

    const frame = () => {
      const moved = window.scrollY - last;
      last = window.scrollY;
      // A light spring: the scroll pushes, the tape pulls back.
      speed = (speed + moved * 0.05 - swing * 0.09) * 0.86;
      swing = Math.max(-MOST_SWING, Math.min(MOST_SWING, swing + speed));
      const still = moved === 0 && Math.abs(swing) < 0.03 && Math.abs(speed) < 0.03;
      if (still) swing = speed = 0;
      for (const room of seen) {
        const r = room.getBoundingClientRect();
        room.style.perspectiveOrigin = `${(eye * 100).toFixed(1)}% ${(window.innerHeight * 0.5 - r.top).toFixed(0)}px`;
        if (room.dataset.room === "hangs") room.style.setProperty("--swing", swing.toFixed(2));
      }
      raf = still ? 0 : requestAnimationFrame(frame);
    };
    const wake = () => {
      if (!raf && seen.size) {
        raf = requestAnimationFrame(frame);
      }
    };
    const onMove = (e: PointerEvent) => {
      if (e.pointerType !== "mouse") return;
      eye = 0.2 + 0.6 * (e.clientX / window.innerWidth);
      wake();
    };
    const io = new IntersectionObserver((all) => {
      for (const s of all) {
        if (s.isIntersecting) seen.add(s.target as HTMLElement);
        else seen.delete(s.target as HTMLElement);
      }
      if (!raf) last = window.scrollY;
      wake();
    });
    el.querySelectorAll<HTMLElement>("[data-room]").forEach((r) => io.observe(r));
    window.addEventListener("scroll", wake, { passive: true });
    window.addEventListener("pointermove", onMove, { passive: true });
    return () => {
      cancelAnimationFrame(raf);
      io.disconnect();
      window.removeEventListener("scroll", wake);
      window.removeEventListener("pointermove", onMove);
    };
  }, [root]);
}
