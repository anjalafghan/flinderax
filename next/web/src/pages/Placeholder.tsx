import type { ReactNode } from "react";

import { Eyebrow, Panel } from "@/components/ui/panel";

/** A place the new joy has not built yet: one bento card that says so. */
export function Placeholder({ place, children, embedded }: { place: string; children?: ReactNode; embedded?: boolean }) {
  const Heading = embedded ? "h2" : "h1";
  const card = (
    <Panel aria-labelledby="placeholder-h" className="surface-enter flex flex-col gap-3">
      <Eyebrow dot="muted">{place}</Eyebrow>
      <Heading id="placeholder-h" className="m-0 text-section-title text-foreground">
        Coming in the new joy
      </Heading>
      <p className="m-0 max-w-[60ch] text-body-md text-muted-foreground">
        This place is being rebuilt. The Date Jar is ready under Us.
      </p>
    </Panel>
  );
  // Inside a page that has its own <main>, only the card.
  if (embedded) return card;
  return (
    <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1200px] px-4 py-6 md:px-8 md:py-8">
      {card}
      {children}
    </main>
  );
}
