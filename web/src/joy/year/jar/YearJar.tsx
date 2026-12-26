// The jar of our year: thick glass on a warm table, a folded paper in it for every date, and fireflies.
// Tap it and it rattles; take hold of it and shake, and what is inside goes with it.
import { useEffect, useRef } from "react";

import type { YearDate } from "../api";
import { seedOf, steps } from "../book/scrap";
import { useRest } from "../useRest";
import { draw, paperFor } from "./papers";
import { fill, toss, tumble, type Bit } from "./tumble";

const W = 260;
const H = 320;
const BODY = "M91 74V84C91 98 80 103 66 111C48 121 40 132 40 150V262C40 281 53 291 72 291H188C207 291 220 281 220 262V150C220 132 212 121 194 111C180 103 169 98 169 84V74";
const INNER = "M96 76V86C96 101 84 107 70 115C54 124 46 134 46 151V260C46 276 57 284 73 284H187C203 284 214 276 214 260V151C214 134 206 124 190 115C176 107 164 101 164 86V76";

/** Where each firefly keeps to (% of the jar) and how long it takes over its round. */
const FLIES = [
  [38, 45, 7.5], [57, 38, 9], [66, 52, 8.2], [47, 57, 10], [30, 60, 8.8], [61, 66, 9.6], [50, 47, 11],
] as const;

/** What is behind the papers: the far wall of the glass and the thick foot it stands on. */
const Back = () => (
  <svg className="yj-back" viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
    <defs>
      <linearGradient id="yj-wall" x1="0" x2="1">
        <stop offset="0" stopColor="var(--yj-edge)" stopOpacity=".34" />
        <stop offset=".12" stopColor="var(--yj-edge)" stopOpacity=".1" />
        <stop offset=".5" stopColor="var(--yj-edge)" stopOpacity=".03" />
        <stop offset=".88" stopColor="var(--yj-edge)" stopOpacity=".1" />
        <stop offset="1" stopColor="var(--yj-edge)" stopOpacity=".3" />
      </linearGradient>
      <linearGradient id="yj-foot" x1="0" x2="0" y1="0" y2="1">
        <stop offset="0" stopColor="#ffe3b0" stopOpacity=".05" />
        <stop offset=".7" stopColor="#ffe3b0" stopOpacity=".28" />
        <stop offset="1" stopColor="#fff" stopOpacity=".5" />
      </linearGradient>
      <radialGradient id="yj-ground">
        <stop offset="0" stopColor="#000" stopOpacity=".62" />
        <stop offset=".55" stopColor="#000" stopOpacity=".26" />
        <stop offset="1" stopColor="#000" stopOpacity="0" />
      </radialGradient>
    </defs>
    <ellipse cx="130" cy="294" rx="124" ry="15" fill="url(#yj-ground)" />
    <path d={BODY} fill="url(#yj-wall)" />
    <path d="M50 262C70 276 190 276 210 262L214 270C208 284 200 287 187 287H73C60 287 52 284 46 270Z" fill="url(#yj-foot)" />
    <ellipse cx="130" cy="78" rx="37" ry="6" fill="none" stroke="var(--yj-edge)" strokeOpacity=".35" />
  </svg>
);

