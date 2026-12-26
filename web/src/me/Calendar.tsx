import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { useCalendarLink, useNewCalendarLink } from "./api";

/**
 * Calendar: a private link any calendar app can subscribe to (people's dates without names, card
 * bills and the weekly check; `rules::reminders`). A new link stops the old one at once, so it asks.
 */
export function Calendar() {
  const link = useCalendarLink();
  const fresh = useNewCalendarLink();
  const [asking, setAsking] = useState(false);
  const [copied, setCopied] = useState(false);
  const copy = () => {
    if (!link.data) return;
    void navigator.clipboard?.writeText(link.data.url).then(
      () => setCopied(true),
      () => setCopied(false),
    );
  };
  return (
    <section aria-labelledby="calendar-h" className="flex flex-col gap-3">
      <SectionHead className="sr-only" id="calendar-h" title="Calendar" />
      <Panel as="div" className="flex flex-col gap-3">
        <p className="m-0 text-body-md text-foreground">
          Subscribe to this link in your calendar app to see people's dates (without names), card bills and the weekly check.
        </p>
        {asking ? (
          <div className="surface-enter flex flex-col gap-2">
            <p className="m-0 text-body-sm text-foreground">The old link stops working: any calendar using it needs the new one.</p>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                className={pillClass}
                disabled={fresh.isPending}
                onClick={() => {
                  setAsking(false);
                  setCopied(false);
                  fresh.submit();
                }}
              >
                Yes, make a new link
              </button>
              <button type="button" className={pillClass} onClick={() => setAsking(false)}>
                Keep the old link
              </button>
            </div>
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            <button type="button" className={pillClass} disabled={!link.data || fresh.isPending} onClick={copy}>
              Copy the calendar link
            </button>
            <button type="button" className={pillClass} disabled={fresh.isPending} onClick={() => setAsking(true)}>
              Make a new calendar link
            </button>
            {copied && (
              <span role="status" className="text-body-sm text-muted-foreground">
                Copied
              </span>
            )}
          </div>
        )}
        {(link.error ?? fresh.error) && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {(link.error ?? fresh.error)?.message}
          </p>
        )}
      </Panel>
    </section>
  );
}
