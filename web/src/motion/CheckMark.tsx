import { Check } from "lucide-react";
import type { ReactNode } from "react";

/** No mount animation, including when a completed week is reopened. */
export function CheckMark({ done, children }: { done: boolean; children?: ReactNode }) {
  return <span className="joy-mark" data-done={done} aria-hidden>
    <span>{children}</span>
    <Check size={16} />
  </span>;
}
