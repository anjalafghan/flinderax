import { useState } from "react";
import { Link } from "react-router-dom";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { DuplicatePair, DuplicateSide } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useAnswerDuplicate, useDuplicates } from "./api";

const tall = cn(pillClass, "min-h-11");

/** What looks entered twice, one pair at a time. Nothing when nothing does. */
export function Duplicates() {
  const { data = [] } = useDuplicates();
  const [all, setAll] = useState(false);
  if (data.length === 0) return null;
  const shown = all ? data : data.slice(0, 1);
  return (
    <section id="duplicates" aria-labelledby="duplicates-h" className="flex scroll-mt-24 flex-col gap-3">
      <SectionHead id="duplicates-h" title="Entered twice?" note={`${data.length} to check`} />
      {shown.map((d) => (
        <Pair key={d.key} d={d} />
      ))}
      {shown.length < data.length && (
        <button type="button" className={cn(tall, "self-start")} onClick={() => setAll(true)}>
          Show {data.length - shown.length} more
        </button>
      )}
    </section>
  );
}

function Pair({ d }: { d: DuplicatePair }) {
  const answer = useAnswerDuplicate();
  return (
    <Panel as="article" aria-label={d.text} className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md font-semibold text-foreground wrap-anywhere">{d.text}</p>
      <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {d.sides.map((s, i) => (
          <li key={i}>
            <Side s={s} />
          </li>
        ))}
      </ul>
      {!d.remove && <p className="m-0 text-body-sm text-muted-foreground">If they are one thing, open one of them and take it out.</p>}
      <div className="flex flex-wrap gap-2">
        {d.remove && (
          <ConfirmButton className="min-h-11" disabled={answer.isPending} confirmLabel="Tap again to remove it" onConfirm={() => answer.submit({ key: d.key, choice: "remove" })}>
            {d.remove}
          </ConfirmButton>
        )}
        <button type="button" className={tall} disabled={answer.isPending} onClick={() => answer.submit({ key: d.key, choice: "both_real" })}>
          Both are real
        </button>
      </div>
      {answer.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {answer.error.message}
        </p>
      )}
    </Panel>
  );
}

function Side({ s }: { s: DuplicateSide }) {
  return (
    <Link to={s.to} className="flex min-h-11 items-center justify-between gap-3 py-2 text-foreground no-underline">
      <span className="flex min-w-0 flex-col">
        <span className="text-body-md wrap-anywhere">{s.name}</span>
        <span className="text-body-sm text-muted-foreground">{s.detail}</span>
      </span>
      <span aria-hidden className="shrink-0 text-muted-foreground">
        →
      </span>
    </Link>
  );
}
