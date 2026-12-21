// Bank texts joy couldn't read, kept 30 days (the old UnrecognizedInbox). Each is a payment missing
// from the plan until it is added by hand; Dismiss once it is (or when it isn't a payment).
import { useId, useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { instant } from "../format";
import { useDismissUnread, useUnread, type InboxItem } from "./api";

/** "2026-12-12T06:00:00Z" -> "12 Dec", in the phone's own day. */
const dayOf = (rfc3339: string) => instant(rfc3339).split(",")[0]!;

function UnreadRow({ item, onGone }: { item: InboxItem; onGone: () => void }) {
  const dismiss = useDismissUnread();
  return (
    <li className="flex items-start justify-between gap-3 py-3">
      <div className="flex min-w-0 flex-col gap-1">
        <span className="text-label-sm text-muted-foreground">{dayOf(item.received_at)}</span>
        <span className="break-words text-body-sm text-foreground">{item.text}</span>
        {dismiss.error && (
          <span role="alert" className="text-body-sm text-accent-red">
            {dismiss.error.message}
          </span>
        )}
      </div>
      <button
        type="button"
        className={cn(pillClass, "min-h-11")}
        aria-label={`Dismiss: ${item.text}`}
        disabled={dismiss.isPending}
        onClick={() => dismiss.submit({ alert_id: item.alert_id }, onGone)}
      >
        Dismiss
      </button>
    </li>
  );
}

export function UnreadTexts() {
  const id = useId();
  const inbox = useUnread();
  // Gone at once on success, before the refreshed list comes back.
  const [gone, setGone] = useState<ReadonlySet<string>>(new Set());
  const items = (inbox.data?.items ?? []).filter((i) => !gone.has(i.alert_id));
  if (items.length === 0) return null;
  return (
    <Panel id="texts" aria-labelledby={id} className="flex flex-col gap-2 scroll-mt-24">
      <SectionHead id={id} title={`${items.length} ${items.length === 1 ? "text" : "texts"} joy couldn't read`} />
      <p className="m-0 text-body-sm text-muted-foreground">These payments aren't in your plan yet. Add each one by hand, then dismiss it.</p>
      <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {items.map((i) => (
          <UnreadRow key={i.alert_id} item={i} onGone={() => setGone((s) => new Set(s).add(i.alert_id))} />
        ))}
      </ul>
    </Panel>
  );
}
