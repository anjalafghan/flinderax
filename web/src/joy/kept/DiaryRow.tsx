import { ChevronDown, Heart } from "lucide-react";

import { thumbOf } from "../photo";
import type { KeptView } from "./types";

/** One finished date as a line in the diary: its photo (or the keepsake made for it), name, day and hearts. A tap opens its full card. */
export function DiaryRow({ h, onOpen }: { h: KeptView; onOpen: () => void }) {
  return (
    <li id={`k${h.id}`} tabIndex={-1} className="k-row">
      <button type="button" className="k-row-b" aria-expanded={false} onClick={onOpen}>
        {h.photo_url ? (
          <img src={thumbOf(h.photo_url)} alt="" loading="lazy" className="k-row-p" />
        ) : h.made ? (
          <img src={h.made.still} alt="" loading="lazy" className="k-row-p k-row-made" />
        ) : (
          <span className="k-row-p k-row-none" aria-hidden="true">
            <Heart className="h-4 w-4" />
          </span>
        )}
        <span className="k-row-t">
          <strong>{h.title}</strong>
          <span>
            {h.day_label}
            {h.rating ? <span aria-label={`, ${h.rating} of 5`}> · {"♥".repeat(h.rating)}</span> : null}
          </span>
        </span>
        <ChevronDown aria-hidden className="h-4 w-4" />
      </button>
    </li>
  );
}