/** What is in front of them: the near wall, its shine, the cork, the twine and the tag. */
const Front = ({ year }: { year: number }) => (
  <svg className="yj-front" viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
    <defs>
      <linearGradient id="yj-rim" x1="0" x2="1" y1="0" y2="1">
        <stop offset="0" stopColor="var(--yj-line)" stopOpacity=".95" />
        <stop offset=".45" stopColor="var(--yj-line)" stopOpacity=".4" />
        <stop offset="1" stopColor="var(--yj-line)" stopOpacity=".8" />
      </linearGradient>
      <linearGradient id="yj-shine" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="120" y2="244">
        <stop offset="0" stopColor="#fff" stopOpacity=".5" />
        <stop offset=".55" stopColor="#fff" stopOpacity=".2" />
        <stop offset="1" stopColor="#fff" stopOpacity=".04" />
      </linearGradient>
      <linearGradient id="yj-cork" x1="0" x2="1">
        <stop offset="0" stopColor="#a56f42" />
        <stop offset=".22" stopColor="#d9a874" />
        <stop offset=".5" stopColor="#cf9a64" />
        <stop offset="1" stopColor="#8c5a33" />
      </linearGradient>
      <radialGradient id="yj-warm">
        <stop offset="0" stopColor="#fff1c9" />
        <stop offset=".3" stopColor="#ffcf7d" stopOpacity=".75" />
        <stop offset="1" stopColor="#ffb84d" stopOpacity="0" />
      </radialGradient>
    </defs>
    {/* the glass: its outside, and the inside a wall's thickness in */}
    <path d={INNER} fill="none" stroke="var(--yj-line)" strokeOpacity=".22" strokeWidth="1.2" />
    <path d={BODY} fill="none" stroke="url(#yj-rim)" strokeWidth="2.4" strokeLinecap="round" />
    {/* the window it stands by, bent round its side, and the light from the other */}
    <g fill="none" stroke="url(#yj-shine)" strokeLinecap="round">
      <path d="M59 240V153C59 140 65 133 77 126" strokeWidth="8.5" />
      <path d="M71 208V156C71 147 75 142 83 137" strokeWidth="3.4" opacity=".65" />
    </g>
    <path d="M207 154C208 180 208 226 205 256" fill="none" stroke="#fff" strokeOpacity=".34" strokeWidth="3" strokeLinecap="round" />
    <path d="M199 160C200 176 200 192 199 206" fill="none" stroke="#fff" strokeOpacity=".16" strokeWidth="2" strokeLinecap="round" />
    <path d="M74 285C100 289 160 289 186 285" fill="none" stroke="#fff" strokeOpacity=".55" strokeWidth="1.6" strokeLinecap="round" />
    {/* the string of lights, small and bent in the shoulder of the glass */}
    <g className="yj-caught">
      {[[78, 119, 5], [97, 109, 4], [121, 106, 3.4], [146, 107, 3.4], [168, 111, 4], [186, 121, 4.6]].map(([x, y, r]) => (
        <circle key={x} cx={x} cy={y} r={r} fill="url(#yj-warm)" />
      ))}
    </g>
    {/* the neck's two rings */}
    <path d="M88 82C106 89 154 89 172 82M89 90C107 97 153 97 171 90" fill="none" stroke="var(--yj-line)" strokeOpacity=".42" strokeWidth="1.8" />
    {/* the cork, pushed in */}
    <path d="M95 60H165L161 82C150 87 110 87 99 82Z" fill="#8c5a33" fillOpacity=".72" />
    <path d="M86 36C86 31 90 29 95 29H165C170 29 174 31 174 36V58C174 64 169 66 164 67C142 71 118 71 96 67C91 66 86 64 86 58Z" fill="url(#yj-cork)" />
    <ellipse cx="130" cy="34" rx="43" ry="6.4" fill="#e6bd8c" />
    <ellipse cx="130" cy="34" rx="43" ry="6.4" fill="none" stroke="#fff" strokeOpacity=".3" />
    <g fill="#7c4c28" fillOpacity=".5">
      <circle cx="101" cy="47" r="1.6" /><circle cx="113" cy="57" r="1.2" /><circle cx="126" cy="49" r="1.9" /><circle cx="139" cy="60" r="1.3" /><circle cx="150" cy="46" r="1.5" /><circle cx="163" cy="55" r="1.7" />
      <path d="M108 50l5-1M133 55l6 1M156 51l4-2M96 58l4 1M118 34l5 1M140 32l6 1M106 35l4-1" stroke="#7c4c28" strokeOpacity=".5" strokeWidth="1.3" strokeLinecap="round" />
    </g>
    {/* twine, twice round and tied, with the tag on it */}
    <g fill="none" strokeLinecap="round">
      <path d="M88 95C108 104 152 104 172 95" stroke="#8d7446" strokeWidth="4.4" />
      <path d="M88 94.400C108 103.400 152 103.400 172 94.400" stroke="#dcc697" strokeWidth="3" strokeDasharray="3.4 1.5" />
      <path d="M89 100C108 109 152 109 171 100" stroke="#8d7446" strokeWidth="4.4" />
      <path d="M89 99.400C108 108.400 152 108.400 171 99.400" stroke="#dcc697" strokeWidth="3" strokeDasharray="3.4 1.5" />
      <path d="M160 101C168 90 182 92 178 100C175 106 165 104 160 101C158 108 163 116 170 117M160 101C172 106 186 112 194 124" stroke="#cdb482" strokeWidth="2.2" />
    </g>
    <g className="yj-tag">
      <path d="M192 121L203 111H252C254 111 255 112 255 114V143C255 145 254 146 252 146H203L192 136Z" fill="#f6ecd8" />
      <path d="M192 121L203 111H252C254 111 255 112 255 114V116L205 117L194 127Z" fill="#fff" fillOpacity=".55" />
      <path d="M205 143H252" stroke="#cdb692" strokeWidth="1" strokeDasharray="3 2.4" />
      <circle cx="202" cy="128.500" r="3.6" fill="#b98f55" />
      <circle cx="202" cy="128.500" r="1.9" fill="#3a2a1a" />
      <text x="230" y="136" textAnchor="middle" className="yj-year">{year}</text>
    </g>
  </svg>
);

/** Shakes that follow a hand: how far the jar goes with it, and how hard that is on what is inside. */
const REACH = 46;
const HARD = 26;

