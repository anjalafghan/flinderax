// What makes waiting for a sealed surprise fun: hints under scratch-off foil, and a countdown.
import { useEffect, useRef, useState } from "react";

import { burst } from "@/motion/fx";

/** How much of the foil must be rubbed off before the rest falls away. */
const ENOUGH = 0.42;
const FOIL = ["#F3D58A", "#D9A94A", "#FFF0C2", "#C8923A"];

/**
 * One hint under gold foil. Rub it with a finger, or press it (a tap, Enter or Space) to have it off
 * at once. Until then the hint is not in the page at all, so it can't be read out or found by accident.
 */
export function ScratchHint({ hint, n }: { hint: string; n: number }) {
  const [off, setOff] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const last = useRef<{ x: number; y: number } | null>(null);
  const moved = useRef(0);
  /** How far this touch has rubbed: a press that rubbed is not a tap. */
  const rubbed = useRef(0);

  useEffect(() => {
    const c = canvas.current;
    const g = c?.getContext?.("2d");
    if (!c || !g || typeof ResizeObserver !== "function") return;
    // The letter is still folded away when this mounts: paint once the foil has a size, and only once.
    const seen = new ResizeObserver(() => {
      if (!c.offsetWidth) return;
      seen.disconnect();
      const w = (c.width = c.offsetWidth);
      const h = (c.height = c.offsetHeight);
      const gold = g.createLinearGradient(0, 0, w, h);
      FOIL.forEach((f, i) => gold.addColorStop(i / (FOIL.length - 1), f));
      g.fillStyle = gold;
      g.fillRect(0, 0, w, h);
      // Little hearts printed on the foil.
      g.fillStyle = "rgba(120,72,10,.2)";
      g.font = "15px system-ui";
      for (let y = 16, row = 0; y < h + 16; y += 22, row++) for (let x = row % 2 ? 8 : 24; x < w; x += 34) g.fillText("♥", x, y);
    });
    seen.observe(c);
    return () => seen.disconnect();
  }, []);

  const done = () => {
    if (off) return;
    const r = canvas.current?.getBoundingClientRect();
    if (r) burst({ x: r.left + r.width / 2, y: r.top + r.height / 2, n: 24, colors: FOIL, kinds: ["shard", "spark"], power: 380, spread: 180, size: 9, life: 0.9 });
    navigator.vibrate?.(14);
    setOff(true);
  };

  const rub = (e: React.PointerEvent) => {
    const c = canvas.current;
    const g = c?.getContext?.("2d");
    if (!c?.width || !g || !last.current) return;
    const r = c.getBoundingClientRect();
    const p = { x: e.clientX - r.left, y: e.clientY - r.top };
    g.globalCompositeOperation = "destination-out";
    g.lineWidth = 30;
    g.lineCap = "round";
    g.beginPath();
    g.moveTo(last.current.x, last.current.y);
    g.lineTo(p.x, p.y);
    g.stroke();
    const step = Math.hypot(p.x - last.current.x, p.y - last.current.y);
    moved.current += step;
    rubbed.current += step;
    last.current = p;
    // Every so often, see how much is gone (one pixel in 40 is plenty).
    if (moved.current < 60) return;
    moved.current = 0;
    const px = g.getImageData(0, 0, c.width, c.height).data;
    let clear = 0;
    let all = 0;
    for (let i = 3; i < px.length; i += 160) {
      all += 1;
      if (px[i]! < 40) clear += 1;
    }
    if (clear / all > ENOUGH) done();
  };

  if (off)
    return (
      <p className="scratch is-off" role="status">
        {hint}
      </p>
    );
  return (
    <button
      type="button"
      className="scratch"
      aria-label={`Hint ${n}, under foil. Scratch it off`}
      onPointerDown={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        last.current = { x: e.clientX - r.left, y: e.clientY - r.top };
        rubbed.current = 0;
        e.currentTarget.setPointerCapture?.(e.pointerId);
      }}
      onPointerMove={rub}
      onPointerUp={() => (last.current = null)}
      onPointerCancel={() => (last.current = null)}
      onClick={(e) => {
        // A press with no rubbing takes it all off; the end of a rub does not.
        if (e.detail === 0 || rubbed.current < 6) done();
      }}
    >
      {/* Something is under there: its shape, never its words. */}
      <span className="scratch-under" aria-hidden="true">
        {"♥ ".repeat(5)}
      </span>
      <canvas ref={canvas} aria-hidden="true" />
    </button>
  );
}

const parts = (s: number) =>
  [
    [Math.floor(s / 86_400), Math.floor(s / 86_400) === 1 ? "day" : "days"],
    [Math.floor(s / 3600) % 24, Math.floor(s / 3600) % 24 === 1 ? "hour" : "hours"],
    [Math.floor(s / 60) % 60, "min"],
    [s % 60, "sec"],
  ] as [number, string][];

/** Days, hours, minutes and seconds until it starts; each figure drops as it changes. */
export function Countdown({ to }: { to: number }) {
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  useEffect(() => {
    const t = setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(t);
  }, []);
  const left = to - now;
  if (left <= 0) return <p className="count-now">It’s time.</p>;
  const all = parts(left);
  const shown = all.slice(all.findIndex(([n]) => n > 0));
  return (
    <div className="count" role="timer" aria-label={`Starts in ${all.filter(([n], i) => n > 0 && i < 3).map(([n, u]) => `${n} ${u}`).join(", ") || "less than a minute"}`}>
      {shown.map(([n, unit]) => (
        <span key={unit} aria-hidden="true">
          <b key={n}>{String(n).padStart(2, "0")}</b>
          {unit}
        </span>
      ))}
    </div>
  );
}
