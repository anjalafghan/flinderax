import { useState, type FormEvent } from "react";
import { useParams } from "react-router-dom";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { BackLink, Chip, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Retry } from "@/components/ui/retry";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { toast } from "@/components/ui/toast";
import { Input } from "@/components/ui/input";
import { PageTitle } from "@/components/ui/page-title";
import { Select } from "@/components/ui/select";
import type { PersonOut } from "@/services/generated";
import { MoneyInput } from "@/components/ui/money-input";
import { inr, shortDate } from "@/money/format";
import { ApiError } from "@/services/api";
import { dueWords, usePerson, usePeopleWrite } from "./api";
import { CATCH_UP_KINDS, CIRCLES, kindLabel } from "./words";

type Write = ReturnType<typeof usePeopleWrite<Record<string, unknown>>>;

/** A form's save: the same write, with "Saved" once it has landed. */
async function saved(write: Write, url: string, body: Record<string, unknown>): Promise<boolean> {
  const ok = await write.send(url, body);
  if (ok) toast.success("Saved");
  return ok;
}

const KINDS = ["birthday", "anniversary", "remembrance", "other"] as const;

function Edit({ out, write }: { out: PersonOut; write: Write }) {
  const [name, setName] = useState(out.person.name);
  const [every, setEvery] = useState(out.person.every_days?.toString() ?? "");
  const [circle, setCircle] = useState(out.person.circle);
  const [note, setNote] = useState(out.person.note);
  const save = (e: FormEvent) => {
    e.preventDefault();
    void saved(write, "/api/people/update", { person_id: out.person.person_id, name, every_days: every ? Number(every) : null, circle, note });
  };
  return (
    <Panel as="div">
      <form onSubmit={save} className="flex flex-wrap items-end gap-3">
        <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
          Name
          <Input value={name} onChange={(e) => setName(e.target.value)} maxLength={80} />
        </label>
        <label className="flex w-40 flex-col gap-1 text-label-sm text-muted-foreground">
          Catch up every (days)
          <Input inputMode="numeric" value={every} onChange={(e) => setEvery(e.target.value.replace(/\D/g, ""))} />
        </label>
        <label className="flex w-40 flex-col gap-1 text-label-sm text-muted-foreground">
          Circle
          <Select value={circle} onChange={(e) => setCircle(e.target.value)}>
            {CIRCLES.map((c) => (
              <option key={c.key} value={c.key}>
                {c.label}
              </option>
            ))}
          </Select>
        </label>
        <label className="flex min-w-40 basis-full flex-col gap-1 text-label-sm text-muted-foreground">
          Note
          <Input value={note} onChange={(e) => setNote(e.target.value)} maxLength={400} />
        </label>
        <button type="submit" className={pillClass} disabled={write.isPending}>
          Save
        </button>
      </form>
    </Panel>
  );
}

type DateRow = PersonOut["dates"][number];

