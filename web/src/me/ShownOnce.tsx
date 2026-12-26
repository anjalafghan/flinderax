import { useState } from "react";

import { pillClass } from "@/components/ui/panel";

/**
 * A secret shown the one time the server hands it out, with Copy and Done. Done drops it: the
 * caller keeps it only in its own state and clears it on `onDone`.
 */
export function ShownOnce({ what, value, onDone }: { what: "token" | "key"; value: string; onDone: () => void }) {
  const [copied, setCopied] = useState(false);
  const copy = () =>
    void navigator.clipboard?.writeText(value).then(
      () => setCopied(true),
      () => {},
    );
  return (
    <div role="status" className="surface-enter flex flex-col gap-2 rounded-card border border-foreground bg-raised p-3">
      <p className="m-0 text-body-md text-foreground">Copy this {what} now: it is shown only once.</p>
      <code className="block break-all font-code text-body-sm text-foreground select-all">{value}</code>
      <div className="flex flex-wrap gap-2">
        <button type="button" className={pillClass} onClick={copy}>
          {copied ? "Copied" : "Copy"}
        </button>
        <button type="button" className={pillClass} onClick={onDone}>
          Done
        </button>
      </div>
    </div>
  );
}
