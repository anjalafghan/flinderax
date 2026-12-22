import { useId, useState } from "react";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Labelled } from "@/components/ui/labelled";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { inr } from "@/money/format";
import { refusalField } from "@/services/api";
import type { RememberedPayee } from "@/services/generated";
import { cn } from "@/utils/cn";
import { paiseToInput } from "@/utils/money";
import { useForgetRule, useRules, useSetRule } from "./api";
import { categoryLabel } from "./categories";
import { CategoryOptions } from "./CategoryOptions";

const tall = cn(pillClass, "min-h-11 px-5");
const says = (r: RememberedPayee) =>
  r.category === "uncategorized" ? "Ask me each time" : `${categoryLabel(r.category)}${r.max_paise === null ? "" : `, up to ${inr(r.max_paise)}`}`;

function Edit({ r, onDone }: { r: RememberedPayee; onDone: () => void }) {
  const ids = useId();
  const set = useSetRule();
  const forget = useForgetRule();
  const [category, setCategory] = useState(r.category);
  const [upTo, setUpTo] = useState(r.max_paise === null ? "" : paiseToInput(r.max_paise));
  const at = refusalField(set.error);
  const error = set.error ?? forget.error;
  return (
    <form
      aria-label={`Change ${r.pattern}`}
      noValidate
      className="surface-enter flex flex-col gap-3 pb-3"
      onSubmit={(e) => {
        e.preventDefault();
        set.submit({ pattern: r.pattern, category, up_to: category === "uncategorized" ? "" : upTo.trim() }, onDone);
      }}
    >
      <Labelled id={`${ids}-c`} label="File it as" error={at === "category" ? set.error!.message : null}>
        {(p) => (
          <Select {...p} value={category} onChange={(e) => setCategory(e.target.value)}>
            <option value="uncategorized">Ask me each time</option>
            <CategoryOptions exclude={["uncategorized"]} />
          </Select>
        )}
      </Labelled>
      {category !== "uncategorized" && (
        <Labelled id={`${ids}-u`} label="Only up to (₹), if it matters" error={at === "up_to" ? set.error!.message : null}>
          {(p) => <MoneyInput {...p} value={upTo} onChange={(e) => setUpTo(e.target.value)} placeholder="Any amount" className="font-mono" />}
        </Labelled>
      )}
      {error && !at && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error.message}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={tall} disabled={set.isPending}>
          Save
        </button>
        <ConfirmButton className="min-h-11" confirmLabel="Tap again to forget" disabled={forget.isPending} onConfirm={() => forget.submit({ pattern: r.pattern }, onDone)}>
          Forget
        </ConfirmButton>
        <button type="button" className={tall} onClick={onDone}>
          Cancel
        </button>
      </div>
    </form>
  );
}

/** What joy files by itself, and where to change it. Payments already filed stay as they are. */
export function Remembered() {
  const { data = [] } = useRules();
  const [open, setOpen] = useState<string | null>(null);
  const [find, setFind] = useState("");
  if (data.length === 0) return null;
  const q = find.trim().toLowerCase();
  const shown = data.filter((r) => !q || r.pattern.includes(q) || says(r).toLowerCase().includes(q));
  return (
    <section aria-labelledby="remembered-h" className="flex flex-col gap-3">
      <SectionHead id="remembered-h" title="Payees joy remembers" note={String(data.length)} />
      <Panel as="div" className="flex flex-col gap-2">
        <p className="m-0 text-body-sm text-muted-foreground">New payments to these are filed by themselves. Changing one leaves past payments alone.</p>
        {data.length > 8 && <Input aria-label="Find a payee" type="search" placeholder="Find a payee" value={find} onChange={(e) => setFind(e.target.value)} />}
        <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {(q || open ? shown : shown.slice(0, 8)).map((r) => (
            <li key={r.pattern}>
              <button
                type="button"
                aria-expanded={open === r.pattern}
                className="flex min-h-11 w-full items-center justify-between gap-3 py-2 text-left"
                onClick={() => setOpen(open === r.pattern ? null : r.pattern)}
              >
                <span className="min-w-0 text-body-md text-foreground wrap-anywhere">{r.pattern}</span>
                <span className="shrink-0 text-right text-body-sm text-muted-foreground">{says(r)}</span>
              </button>
              {open === r.pattern && <Edit r={r} onDone={() => setOpen(null)} />}
            </li>
          ))}
        </ul>
        {!q && !open && data.length > 8 && <p className="m-0 text-body-sm text-muted-foreground">Showing 8 of {data.length}. Type a name to find another.</p>}
      </Panel>
    </section>
  );
}