/** The add form, or (with `editing`) the same form pre-filled to change one date. */
function DateForm({ out, write, editing }: { out: PersonOut; write: Write; editing?: DateRow }) {
  const [kind, setKind] = useState<string>(editing?.kind ?? "birthday");
  const [label, setLabel] = useState(editing?.label ?? "");
  const [month, setMonth] = useState(editing ? String(editing.month) : "");
  const [day, setDay] = useState(editing ? String(editing.day) : "");
  const [year, setYear] = useState(editing?.year != null ? String(editing.year) : "");
  const [remind, setRemind] = useState(editing ? String(editing.remind_days) : "7");
  const save = async (e: FormEvent) => {
    e.preventDefault();
    const body = {
      ...(editing ? { date_id: editing.date_id } : { person_id: out.person.person_id }),
      kind,
      label: label.trim(),
      month: Number(month),
      day: Number(day),
      year: year ? Number(year) : null,
      remind_days: remind ? Number(remind) : 7,
    };
    if (await saved(write, editing ? "/api/people/dates/update" : "/api/people/dates/create", body)) {
      if (!editing) {
        setLabel("");
        setMonth("");
        setDay("");
        setYear("");
        setRemind("7");
      }
    }
  };
  const num = (set: (v: string) => void) => (e: { target: { value: string } }) => set(e.target.value.replace(/\D/g, ""));
  const form = (
    <form onSubmit={save} aria-label={editing ? `Edit ${editing.kind}` : "Add a date"} className="flex flex-wrap items-end gap-3">
      <label className="flex w-40 flex-col gap-1 text-label-sm text-muted-foreground">
        Kind
        <Select value={kind} onChange={(e) => setKind(e.target.value)}>
          {KINDS.map((k) => (
            <option key={k} value={k}>
              {k}
            </option>
          ))}
        </Select>
      </label>
      <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
        Label (optional)
        <Input value={label} onChange={(e) => setLabel(e.target.value)} maxLength={80} />
      </label>
      <label className="flex w-20 flex-col gap-1 text-label-sm text-muted-foreground">
        Day
        <Input inputMode="numeric" value={day} onChange={num(setDay)} />
      </label>
      <label className="flex w-20 flex-col gap-1 text-label-sm text-muted-foreground">
        Month
        <Input inputMode="numeric" value={month} onChange={num(setMonth)} />
      </label>
      <label className="flex w-24 flex-col gap-1 text-label-sm text-muted-foreground">
        Year (if known)
        <Input inputMode="numeric" value={year} onChange={num(setYear)} />
      </label>
      <label className="flex w-36 flex-col gap-1 text-label-sm text-muted-foreground">
        Remind N days before
        <Input inputMode="numeric" value={remind} onChange={num(setRemind)} />
      </label>
      <button type="submit" className={pillClass} disabled={write.isPending || !day || !month || Number(remind) > 60}>
        {editing ? "Save date" : "Add date"}
      </button>
    </form>
  );
  if (!editing) return form;
  return (
    <div className="flex flex-col gap-3">
      {form}
      <div>
        <ConfirmButton className="min-h-11" disabled={write.isPending} confirmLabel="Delete this date?" onConfirm={() => void write.send("/api/people/dates/delete", { date_id: editing.date_id })}>
          Delete<span className="sr-only"> {editing.kind}</span>
        </ConfirmButton>
      </div>
    </div>
  );
}

function Dates({ out, write }: { out: PersonOut; write: Write }) {
  return (
    <section aria-labelledby="dates-h" className="flex flex-col gap-3">
      <SectionHead id="dates-h" title="Dates" />
      <Panel as="div" className="flex flex-col gap-3">
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {out.dates.map((d) => (
            <li key={d.date_id} className="flex flex-col gap-3 border-b border-separator pb-4 text-body-md">
              <span>
                {d.kind}{d.label && ` (${d.label})`} · {shortDate(d.next_on)}
                {d.turns != null && ` (turns ${d.turns})`}
              </span>
              <DateForm out={out} write={write} editing={d} />
            </li>
          ))}
          {out.dates.length === 0 && <li className="text-body-md text-muted-foreground">No dates yet.</li>}
        </ul>
        <DateForm out={out} write={write} />
      </Panel>
    </section>
  );
}

function Facts({ out, write }: { out: PersonOut; write: Write }) {
  const [text, setText] = useState("");
  const add = async (e: FormEvent) => {
    e.preventDefault();
    if (text.trim() && (await saved(write, "/api/people/facts/create", { person_id: out.person.person_id, text }))) setText("");
  };
  return (
    <section aria-labelledby="facts-h" className="flex flex-col gap-3">
      <SectionHead id="facts-h" title="Remember" />
      <Panel as="div" className="flex flex-col gap-3">
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {out.facts.map((f) => (
            <li key={f.fact_id} className="flex flex-wrap items-center justify-between gap-3 text-body-md text-foreground">
              <span>{f.text}</span>
              <ConfirmButton className="min-h-11" disabled={write.isPending} confirmLabel="Delete this fact?" aria-label={`Delete ${f.text}`} onConfirm={() => void write.send("/api/people/facts/delete", { fact_id: f.fact_id })}>
                Delete
              </ConfirmButton>
            </li>
          ))}
          {out.facts.length === 0 && <li className="text-body-md text-muted-foreground">Nothing yet.</li>}
        </ul>
        <form onSubmit={add} className="flex flex-wrap items-end gap-3">
          <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
            Something to remember
            <Input value={text} onChange={(e) => setText(e.target.value)} maxLength={400} />
          </label>
          <button type="submit" className={pillClass} disabled={write.isPending}>
            Add
          </button>
        </form>
      </Panel>
    </section>
  );
}

