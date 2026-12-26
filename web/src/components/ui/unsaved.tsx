import type { ReactNode } from "react";

/** The other things a sheet can do. They wait while the form beside them has unsaved changes, so none are lost. */
export function OtherActions({ waiting, children }: { waiting: boolean; children: ReactNode }) {
  return (
    <fieldset disabled={waiting} className="flex min-w-0 flex-col items-start gap-4 border-0 border-t border-solid border-separator p-0 pt-4">
      {waiting && <p className="m-0 text-body-sm text-muted-foreground">Save what you changed first.</p>}
      {children}
    </fieldset>
  );
}
