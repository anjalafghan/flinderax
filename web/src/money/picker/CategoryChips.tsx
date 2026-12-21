import { useState } from "react";

import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { cn } from "@/utils/cn";
import { CATEGORIES, TRAVEL, categoryLabel, isTravel } from "../transactions/categories";
import { CategoryOptions } from "../transactions/CategoryOptions";

/** The categories one tap reaches after the suggestion (the rest are under "More…"). */
export const PRESETS = ["food", "groceries", "shopping", "travel", "bills", "health", "rent", "other"] as const;

const chip = cn(pillClass, "min-h-11 px-4");
const inverted = "bg-foreground text-background hover:bg-foreground";

/**
 * One tap files a payee under a category (borrow A10). The suggestion comes first ("Office travel?"
 * when the server suggests it, else what the row is filed under now), then 8 presets, then "More…"
 * for the full list, tags under their group. For a ride (filed or suggested as one of the travels:
 * a cab, a rickshaw, a bus, a train), Office travel, My travel and Date travel come first (S7-T5).
 * The row's own category is the pressed chip.
 */
export function CategoryChips({
  name,
  current,
  suggested,
  pending = false,
  onPick,
}: {
  /** The payee, for the labels. */
  name: string;
  current: string;
  suggested: string | null;
  pending?: boolean;
  onPick: (category: string) => void;
}) {
  const [more, setMore] = useState(false);
  const real = current !== "uncategorized" ? current : null;
  const first = suggested && suggested !== current ? suggested : real;
  const lead: string[] = isTravel(first) ? [...TRAVEL] : first ? [first] : [];
  const list = [...lead, ...PRESETS.filter((p) => !lead.includes(p))];
  return (
    <div className="flex flex-col gap-2">
      <div role="group" aria-label={`Categories for ${name}`} className="flex flex-wrap gap-2">
        {list.map((c) => {
          const pressed = c === current;
          return (
            <button key={c} type="button" className={cn(chip, pressed && inverted)} aria-pressed={pressed} disabled={pending} onClick={() => onPick(c)}>
              {c === suggested && !pressed ? `${categoryLabel(c)}?` : categoryLabel(c)}
            </button>
          );
        })}
        <button type="button" className={chip} aria-expanded={more} onClick={() => setMore(!more)}>
          More…
        </button>
      </div>
      {more && (
        <Select aria-label={`Category for ${name}`} value={current} disabled={pending} onChange={(e) => onPick(e.target.value)} className="w-full">
          {/* A category this list doesn't know is still shown as it is. */}
          {!CATEGORIES.some((c) => c.value === current) && <option value={current}>{categoryLabel(current)}</option>}
          <CategoryOptions />
        </Select>
      )}
    </div>
  );
}