function Followups({ out, write }: { out: PersonOut; write: Write }) {
  const [text, setText] = useState("");
  const [due, setDue] = useState("");
  const add = async (e: FormEvent) => {
    e.preventDefault();
    if (text.trim() && (await saved(write, "/api/people/followups/create", { person_id: out.person.person_id, text, due_on: due || null }))) {
      setText("");
      setDue("");
    }
  };
  return (
    <section aria-labelledby="followups-h" className="flex flex-col gap-3">
      <SectionHead id="followups-h" title="Follow up" />
      <Panel as="div" className="flex flex-col gap-3">
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {out.followups.map((f) => (
            <li key={f.followup_id} className="flex flex-wrap items-center justify-between gap-3 text-body-md text-foreground">
              <span className={f.done_on ? "text-muted-foreground line-through" : undefined}>
                {f.text}
                {f.due_on && !f.done_on && <span className="text-muted-foreground"> · by {shortDate(f.due_on)}</span>}
              </span>
              <span className="flex gap-2">
                <button
                  type="button"
                  className={pillClass}
                  aria-label={`${f.done_on ? "Undo" : "Done"}: ${f.text}`}
                  onClick={() => void write.send(f.done_on ? "/api/people/followups/undo" : "/api/people/followups/done", { followup_id: f.followup_id })}
                >
                  {f.done_on ? "Undo" : "Done"}
                </button>
                <ConfirmButton className="min-h-11" disabled={write.isPending} confirmLabel="Delete this follow-up?" aria-label={`Delete: ${f.text}`} onConfirm={() => void write.send("/api/people/followups/delete", { followup_id: f.followup_id })}>
                  Delete
                </ConfirmButton>
              </span>
            </li>
          ))}
          {out.followups.length === 0 && <li className="text-body-md text-muted-foreground">Nothing to follow up.</li>}
        </ul>
        <form onSubmit={add} className="flex flex-wrap items-end gap-3">
          <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
            What to follow up
            <Input value={text} onChange={(e) => setText(e.target.value)} maxLength={400} />
          </label>
          <label className="flex w-44 flex-col gap-1 text-label-sm text-muted-foreground">
            By (optional)
            <Input type="date" value={due} onChange={(e) => setDue(e.target.value)} />
          </label>
          <button type="submit" className={pillClass} disabled={write.isPending}>
            Add follow-up
          </button>
        </form>
      </Panel>
    </section>
  );
}

function LogCatchUp({ out, write }: { out: PersonOut; write: Write }) {
  const [kind, setKind] = useState("call");
  const [on, setOn] = useState("");
  const [cost, setCost] = useState("");
  const [note, setNote] = useState("");
  const add = async (e: FormEvent) => {
    e.preventDefault();
    const body: Record<string, unknown> = { person_id: out.person.person_id, kind };
    if (on) body.on = on;
    if (cost.trim()) body.cost = cost.trim();
    if (note.trim()) body.note = note.trim();
    if (await saved(write, "/api/people/caught-up", body)) {
      setOn("");
      setCost("");
      setNote("");
    }
  };
  return (
    <form aria-label="Log a catch-up" onSubmit={add} className="flex flex-wrap items-end gap-3">
      <label className="flex w-44 flex-col gap-1 text-label-sm text-muted-foreground">
        How
        <Select value={kind} onChange={(e) => setKind(e.target.value)}>
          {CATCH_UP_KINDS.map((k) => (
            <option key={k.key} value={k.key}>
              {k.label}
            </option>
          ))}
        </Select>
      </label>
      <label className="flex w-44 flex-col gap-1 text-label-sm text-muted-foreground">
        Day
        <Input type="date" value={on} onChange={(e) => setOn(e.target.value)} />
      </label>
      <label className="flex w-36 flex-col gap-1 text-label-sm text-muted-foreground">
        Cost (₹, optional)
        <MoneyInput value={cost} onChange={(e) => setCost(e.target.value)} />
      </label>
      <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
        Note (optional)
        <Input value={note} onChange={(e) => setNote(e.target.value)} maxLength={400} />
      </label>
      <button type="submit" className={pillClass} disabled={write.isPending}>
        Log catch-up
      </button>
    </form>
  );
}

