import { useState, type ReactNode } from "react";

/** The first `first` of a long list, and a button for the rest: `children` draws the list it is given. */
export function MoreList<T>({ items, first, what, children }: { items: T[]; first: number; what: string; children: (shown: T[]) => ReactNode }) {
  const [all, setAll] = useState(false);
  const cut = !all && items.length > first;
  return (
    <>
      {children(cut ? items.slice(0, first) : items)}
      {cut && (
        <p style={{ margin: "14px 0 0" }}>
          <button type="button" className="btn" onClick={() => setAll(true)}>
            Show all {items.length}
            <span className="visually-hidden"> {what}</span>
          </button>
        </p>
      )}
    </>
  );
}
