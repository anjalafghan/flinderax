// Bank texts joy couldn't read, kept 30 days (the old UnrecognizedInbox). Each is a payment missing
// from the plan until it is added by hand; Dismiss once it is (or when it isn't a payment).
import { Panel, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { instant } from "../format";
import { useDismissUnread, type InboxItem } from "./api";

/** "2026-12-12T06:00:00Z" -> "12 Dec", in the phone's own day. */
const dayOf = (rfc3339: string) => instant(rfc3339).split(",")[0]!;

/** One text joy couldn't read. */
export function UnreadAsk({ item }: { item: InboxItem }) {
  const dismiss = useDismissUnread();
  return (
    <Panel as="article" className="surface-enter flex flex-col items-start gap-3">
      <p className="m-0 text-body-md font-semibold text-foreground">Joy couldn't read this text from {dayOf(item.received_at)}</p>
      <p className="m-0 break-words text-body-md text-foreground">{item.text}</p>
      <p className="m-0 text-body-sm text-muted-foreground">If it was a payment, add it by hand under Spending, then dismiss it.</p>
      <button type="button" className={cn(pillClass, "min-h-11")} aria-label={`Dismiss: ${item.text}`} disabled={dismiss.isPending} onClick={() => dismiss.submit({ alert_id: item.alert_id })}>
        Dismiss
      </button>
      {dismiss.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {dismiss.error.message}
        </p>
      )}
    </Panel>
  );
}
