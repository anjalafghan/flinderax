import type { ReactNode } from "react";

import { Eyebrow, Panel } from "@/components/ui/panel";

/** A place the new joy has not built yet: one bento card that says so. */
export function Placeholder({ place, children }: { place: string; children?: ReactNode }) {
  return (
    <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1200px] px-4 py-6 md:px-8 md:py-8">
      <Panel aria-labelledby="placeholder-h" className="surface-enter flex flex-col gap-3">
        <Eyebrow dot="muted">{place}</Eyebrow>
        <h1 id="placeholder-h" className="m-0 text-section-title text-foreground">
          Coming in the new joy
        </h1>
        <p className="m-0 max-w-[60ch] text-body-md text-muted-foreground">
          This place is being rebuilt. The Date Jar is ready under Us.
        </p>
      </Panel>
      {children}
    </main>
  );
}
