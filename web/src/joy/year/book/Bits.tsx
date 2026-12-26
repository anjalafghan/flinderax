// Small things from the craft drawer: what holds a page together and what fills its corners. All drawn here.
import type { CSSProperties } from "react";

import type { Bit } from "./scrap";


const PEN = { fill: "none", stroke: "#2b1d12", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;
const STAR = "M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3 6.1 20.6l1.3-6.6L2.5 9.4l6.6-.8z";
const HEART = "M12 21s-8.5-5.4-10.6-10.3C-.2 6.4 2.7 1.5 7.2 1.5c2.2 0 3.8 1.1 4.8 2.7 1-1.6 2.6-2.7 4.8-2.7 4.5 0 7.4 4.9 5.8 9.2C20.5 15.6 12 21 12 21z";

/** A pressed flower, dried flat and a little faded, under a strip of tape. */
const Sprig = () => (
  <svg viewBox="0 0 80 150">
    <path d="M40 146C36 110 46 78 40 22" fill="none" stroke="#7d8a55" strokeWidth="2.4" strokeLinecap="round" />
    <g fill="#93a067" stroke="#76834e" strokeWidth=".8">
      <path d="M39 112C22 110 14 98 12 86c14 1 24 10 27 26zM42 92c14-3 22-14 24-27-14 2-23 12-24 27zM40 70C27 69 20 60 18 49c12 1 20 9 22 21z" />
    </g>
    <g fill="#c98a93" stroke="#a96873" strokeWidth=".7">
      {[0, 60, 120, 180, 240, 300].map((r) => (
        <path key={r} d="M41 24c-6-6-6-14 0-20 6 6 6 14 0 20z" transform={`rotate(${r} 41 24)`} />
      ))}
      <path d="M58 58c-5-4-5-10-1-14 5 3 6 9 1 14zM19 44c-5-3-6-9-3-13 5 3 6 8 3 13z" />
    </g>
    <circle cx="41" cy="24" r="4" fill="#c9a24b" />
    <path d="M22 118l38 8-2 12-38-8z" fill="#efe4c8" fillOpacity=".86" />
  </svg>
);

const ART: Record<Bit, React.ReactNode> = {
  sprig: <Sprig />,
  stars: (
    <svg viewBox="0 0 90 70">
      <g fill="#e3b52b" stroke="#2b1d12" strokeWidth="1.3" strokeLinejoin="round">
        <path d={STAR} transform="translate(4 24) scale(1.5) rotate(-12 12 12)" />
        <path d={STAR} transform="translate(46 4) scale(1.05) rotate(14 12 12)" />
        <path d={STAR} transform="translate(58 38) scale(.8)" />
      </g>
    </svg>
  ),
  loop: (
    <svg viewBox="0 0 110 60">
      <path {...PEN} d="M4 40C24 12 48 8 52 26c3 14-18 20-19 6C32 14 66 10 100 30M100 30l-11-9M100 30l-13 5" />
    </svg>
  ),
  hearts: (
    <svg viewBox="0 0 90 60">
      <g fill="none" stroke="#b3261e" strokeWidth="1.7">
        <path d={HEART} transform="translate(4 20) scale(1.3) rotate(-14 12 12)" fill="#b3261e" />
        <path d={HEART} transform="translate(42 6) scale(1.05) rotate(10 12 12)" />
        <path d={HEART} transform="translate(64 32) scale(.75)" fill="#e79a94" />
      </g>
    </svg>
  ),
  // where a cup stood
  ring: (
    <svg viewBox="0 0 120 120">
      <g fill="none" stroke="#8a5a2b">
        <path d="M60 10a50 50 0 1 1-34 13" strokeWidth="4" strokeOpacity=".3" />
        <path d="M27 24A50 50 0 0 1 96 26" strokeWidth="1.6" strokeOpacity=".34" />
        <circle cx="60" cy="60" r="45.5" strokeWidth="1.4" strokeOpacity=".22" />
        <path d="M104 74a46 46 0 0 1-40 34" strokeWidth="6" strokeOpacity=".2" />
      </g>
      <circle cx="112" cy="104" r="3.4" fill="#8a5a2b" fillOpacity=".28" />
    </svg>
  ),
  washi: (
    <svg viewBox="0 0 150 40">
      <path d="M3 6l144-3-3 6 3 6-3 6 3 6-144 4 3-7-3-6 3-6z" fill="#e8a7a0" fillOpacity=".88" />
      <g stroke="#fff" strokeOpacity=".6" strokeWidth="5">
        <path d="M22 32L42 5M50 31L70 5M78 30L98 4M106 29l20-25" />
      </g>
    </svg>
  ),
  stitch: (
    <svg viewBox="0 0 150 30">
      <path d="M4 18c24-12 40 10 66 0s44-10 76 2" fill="none" stroke="#a8321f" strokeWidth="2.6" strokeDasharray="9 6" strokeLinecap="round" />
    </svg>
  ),
  sun: (
    <svg viewBox="0 0 70 70">
      <g {...PEN} stroke="#c0672a">
        <circle cx="35" cy="35" r="12" fill="#f3c85e" />
        <path d="M35 8v9M35 53v9M8 35h9M53 35h9M16 16l6 6M48 48l6 6M54 16l-6 6M22 48l-6 6" />
      </g>
    </svg>
  ),
  petals: (
    <svg viewBox="0 0 90 70">
      <g fill="#d99aa0" stroke="#b8747d" strokeWidth=".7">
        <path d="M14 40c-4-12 4-22 16-24 1 13-4 22-16 24zM48 24c4-10 14-13 23-9-3 10-12 14-23 9zM50 60c-2-9 4-16 13-17 1 9-4 15-13 17z" />
      </g>
    </svg>
  ),
};

/** One of them, stuck at `x`,`y` (% of the page), `w` wide (% of its width). */
export const Stuck = ({ bit, x, y, w, turn }: { bit: Bit; x: number; y: number; w: number; turn: number }) => (
  <span className="sc-bit" aria-hidden="true" style={{ "--x": x, "--y": y, "--w": w, "--turn": turn } as CSSProperties}>
    {ART[bit]}
  </span>
);

export const Clip = () => (
  <svg className="sc-clip" viewBox="0 0 30 74" aria-hidden="true">
    <path d="M8 22v34a7 7 0 0 0 14 0V14a10 10 0 0 0-20 0v44a13 13 0 0 0 26 0V24" transform="translate(-.5 2)" fill="none" stroke="#5d5c66" strokeWidth="3.4" strokeLinecap="round" />
    <path d="M7.4 22v34a7 7 0 0 0 14 0V14a10 10 0 0 0-20 0v44" transform="translate(-.5 1.4)" fill="none" stroke="#d9d8e0" strokeWidth="1.2" strokeLinecap="round" />
  </svg>
);

/** The rubber stamp we ink on every date. */
export const DayStamp = ({ day, ink }: { day: string; ink: string }) => {
  const [d, m] = day.split(" ");
  return (
    <svg viewBox="0 0 100 100" aria-hidden="true" style={{ color: ink }}>
      <g fill="none" stroke="currentColor">
        <circle cx="50" cy="50" r="46" strokeWidth="3.4" strokeDasharray="70 2 44 1.4 90 3" />
        <circle cx="50" cy="50" r="38" strokeWidth="1.5" strokeDasharray="60 2 30 3" />
      </g>
      <g fill="currentColor" textAnchor="middle" fontFamily='"Space Mono", ui-monospace, monospace' fontWeight="700">
        <text x="50" y="56" fontSize="32">{d}</text>
        <text x="50" y="75" fontSize="16" letterSpacing="2">{m?.toUpperCase()}</text>
        <text x="50" y="27" fontSize="9.5" letterSpacing="1.4">KEPT</text>
      </g>
    </svg>
  );
};
