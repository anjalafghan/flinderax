import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { Recurring } from "@/services/generated";
import { SaveAnyway } from "../SaveAnyway";
import { useAddSuggestion, useDismissSuggestion, useRestoreSuggestions, useSuggestions } from "./api";

function Row({ s }: { s: Recurring }) {
  const add = useAddSuggestion();
  const dismiss = useDismissSuggestion();
  const busy = add.isPending || dismiss.isPending;
  const error = add.error ?? dismiss.error;
  return (
    <li className="flex flex-col gap-2 px-4 py-3 md:flex-row md:items-center md:justify-between md:px-6">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="truncate text-body-md text-foreground" title={s.label}>
          {s.label}
        </span>
        <span className="font-mono text-body-sm tabular-nums text-muted-foreground">{s.note}</span>
        {s.by_hand && <span className="text-body-sm text-muted-foreground">{s.by_hand}</span>}
        {error && <span className="text-body-sm text-accent-red">{error.message}</span>}
      </div>
      <div className="flex shrink-0 flex-wrap gap-2">
        <SaveAnyway write={add} />
        {!s.by_hand && (
          <button
            type="button"
            className={pillClass}
            disabled={busy}
            aria-label={`Add ${s.label} as a fixed payment`}
            onClick={() => add.submit({ merchant: s.merchant })}
          >
            Add as fixed payment
          </button>
        )}
        <button
          type="button"
          className={pillClass}
          disabled={busy}
          aria-label={`${s.label} is not a subscription`}
          onClick={() => dismiss.submit({ merchant: s.merchant })}
        >
          Dismiss
        </button>
      </div>
    </li>
  );
}

/** Repeating payments the server spotted in the debits that are not fixed payments yet. */
export function Spotted() {
  const { data } = useSuggestions();
  const restore = useRestoreSuggestions();
  if (!data) return null;
  return (
    <Panel aria-labelledby="spotted-h" className="flex flex-col gap-3">
      <SectionHead id="spotted-h" as="h3" title="Possible subscriptions" note={`${data.spotted.length} spotted`} />
      {data.spotted.length > 0 ? (
        <ul aria-label="Repeating payments spotted" className="-mx-4 m-0 list-none divide-y divide-separator p-0 md:-mx-6">
          {data.spotted.map((s) => (
            <Row key={s.merchant} s={s} />
          ))}
        </ul>
      ) : (
        <p className="m-0 text-body-sm text-muted-foreground">Nothing new spotted.</p>
      )}
      {data.dismissed > 0 && (
        <div>
          <button type="button" className={pillClass} disabled={restore.isPending} onClick={() => restore.submit({})}>
            Bring back {data.dismissed} dismissed
          </button>
        </div>
      )}
    </Panel>
  );
}
