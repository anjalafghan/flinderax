import { Link } from "react-router-dom";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { Panel, pillClass } from "@/components/ui/panel";
import type { DuplicatePair, DuplicateSide } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useAnswerDuplicate } from "./api";

const tall = cn(pillClass, "min-h-11");

/** Two things that look like one, entered twice. */
export function DuplicateAsk({ d }: { d: DuplicatePair }) {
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
