import type { ReactNode } from "react";

/** A page's <main>. Sections are there from the first frame: nothing waits to scroll into view. */
export function PageMain({ className, children }: { className?: string; children: ReactNode }) {
  return <main className={className}>{children}</main>;
}
