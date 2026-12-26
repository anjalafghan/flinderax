// The categories a transaction can be filed under: the server's one list (`rules::categories`),
// generated into `services/generated.ts`, in the order the pickers show them.

import { CATEGORIES as LIST, CATEGORY_GROUPS } from "@/services/generated";

export { CATEGORY_GROUPS };

/** Every category: its key (`value`), label and group (null for money that is not spending). */
export const CATEGORIES: readonly { value: string; label: string; group: string | null }[] = LIST.map((c) => ({ value: c.key, label: c.label, group: c.group }));

/** "personal_care" -> "Personal care"; an unknown word as it is. */
export const categoryLabel = (value: string) => CATEGORIES.find((c) => c.value === value)?.label ?? value;

/** The Dates filter: Dates spending and travel for a date. */
export const isDates = (category: string) => category === "dates" || category === "date_travel";

/** The three kinds of travel, kept apart (S7-T4): the commute, my own, and travel for a date. */
export const TRAVEL = ["office_travel", "travel", "date_travel"] as const;

/** A ride of some kind: filed, or suggested, as one of the travels. */
export const isTravel = (category: string | null | undefined) => !!category && (TRAVEL as readonly string[]).includes(category);
