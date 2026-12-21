import { useState } from "react";

import { Input } from "@/components/ui/input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { StatementResult } from "@/services/generated";
import type { StatementPreview } from "./StatementMapping";
import { ApiError } from "@/services/api";
import { useAccounts, useCards, useStatementUpload, useWrite } from "./api";
import { type MappingDraft, MappingForm } from "./StatementMapping";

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
  const preview = useWrite<FormData, StatementPreview>("/api/ingest/statement/preview");
  const [mapping, setMapping] = useState<StatementPreview | null>(null);
  const form = (extra?: MappingDraft) => {
    if (!file || !target) return null;
    const f = new FormData();
    f.append("file", file, file.name);
    const [kind, id] = [target.slice(0, target.indexOf(":")), target.slice(target.indexOf(":") + 1)];
    f.append(kind === "card" ? "card_id" : "account_id", id);
    if (extra) {
      f.append("mapping", JSON.stringify(extra.mapping));
      if (extra.saveProfile) {
        f.append("save_profile", "true");
        f.append("label", extra.label);
      }
    }
    return f;
  };
  const send = () => {
    const f = form();
    if (!f) return;
    setResult(null);
    setMapping(null);
    upload.submit(f, setResult);
  };
  const needsMapping = upload.error instanceof ApiError && upload.error.data !== null && (upload.error.data as { error?: string }).error === "needs_mapping";
  const chooseColumns = () => {
    const f = form();
    if (f) preview.submit(f, setMapping);
  };
  const sendMapped = (draft: MappingDraft) => {
    const f = form(draft);
    if (!f) return;
    setResult(null);
    upload.submit(f, (r) => {
      setResult(r);
      setMapping(null);
    });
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
            {needsMapping ? "joy can't read this file's columns on its own." : said(upload.error.message)}
          </p>
        )}
        {needsMapping && !mapping && (
          <div>
            <button type="button" className={pillClass} disabled={preview.isPending} onClick={chooseColumns}>
              Choose the columns
            </button>
          </div>
        )}
        {preview.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {preview.error.message}
          </p>
        )}
        {mapping && <MappingForm preview={mapping} pending={upload.isPending} onSubmit={sendMapped} onCancel={() => setMapping(null)} />}
      </Panel>
    </section>
  );
}
