import { useState } from "react";

import { Input } from "@/components/ui/input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { StatementResult } from "@/services/generated";
import { useAccounts, useCards, useStatementUpload } from "./api";

/** The server's word for a file whose columns it can't place (a mapping screen is not ported). */
function said(message: string): string {
  return message === "needs_mapping" ? "joy can't read this file's columns. Download the Delimited (.txt) format." : message;
}

/**
 * Import an HDFC statement (the bank's Delimited .txt, or a .csv) for an account or a card. The file
 * goes to the server as it is: the server reads it, confirms bank texts and fills their notes.
 */
export function StatementImport() {
  const accounts = useAccounts();
  const cards = useCards();
  const upload = useStatementUpload();
  const [picked, setPicked] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [result, setResult] = useState<StatementResult | null>(null);
  const options = [
    ...(accounts.data ?? []).map((a) => ({ value: `account:${a.account_id}`, label: a.name })),
    ...(cards.data?.cards ?? []).map((c) => ({ value: `card:${c.card_id}`, label: c.card_name })),
  ];
  // The first account until one is picked.
  const target = picked || options[0]?.value || "";
  const send = () => {
    if (!file || !target) return;
    const form = new FormData();
    form.append("file", file, file.name);
    const [kind, id] = [target.slice(0, target.indexOf(":")), target.slice(target.indexOf(":") + 1)];
    form.append(kind === "card" ? "card_id" : "account_id", id);
    setResult(null);
    upload.submit(form, setResult);
  };
  return (
    <section aria-labelledby="statement-h" className="flex flex-col gap-3">
      <SectionHead id="statement-h" title="Import a statement" note="fills in notes" />
      <Panel as="div" className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <Select aria-label="Statement for" value={target} onChange={(e) => setPicked(e.target.value)} className="max-w-xs">
            {options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </Select>
          <Input
            type="file"
            aria-label="Statement file"
            accept=".txt,.csv"
            onChange={(e) => setFile(e.target.files?.[0] ?? null)}
            className="max-w-xs"
          />
          <button type="button" className={pillClass} disabled={upload.isPending || !file || !target} onClick={send}>
            Import
          </button>
        </div>
        {result && (
          <div role="status" className="surface-enter flex flex-col gap-0.5">
            <p className="m-0 text-body-md text-foreground">
              {result.added} new, {result.upgraded} matched to bank texts, {result.duplicates} already here
            </p>
            <p className="m-0 text-body-sm text-muted-foreground">
              {result.notes_added} notes added, {result.filed_by_note} filed as Dates by their note
            </p>
          </div>
        )}
        {upload.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {said(upload.error.message)}
          </p>
        )}
      </Panel>
    </section>
  );
}
