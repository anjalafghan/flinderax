// A 3D keepsake (tools/keepsakes3d): modelled and lit on the Mac, shown here as finished pictures. A page
// loads one still. The frames come when it is first played, and are drawn only while something moves:
// at rest it costs the phone nothing, however real it looks.
import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { Made, SceneDef } from "./scene-types";
import { thrifty } from "./pack";
import { useMade } from "./player";

/** A finger this far sideways is turning it, not touching it. */
const DRAG_PX = 6;
/** This much of its own width is half a turn. */
const HALF_TURN = 0.8;
const HINT = "joy.keepsake.turned";
const knowsHow = () => {
  try {
    return localStorage.getItem(HINT) === "1";
  } catch {
    return true;
  }
};

const shape = (s: SceneDef) => ({ "--ar": `${s.vb[2]} / ${s.vb[3]}`, "--arn": s.vb[2] / s.vb[3] }) as CSSProperties;

function Picture({ made, canvas, live, busy, eager }: { made: Made; canvas: React.RefObject<HTMLCanvasElement | null>; live: boolean; busy: boolean; eager?: boolean }) {
  return (
    <span className={`ksm${live ? " is-live" : ""}${busy ? " is-busy" : ""}`}>
      <img src={made.still} alt="" width={made.width} height={made.height} loading={eager ? "eager" : "lazy"} decoding="async" draggable={false} />
      <canvas ref={canvas} width={1} height={1} aria-hidden="true" />
    </span>
  );
}

/** Just the object. `open` plays its moment, `turning` turns it round afterwards. */
export function MadeArt({ scene, open = false, eager = false, turning = false, className = "" }: { scene: SceneDef; open?: boolean; eager?: boolean; turning?: boolean; className?: string }) {
  const made = scene.made!;
  const { canvas, live, busy } = useMade(made, open && !thrifty(), turning);
  return (
    <span className={`ksc ksc-made ${className}`} style={shape(scene)} aria-hidden="true">
      <Picture made={made} canvas={canvas} live={live} busy={busy} eager={eager} />
    </span>
  );
}

/** The object in your hands: touch it to play its moment, then turn it round with a finger or the arrow keys. */
export function MadeButton({ scene, what, className = "", arrive = false, playing = false, swipes = false, onArrived }: { scene: SceneDef; what: string; className?: string; arrive?: boolean; playing?: boolean; /** It hangs in something you swipe sideways: a finger moves that, not the keepsake. */ swipes?: boolean; onArrived?: () => void }) {
  const made = scene.made!;
  const [open, setOpen] = useState(false);
  const [fresh, setFresh] = useState(arrive);
  const [hint, setHint] = useState(() => !knowsHow());
  const cue = playing && !thrifty();
  const [cued, setCued] = useState(false);
  if (cue !== cued) {
    setCued(cue);
    setOpen(cue);
  }
  const { canvas, player, live, busy } = useMade(made, open, cue);
  const btn = useRef<HTMLButtonElement>(null);
  const arrived = useRef(onArrived);
  useEffect(() => {
    arrived.current = onArrived;
  }, [onArrived]);
  // New: it plays once by itself when it is well in view.
  useEffect(() => {
    const el = btn.current;
    if (!fresh || !el || typeof IntersectionObserver !== "function") return;
    const io = new IntersectionObserver(
      (all) => {
        if (!all.some((s) => s.intersectionRatio > 0.6)) return;
        io.disconnect();
        arrived.current?.();
        if (!thrifty()) setOpen(true);
      },
      { threshold: 0.65 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [fresh]);

  const drag = useRef<{ x: number; from: number; last: number; t: number; v: number; moved: boolean } | null>(null);
  const turned = useRef(false);
  const learnt = () => {
    if (!hint) return;
    setHint(false);
    try {
      localStorage.setItem(HINT, "1");
    } catch {
      /* private window: it will say so again */
    }
  };
  const canTurn = (e: React.PointerEvent) => open && live && !(swipes && e.pointerType === "touch");
  return (
    <button
      ref={btn}
      type="button"
      className={`ksc ksc-btn ksc-made${open ? " open" : ""}${fresh ? " is-new" : ""}${swipes ? " is-swiped" : ""} ${className}`}
      style={shape(scene)}
      aria-expanded={open}
      aria-label={`${scene.name}, from ${what}. ${open ? `${scene.close}. Left and right arrows turn it` : scene.open}.`}
      onPointerDown={(e) => {
        turned.current = false;
        if (e.button !== 0 || !canTurn(e) || !player.current) return;
        drag.current = { x: e.clientX, from: player.current.turn, last: e.clientX, t: e.timeStamp, v: 0, moved: false };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        const p = player.current;
        if (!d || !p) return;
        if (!d.moved) {
          if (Math.abs(e.clientX - d.x) < DRAG_PX) return;
          d.moved = turned.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          p.hold();
          learnt();
        }
        const per = made.turn / 2 / (e.currentTarget.offsetWidth * HALF_TURN);
        const dt = (e.timeStamp - d.t) / 1000;
        if (dt > 0) d.v = 0.6 * d.v + 0.4 * (((e.clientX - d.last) * per) / dt);
        [d.last, d.t] = [e.clientX, e.timeStamp];
        p.turnTo(d.from + (e.clientX - d.x) * per);
      }}
      onPointerUp={(e) => {
        const d = drag.current;
        drag.current = null;
        if (d?.moved && e.timeStamp - d.t < 80) player.current?.fling(d.v);
      }}
      onPointerCancel={() => (drag.current = null)}
      onKeyDown={(e) => {
        const way = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        const p = player.current;
        if (!way || !open || !p || swipes) return;
        e.preventDefault();
        e.stopPropagation();
        p.hold();
        p.turnTo(p.turn + way * Math.max(1, Math.round(made.turn / 24)));
      }}
      onClick={() => {
        if (turned.current) return void (turned.current = false);
        setFresh(false);
        setOpen((o) => !o);
      }}
    >
      <Picture made={made} canvas={canvas} live={live} busy={busy} />
      {fresh && (
        <span className="ksc-new" aria-hidden="true">
          new in the museum
        </span>
      )}
      {open && live && hint && !swipes && (
        <span className="ksm-hint" aria-hidden="true">
          drag to turn it
        </span>
      )}
    </button>
  );
}
