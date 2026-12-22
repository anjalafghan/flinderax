import { useEffect, useState } from "react";

import { inr } from "@/money/format";
import { lastSeen, remember } from "./last-seen";

const ROLL_MS = 900;

/**
 * An amount that shows its new value at once and lets you see it change: the digits that differ drop
 * in, and the difference ("−₹130") lifts off it. The text is always the real figure, in one piece.
 */
export function RollingMoney({ id, paise }: { id: string; paise: number }) {
  const [from, setFrom] = useState<number | null>(() => {
    const was = lastSeen<number>(id);
    return was !== undefined && was !== paise ? was : null;
  });
  const [now, setNow] = useState(paise);
  if (now !== paise) {
    setFrom(now);
    setNow(paise);
  }
  useEffect(() => {
    remember(id, paise);
    if (from === null) return;
    const t = setTimeout(() => setFrom(null), ROLL_MS);
    return () => clearTimeout(t);
  }, [id, paise, from]);

  const text = inr(paise);
  if (from === null) return <>{text}</>;
  // Lined up from the right, so the rupees compare with the rupees.
  const was = inr(from).padStart(text.length, " ").slice(-text.length);
  const by = paise - from;
  return (
    <span className="roll">
      <span className="roll-text">{text}</span>
      <span className="roll-digits" aria-hidden>
        {[...text].map((c, i) => (
          <span key={`${i}${c}`} className={c === was[i] ? undefined : "roll-in"} style={{ animationDelay: `${(text.length - i) * 18}ms` }}>
            {c}
          </span>
        ))}
      </span>
      <span className={`roll-by ${by < 0 ? "text-accent-red" : "text-accent-emerald"}`} aria-hidden data-by={`${by < 0 ? "−" : "+"}${inr(Math.abs(by))}`} />
    </span>
  );
}
