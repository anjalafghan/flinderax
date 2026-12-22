// Turning the book in your hands: a pointer over it tips it a little, a drag swings it round, and it
// comes back to rest when let go. One style write a frame, and no frames at all once it is still.
import { useCallback, useEffect, useRef, type RefObject } from "react";

/** A flick this far (px) and this quick (ms) turns the page instead. */
const FLICK = 44;
const FLICK_MS = 380;
/** A press that moves less than this is a tap. */
const STILL = 7;
const MOST = 46;

const clamp = (v: number, most: number) => Math.max(-most, Math.min(most, v));

export function useLook(world: RefObject<HTMLElement | null>, { lies, onFlick }: { lies: boolean; onFlick: (by: 1 | -1) => void }) {
  const now = useRef({ x: 0, y: 0 });
  const goal = useRef({ x: 0, y: 0 });
  const raf = useRef(0);
  const drag = useRef<{ id: number; x: number; y: number; t: number; far: boolean } | null>(null);
  /** The tap that ends a drag must not open what is under the finger. */
  const dragged = useRef(false);

  const run = useCallback(() => {
    if (raf.current || typeof requestAnimationFrame !== "function") return;
    const step = () => {
      const n = now.current;
      const g = goal.current;
      n.x += (g.x - n.x) * 0.14;
      n.y += (g.y - n.y) * 0.14;
      const still = Math.abs(g.x - n.x) + Math.abs(g.y - n.y) < 0.02;
      if (still) Object.assign(n, g);
      const el = world.current;
      if (el) el.style.transform = `rotateX(${n.x.toFixed(2)}deg) rotateZ(${(lies ? -n.y : 0).toFixed(2)}deg) rotateY(${(lies ? 0 : n.y).toFixed(2)}deg)`;
      raf.current = still || !el ? 0 : requestAnimationFrame(step);
    };
    raf.current = requestAnimationFrame(step);
  }, [lies, world]);

  const look = useCallback(
    (x: number, y: number) => {
      goal.current = { x, y };
      run();
    },
    [run],
  );

  useEffect(() => {
    run();
    return () => {
      cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
  }, [run]);

  const onPointerDown = (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    dragged.current = false;
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, t: performance.now(), far: false };
  };
  const onPointerMove = (e: React.PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (d && d.id === e.pointerId) {
      const dx = e.clientX - d.x;
      const dy = e.clientY - d.y;
      if (!d.far && Math.hypot(dx, dy) > STILL) {
        d.far = true;
        dragged.current = true;
        e.currentTarget.setPointerCapture?.(e.pointerId);
      }
      if (d.far) look(lies ? clamp(-dy * 0.12, 16) : clamp(-dy * 0.03, 5), clamp(dx * (lies ? 0.2 : 0.06), lies ? MOST : 12));
      return;
    }
    if (e.pointerType !== "mouse") return;
    const r = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - r.left) / r.width - 0.5;
    const py = (e.clientY - r.top) / r.height - 0.5;
    look(-py * (lies ? 8 : 2.5), px * (lies ? 14 : 4));
  };
  const end = (e: React.PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    drag.current = null;
    look(0, 0);
    // The click a drag ends with comes straight after it; a later one is a real tap.
    setTimeout(() => (dragged.current = false), 0);
    const dx = e.clientX - d.x;
    if (e.type === "pointerup" && d.far && e.pointerType !== "mouse" && Math.abs(dx) > FLICK && Math.abs(dx) > 1.4 * Math.abs(e.clientY - d.y) && performance.now() - d.t < FLICK_MS) onFlick(dx < 0 ? 1 : -1);
  };

  return {
    look,
    hands: {
      onPointerDown,
      onPointerMove,
      onPointerUp: end,
      onPointerCancel: end,
      onPointerLeave: (e: React.PointerEvent<HTMLElement>) => {
        if (!drag.current && e.pointerType === "mouse") look(0, 0);
      },
      onClickCapture: (e: React.MouseEvent) => {
        if (!dragged.current) return;
        dragged.current = false;
        e.preventDefault();
        e.stopPropagation();
      },
    },
  };
}
