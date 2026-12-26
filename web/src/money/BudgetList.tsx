import { useEffect, useRef, useState, type ReactNode } from "react";
import { pillClass } from "@/components/ui/panel";

/** Keep long lists short at first. Scrolling to the end reveals another batch without a tap. */
export function BudgetList<T>({ rows, children, className, label }: {
  rows: T[];
  children: (row: T, i: number) => ReactNode;
  className: string;
  label: string;
}) {
  const [limit, setLimit] = useState(12);
  const more = useRef<HTMLButtonElement>(null);
  const hasMore = rows.length > limit;
  useEffect(() => {
    if (!more.current || !window.IntersectionObserver) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) setLimit(limit + 12);
    });
    observer.observe(more.current);
    return () => observer.disconnect();
  }, [limit, hasMore]);
  return (
    <>
      <ul aria-label={label} className={className}>
        {rows.slice(0, limit).map(children)}
      </ul>
      {hasMore && (
        <button ref={more} type="button" className={pillClass} onClick={() => setLimit(limit + 12)}>
          Show more
        </button>
      )}
    </>
  );
}
