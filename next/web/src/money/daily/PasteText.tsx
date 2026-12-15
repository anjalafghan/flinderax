// Paste a bank text (an SMS or an email) and let the server read it (the old PasteAlert).
import { useId, useState, type FormEvent } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { inr, shortDate } from "../format";
import { categoryLabel } from "../transactions/categories";
import { useParseText, type ParseResult } from "./api";

/** What the server did with the text, in one sentence. */
function outcomeText(r: ParseResult): string {
  const t = r.transaction;
  if (r.status === "created" && t) {
    const sign = t.direction === "credit" ? "+" : "";
    return `Added: ${t.merchant ?? "Unknown"}, ${sign}${inr(t.amount_paise)} on ${shortDate(t.occurred_on)}, ${categoryLabel(t.category)}.`;
  }
  if (r.status === "created") return "Added.";
  if (r.status === "duplicate") return "Already recorded.";
  return "Couldn't read that text. Paste the whole bank message.";
}

export function PasteText() {
  const id = useId();
  const [text, setText] = useState("");
  const [result, setResult] = useState<ParseResult | null>(null);
  const parse = useParseText();
  const body = text.trim();

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!body) return;
    parse.submit({ text: body }, (r) => {
      setResult(r);
      if (r.status === "created") setText("");
    });
  };

  return (
    <Panel aria-labelledby={id} className="flex flex-col gap-3">
      <SectionHead id={id} title="Paste a bank text" />
      <form onSubmit={submit} className="flex flex-col gap-3">
        <textarea
          aria-label="Bank text"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setResult(null);
          }}
          rows={4}
          placeholder="Paste a bank SMS or email here"
          className="w-full rounded-[10px] border-0 bg-fill px-3.5 py-2 text-[17px] text-foreground transition-shadow placeholder:text-muted-foreground/80 focus-visible:shadow-[0_0_0_3px_hsl(var(--tint)/0.45)] focus-visible:outline-none md:text-[15px]"
        />
        <div className="flex flex-wrap items-center justify-end gap-2">
          {(text || result) && (
            <button
              type="button"
              className={cn(pillClass, "min-h-11")}
              onClick={() => {
                setText("");
                setResult(null);
              }}
            >
              Clear
            </button>
          )}
          <button type="submit" className={cn(pillClass, "min-h-11")} disabled={parse.isPending || !body}>
            {parse.isPending ? "Reading…" : "Read"}
          </button>
        </div>
      </form>
      {parse.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {parse.error.message}
        </p>
      )}
      {result && (
        <div role="status" className="surface-enter flex flex-col gap-1 rounded-input border border-separator bg-raised p-3 text-body-sm">
          <p className="m-0 font-semibold text-foreground">{outcomeText(result)}</p>
          {result.hint && <p className="m-0 text-foreground">{result.hint}</p>}
          {result.balance_updated && (
            <p className="m-0 text-muted-foreground">
              {result.balance_updated.account_name} balance is now {inr(result.balance_updated.balance_paise)}
            </p>
          )}
        </div>
      )}
    </Panel>
  );
}
