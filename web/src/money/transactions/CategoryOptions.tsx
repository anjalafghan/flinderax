import { CATEGORIES, CATEGORY_GROUPS } from "./categories";

/**
 * The `<option>`s of a category select, tags under their group (S7-T4), then the money that is not
 * spending, then "Uncategorised". `exclude` leaves keys out (a payee is never filed as a transfer).
 */
export function CategoryOptions({ exclude = [] }: { exclude?: readonly string[] }) {
  const shown = CATEGORIES.filter((c) => !exclude.includes(c.value));
  const rest = shown.filter((c) => c.group === null && c.value !== "uncategorized");
  const unfiled = shown.find((c) => c.value === "uncategorized");
  return (
    <>
      {CATEGORY_GROUPS.map((g) => {
        const tags = shown.filter((c) => c.group === g.key);
        return (
          tags.length > 0 && (
            <optgroup key={g.key} label={g.label}>
              {tags.map((c) => (
                <option key={c.value} value={c.value}>
                  {c.label}
                </option>
              ))}
            </optgroup>
          )
        );
      })}
      {rest.length > 0 && (
        <optgroup label="Not spending">
          {rest.map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </optgroup>
      )}
      {unfiled && <option value={unfiled.value}>{unfiled.label}</option>}
    </>
  );
}
