import type { ReactNode } from "react";

import { cn } from "@/utils/cn";

/**
 * The top of a page, as on iOS and macOS: a large title, an optional line under it, and the
 * page's main action on the trailing edge.
 */
export function PageTitle({
  title,
  sub,
  action,
  className,
}: {
  title: ReactNode;
  sub?: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <header className={cn("flex flex-wrap items-end justify-between gap-x-6 gap-y-3", className)}>
      <div className="min-w-0">
        <h1 className="large-title m-0">{title}</h1>
        {sub && <p className="page-sub">{sub}</p>}
      </div>
      {action && <div className="flex shrink-0 items-center gap-2">{action}</div>}
    </header>
  );
}
