// The string of lights over our year: real glass bulbs on a wire that goes from one side of the page to the
// other, with more of them out of focus behind. They come on one after another, breathe a little and sway.
import { useRef, type CSSProperties } from "react";

import { useRest } from "./useRest";
import { BULBS, nails, wirePath } from "./wire";

/** The ones far behind, out of focus: across, down (%), size (px) and how bright. */
const FAR = [
  [6, 20, 46, 0.2], [15, 66, 30, 0.26], [27, 34, 58, 0.14], [38, 74, 34, 0.22], [47, 26, 42, 0.18], [58, 62, 62, 0.13], [66, 40, 28, 0.26], [77, 72, 48, 0.17], [86, 30, 36, 0.24], [95, 60, 56, 0.15],
] as const;

export function Lights() {
  const string = useRef<HTMLDivElement>(null);
  useRest(string);
  return (
    <div className="yl" ref={string} aria-hidden="true">
      <svg width="0" height="0" className="y-defs">
        <defs>
          <linearGradient id="yl-cap" x1="0" x2="1">
            <stop offset="0" stopColor="#1d2a22" />
            <stop offset=".35" stopColor="#5b7364" />
            <stop offset="1" stopColor="#16201a" />
          </linearGradient>
          <radialGradient id="yl-glass" cx=".5" cy=".5" r=".62">
            <stop offset="0" stopColor="#fffdf0" />
            <stop offset=".34" stopColor="#ffe9ae" />
            <stop offset=".7" stopColor="#ffc35a" />
            <stop offset="1" stopColor="#e08a2c" />
          </radialGradient>
          <symbol id="yl-off" viewBox="0 0 24 44">
            <path d="M12 0V6" stroke="#2c352f" strokeWidth="2.4" />
            <path d="M12 13C6 15 3.500 21 3.500 27C3.500 35 8 40 12 43C16 40 20.500 35 20.500 27C20.500 21 18 15 12 13Z" fill="#cbb58c" fillOpacity=".34" stroke="#efe3c6" strokeOpacity=".45" strokeWidth=".8" />
            <path d="M7 5H17L16.400 15H7.600Z" fill="url(#yl-cap)" />
            <path d="M7 8.500H17M7.300 11.500H16.700" stroke="#0e1511" strokeOpacity=".6" />
          </symbol>
          <symbol id="yl-on" viewBox="0 0 24 44">
            <path d="M12 13C6 15 3.500 21 3.500 27C3.500 35 8 40 12 43C16 40 20.500 35 20.500 27C20.500 21 18 15 12 13Z" fill="url(#yl-glass)" />
            <path d="M9.500 16V24L10.800 28L12 23.500L13.200 28L14.500 24V16" fill="none" stroke="#fff" strokeWidth="1.1" strokeLinejoin="round" />
            <path d="M6.400 24C6.200 20.500 7.400 18.400 9 17" fill="none" stroke="#fff" strokeOpacity=".9" strokeWidth="1.3" strokeLinecap="round" />
            <path d="M7 5H17L16.400 15H7.600Z" fill="url(#yl-cap)" />
            <path d="M7 8.500H17M7.300 11.500H16.700" stroke="#0e1511" strokeOpacity=".6" />
            <path d="M8 14.600H16" stroke="#ffd68a" strokeOpacity=".8" />
          </symbol>
        </defs>
      </svg>
      <span className="yl-wash" />
      {FAR.map(([x, y, size, o], i) => (
        <i key={i} className="yl-far" style={{ left: `${x}%`, top: `${y}%`, width: size, height: size, opacity: o }} />
      ))}
      <svg className="yl-wire" viewBox="0 0 1000 100" preserveAspectRatio="none">
        <path d={wirePath} />
        <path d={wirePath} />
      </svg>
      {nails.map((n) => (
        <i key={n.x} className="yl-nail" style={{ left: `${n.x * 100}%`, top: `${n.y * 100}%` }} />
      ))}
      {BULBS.map((b, i) => (
        <span key={i} className="yl-at" style={{ left: `${b.x * 100}%`, top: `${b.y * 100}%`, "--i": i, "--late": `${-((i * 37) % 50) / 10}s`, "--long": `${4.2 + ((i * 13) % 20) / 10}s` } as CSSProperties}>
          <span className="yl-hang">
            <svg className="yl-bulb">
              <use href="#yl-off" />
            </svg>
            <span className="yl-lit">
              <i className="yl-halo" />
              <svg className="yl-bulb">
                <use href="#yl-on" />
              </svg>
            </span>
          </span>
        </span>
      ))}
    </div>
  );
}
