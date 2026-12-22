import { Plus } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { useLocation } from "react-router-dom";

import { pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";

/**
 * A form that opens only when asked for: a page is for reading, so its add and edit forms wait behind
 * one button ("Add income"), which reads "Close" while the form is open. `children` gets `close`, to
 * call once a save has landed. `id` opens it from a link (`#new-account`).
 */
export function AskForm({
  label,
  id,
  startOpen = false,
  plus = true,
  className,
  children,
}: {
  label: string;
  id?: string;
  startOpen?: boolean;
  /** A plus before the label; off for a form that changes something ("Change targets"). */
  plus?: boolean;
  className?: string;
  children: (close: () => void) => ReactNode;
}) {
  const panel = useId();
  const { hash, key } = useLocation();
  const linked = !!id && hash === `#${id}`;
  const [open, setOpen] = useState(startOpen || linked);
  // Every visit through its link opens it, a second one too.
  const [seen, setSeen] = useState(key);
  if (key !== seen) {
    setSeen(key);
    if (linked) setOpen(true);
  }
  return (
    <div id={id} className={cn("flex scroll-mt-24 flex-col items-start gap-4", className)}>
      <button type="button" className={cn(pillClass, "px-4")} aria-expanded={open} aria-controls={panel} onClick={() => setOpen(!open)}>
        {!open && plus && <Plus aria-hidden className="h-4 w-4" />}
        {open ? "Close" : label}
      </button>
      <div id={panel} hidden={!open} className="w-full">
        {open && <div className="surface-enter">{children(() => setOpen(false))}</div>}
      </div>
    </div>
  );
}
