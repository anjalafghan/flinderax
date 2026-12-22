// "Music": turns the year's music box on and off. It says which it is, and remembers.
import { useEffect, useMemo, useState } from "react";

import type { YearDate } from "../api";
import { canPlay, hush, keep, leftOn, start, stop } from "./box";
import { tuneOf } from "./tune";

export function MusicButton({ dates }: { dates: YearDate[] }) {
  const [on, setOn] = useState(leftOn);
  const [playing, setPlaying] = useState(false);
  const tune = useMemo(() => tuneOf(dates), [dates]);

  // Left on last time, it starts with the first touch or key on the page.
  useEffect(() => {
    if (!on || playing) return;
    const begin = (e: Event) => {
      // The button itself is about to turn it off, or on.
      if (e.target instanceof Element && e.target.closest(".mb")) return;
      start(tune);
      setPlaying(true);
    };
    window.addEventListener("pointerup", begin, { once: true });
    window.addEventListener("keydown", begin, { once: true });
    return () => {
      window.removeEventListener("pointerup", begin);
      window.removeEventListener("keydown", begin);
    };
  }, [on, playing, tune]);

  useEffect(() => {
    const away = () => hush(document.visibilityState === "hidden");
    document.addEventListener("visibilitychange", away);
    return () => {
      document.removeEventListener("visibilitychange", away);
      stop();
    };
  }, []);

  if (!canPlay()) return null;
  const turn = () => {
    // Remembered as on but not heard yet: this touch is what it was waiting for.
    const next = !(on && playing);
    setOn(next);
    setPlaying(next);
    keep(next);
    if (next) start(tune);
    else stop();
  };
  return (
    <button type="button" className={`mb${playing ? " is-playing" : ""}`} aria-pressed={playing} onClick={turn}>
      <svg viewBox="0 0 40 40" aria-hidden="true">
        {/* the box, its drum of pins and the crank */}
        <path d="M6 17H31V31C31 32.500 30 33.500 28.500 33.500H8.500C7 33.500 6 32.500 6 31Z" fill="#a8321f" />
        <path d="M6 17H31V21H6Z" fill="#c9543c" />
        <circle cx="18.500" cy="26.500" r="4" fill="#f3d27a" />
        <path d="M18.500 24.400l.7 1.400 1.500.2-1.100 1 .3 1.600-1.400-.8-1.400.8.3-1.600-1.100-1 1.500-.2z" fill="#a8321f" />
        <g className="mb-crank">
          <path d="M31 25H35V19" fill="none" stroke="#c9a24b" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
          <circle cx="35" cy="17.500" r="2.4" fill="#f3d27a" />
        </g>
        <g className="mb-notes" fill="currentColor">
          <path d="M12 14V6.500L17 5V12.500A2 1.700 0 1 1 15.600 11V7.600L13.400 8.300V14A2 1.700 0 1 1 12 12.400Z" />
          <path d="M24 13V5L27.500 7.200L26.800 8.300L25.300 7.400V13A2 1.700 0 1 1 24 11.400Z" />
        </g>
      </svg>
      {playing ? "Music on" : "Music"}
    </button>
  );
}