export function YearJar({ year, dates, onShake }: { year: number; dates: YearDate[]; onShake: (jar: HTMLElement) => void }) {
  const jar = useRef<HTMLButtonElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const bits = useRef<Bit[]>([]);
  const wake = useRef<() => void>(() => {});
  const push = useRef({ x: 0, y: 0 });
  useRest(jar);

  useEffect(() => {
    const c = canvas.current;
    const g = c?.getContext?.("2d");
    if (!c || !g || typeof requestAnimationFrame !== "function") return;
    const rand = steps(seedOf(`jar ${year}`));
    const papers = dates.map((d) => paperFor(`${d.slip_key} ${d.day}`, d.kind));
    bits.current = fill(dates.length, rand);
    let raf = 0;
    let last = 0;
    let seen = false;
    let scale = 1;
    const size = () => {
      const w = c.clientWidth;
      if (!w) return;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      c.width = Math.round(w * dpr);
      c.height = Math.round((w * H * dpr) / W);
      scale = c.width / W;
      draw(g, bits.current, papers, scale);
    };
    const frame = (now: number) => {
      // Back after a pause, it goes on from where it was instead of leaping ahead.
      const dt = last ? Math.min(0.034, (now - last) / 1000) : 1 / 60;
      last = now;
      const moving = tumble(bits.current, dt, push.current);
      draw(g, bits.current, papers, scale);
      const held = push.current.x !== 0 || push.current.y !== 0;
      push.current.x *= 0.7;
      push.current.y *= 0.7;
      if (Math.abs(push.current.x) + Math.abs(push.current.y) < 20) push.current = { x: 0, y: 0 };
      raf = seen && (moving || held) ? requestAnimationFrame(frame) : 0;
      if (!raf) last = 0;
    };
    wake.current = () => {
      if (!raf && seen) raf = requestAnimationFrame(frame);
    };
    const io =
      typeof IntersectionObserver === "function"
        ? new IntersectionObserver((all) => {
            seen = all.some((s) => s.isIntersecting);
            wake.current();
          })
        : null;
    if (io) io.observe(c);
    else seen = true;
    size();
    wake.current();
    const watch = typeof ResizeObserver === "function" ? new ResizeObserver(size) : null;
    watch?.observe(c);
    return () => {
      cancelAnimationFrame(raf);
      io?.disconnect();
      watch?.disconnect();
      wake.current = () => {};
    };
  }, [dates, year]);

  const rattle = (strength: number) => {
    toss(bits.current, Math.random, strength);
    wake.current();
    const el = jar.current;
    if (!el) return;
    onShake(el);
    el.classList.remove("is-stirred");
    // Asked for its size, the browser starts the fireflies' flare again.
    void el.offsetWidth;
    el.classList.add("is-stirred");
  };

  const hand = useRef<{ id: number; x: number; y: number; px: number; py: number; t: number; vx: number; vy: number; moved: number } | null>(null);
  /** The click a shake ends with is not another tap. */
  const shook = useRef(false);
  const put = (x: number, y: number) => {
    if (jar.current) jar.current.style.transform = x || y ? `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px) rotate(${(x * 0.16).toFixed(2)}deg)` : "";
  };
  const soft = (d: number) => REACH * Math.tanh(d / 90);
  const letGo = () => {
    const h = hand.current;
    if (!h) return;
    hand.current = null;
    jar.current?.classList.remove("is-held");
    put(0, 0);
    if (h.moved > 60) {
      shook.current = true;
      setTimeout(() => (shook.current = false), 0);
      if (jar.current) onShake(jar.current);
    }
  };

  return (
    <button
      ref={jar}
      type="button"
      className="yj"
      aria-label={dates.length > 0 ? `Shake the jar: ${dates.length} folded ${dates.length === 1 ? "slip" : "slips"} in ${year}` : "Shake the empty jar"}
      onClick={() => {
        if (!shook.current) rattle(1);
      }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        hand.current = { id: e.pointerId, x: e.clientX, y: e.clientY, px: e.clientX, py: e.clientY, t: e.timeStamp, vx: 0, vy: 0, moved: 0 };
      }}
      onPointerMove={(e) => {
        const h = hand.current;
        if (!h || h.id !== e.pointerId) return;
        const dt = Math.max(4, e.timeStamp - h.t) / 1000;
        const vx = (e.clientX - h.px) / dt;
        const vy = (e.clientY - h.py) / dt;
        h.moved += Math.abs(e.clientX - h.px) + Math.abs(e.clientY - h.py);
        if (h.moved > 8 && !jar.current?.classList.contains("is-held")) {
          jar.current?.classList.add("is-held");
          e.currentTarget.setPointerCapture?.(e.pointerId);
        }
        // What is inside feels the jar change its speed, not the speed itself.
        const cap = (v: number) => Math.max(-7000, Math.min(7000, v));
        push.current = { x: cap(push.current.x + (vx - h.vx) * HARD * 0.5), y: cap(push.current.y + (vy - h.vy) * HARD * 0.5) };
        Object.assign(h, { px: e.clientX, py: e.clientY, t: e.timeStamp, vx, vy });
        put(soft(e.clientX - h.x), soft(e.clientY - h.y));
        wake.current();
      }}
      onPointerUp={letGo}
      onPointerCancel={letGo}
    >
      <span className="yj-glow" aria-hidden="true" />
      <Back />
      <canvas className="yj-papers" ref={canvas} aria-hidden="true" />
      <span className="yj-flies" aria-hidden="true">
        {FLIES.map(([x, y, s], i) => (
          <i key={i} style={{ left: `${x}%`, top: `${y}%`, "--s": `${s}s`, "--late": `${-i * 1.7}s` } as React.CSSProperties}>
            <b />
          </i>
        ))}
      </span>
      <Front year={year} />
    </button>
  );
}
