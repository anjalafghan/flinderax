import { useState } from "react";
import { norm } from "../slips";

/** How many matches show under the box. */
const MOST = 8;

/**
 * "Pairs well with": type a few letters to find a slip and tap it to add it; the ones chosen are tags,
 * tapped to take off. (It was a tick box for every slip in the jar.)
 */
export function PairPicker({ options, chosen, onToggle }: { options: { value: string; label: string }[]; chosen: string[]; onToggle: (value: string) => void }) {
  const [text, setText] = useState("");
  const q = norm(text).trim();
  const found = q ? options.filter((o) => !chosen.includes(o.value) && norm(o.label).includes(q)) : [];
  const picked = options.filter((o) => chosen.includes(o.value));
  return (
    <div className="pair-pick">
      {picked.length > 0 && (
        <ul className="pair-tags" aria-label="Chosen">
          {picked.map((o) => (
            <li key={o.value}>
              <button type="button" className="btn" aria-label={`Take off ${o.label}`} onClick={() => onToggle(o.value)}>
                {o.label} <span aria-hidden="true">×</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <input
        type="search"
        aria-label="Find a slip to pair"
        placeholder="Type to find a slip"
        autoComplete="off"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          // Enter picks the first match, it never sends the form.
          if (e.key !== "Enter") return;
          e.preventDefault();
          if (found[0]) {
            onToggle(found[0].value);
            setText("");
          }
        }}
      />
      {q && (
        <div className="pair-list" role="group" aria-label="Matches">
          {found.slice(0, MOST).map((o) => (
            <button
              key={o.value}
              type="button"
              className="pair-opt"
              onClick={() => {
                onToggle(o.value);
                setText("");
              }}
            >
              {o.label}
            </button>
          ))}
          <p className="hint" role="status">
            {found.length === 0 ? "No other slip matches." : found.length > MOST ? `${found.length - MOST} more: keep typing` : ""}
          </p>
        </div>
      )}
    </div>
  );
}