function CatchUps({ out, write }: { out: PersonOut; write: Write }) {
  return (
    <section aria-labelledby="catch-ups-h" className="flex flex-col gap-3">
      <SectionHead id="catch-ups-h" title="Recent catch-ups" />
      <Panel as="div" className="flex flex-col gap-3">
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {out.catch_ups.map((c) => (
            <li key={c.catch_up_id} className="flex flex-wrap items-center justify-between gap-3 text-body-md text-foreground">
              <span className="flex flex-col">
                <span>
                  {shortDate(c.on_day)}
                  {kindLabel(c.kind) && ` · ${kindLabel(c.kind)}`}
                  {c.cost_paise != null && <span className="font-mono"> · {inr(c.cost_paise)}</span>}
                </span>
                {c.note && <span className="text-body-sm text-muted-foreground">{c.note}</span>}
              </span>
              <ConfirmButton className="min-h-11" disabled={write.isPending} confirmLabel="Undo this catch-up?" aria-label={`Undo catch-up on ${shortDate(c.on_day)}`} onConfirm={() => void write.send("/api/people/caught-up/undo", { catch_up_id: c.catch_up_id })}>
                Undo
              </ConfirmButton>
            </li>
          ))}
          {out.catch_ups.length === 0 && <li className="text-body-md text-muted-foreground">None yet.</li>}
        </ul>
        <LogCatchUp out={out} write={write} />
      </Panel>
    </section>
  );
}

/** One person: when they are due, their dates, what to remember, follow-ups and recent catch-ups. */
export default function Person() {
  const { id = "" } = useParams();
  const q = usePerson(id);
  const write = usePeopleWrite<Record<string, unknown>>();
  const out = q.data;
  const chip = out ? dueWords(out.person.due_in_days) : null;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <BackLink to="/people">People</BackLink>
      {!out && q.isPending && <CardsSkeleton label="Loading person" />}
      {!out && q.error &&
        (q.error instanceof ApiError && q.error.status === 404 ? (
          <Panel role="alert">Couldn't find that person.</Panel>
        ) : (
          <Retry message="Couldn't load this person." onRetry={() => void q.refetch()} />
        ))}
      {out && (
        <>
          <PageTitle
            title={out.person.name}
            sub={chip && <Chip>{chip}</Chip>}
            action={
              <button type="button" className={pillClass} disabled={write.isPending} onClick={() => void write.send("/api/people/caught-up", { person_id: out.person.person_id })}>
                Caught up
              </button>
            }
          />
          {write.error && (
            <p role="alert" className="m-0 text-body-sm text-accent-red">
              {write.error.message}
            </p>
          )}
          <Dates out={out} write={write} />
          <Facts out={out} write={write} />
          <Followups out={out} write={write} />
          <CatchUps out={out} write={write} />
          <Edit key={`${out.person.name}-${out.person.every_days}-${out.person.circle}-${out.person.note}`} out={out} write={write} />
          <div className="border-t border-separator pt-4">
            {out.person.archived ? (
              <button type="button" className={pillClass} disabled={write.isPending} onClick={() => void write.send("/api/people/unarchive", { person_id: out.person.person_id })}>
                Restore
              </button>
            ) : (
              <ConfirmButton className="min-h-11" disabled={write.isPending} confirmLabel="Archive this person?" onConfirm={() => void write.send("/api/people/archive", { person_id: out.person.person_id })}>
                Archive
              </ConfirmButton>
            )}
          </div>
        </>
      )}
    </main>
  );
}
