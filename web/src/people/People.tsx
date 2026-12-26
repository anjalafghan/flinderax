import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState, type FormEvent } from "react";
import { Link } from "react-router-dom";

import { AskForm } from "@/components/ui/ask-form";
import { Chip, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { PageTitle } from "@/components/ui/page-title";
import type { PersonRow } from "@/services/generated";
import { shortDate } from "@/money/format";
import { dueWords, usePeople, usePeopleWrite } from "./api";
import { CIRCLES } from "./words";

export function AddPerson({ onDone }: { onDone: () => void }) {
  const write = usePeopleWrite<{ name: string; every_days: number | null; circle: string; note?: string }>();
  const [name, setName] = useState("");
  const [every, setEvery] = useState("");
  const [circle, setCircle] = useState("other");
  const [note, setNote] = useState("");
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    if (await write.send("/api/people/create", { name, every_days: every ? Number(every) : null, circle, ...(note.trim() ? { note: note.trim() } : {}) })) {
      onDone();
    }
  };
  return (
    <Panel as="div">
      <form aria-label="Add a person" onSubmit={submit} className="flex flex-wrap items-end gap-3">
        <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
          Name
          <Input value={name} onChange={(e) => setName(e.target.value)} maxLength={80} />
        </label>
        <label className="flex w-40 flex-col gap-1 text-label-sm text-muted-foreground">
          Catch up every (days)
          <Input inputMode="numeric" value={every} onChange={(e) => setEvery(e.target.value.replace(/\D/g, ""))} placeholder="30" />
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
          Note (optional)
          <Input value={note} onChange={(e) => setNote(e.target.value)} maxLength={400} />
        </label>
        <button type="submit" className={pillClass} disabled={write.isPending}>
          Add person
        </button>
      </form>
      {write.error && (
        <p role="alert" className="m-0 mt-2 text-body-sm text-accent-red">
          {write.error.message}
        </p>
      )}
    </Panel>
  );
}

function Row({ p }: { p: PersonRow }) {
  const write = usePeopleWrite<{ person_id: string }>();
  const chip = p.archived ? null : dueWords(p.due_in_days);
  return (
    <Panel as="li" className="surface-enter flex flex-wrap items-center justify-between gap-3">
      <div className="flex min-w-0 flex-col gap-1">
        <Link to={`/people/${p.person_id}`} className="flex min-h-11 items-center text-card-title text-foreground no-underline hover:underline">
          {p.name}
        </Link>
        <span className="text-body-sm text-muted-foreground">{p.last_contact_on ? `Last caught up ${shortDate(p.last_contact_on)}` : "Not caught up yet"}</span>
        {p.note && <span className="text-body-sm text-muted-foreground">{p.note}</span>}
      </div>
      <div className="flex items-center gap-2">
        {chip && <Chip shade={p.status === "overdue" ? 1 : "raised"}>{chip}</Chip>}
        {p.archived ? (
          <button type="button" className={pillClass} disabled={write.isPending} onClick={() => void write.send("/api/people/unarchive", { person_id: p.person_id })}>
            Restore
          </button>
        ) : (
          <button type="button" className={pillClass} aria-label={`Caught up with ${p.name}`} disabled={write.isPending} onClick={() => void write.send("/api/people/caught-up", { person_id: p.person_id })}>
            Caught up
          </button>
        )}
      </div>
    </Panel>
  );
}

/** People: who is due a catch-up, one tap to log it, and what to nudge about. */
export default function People() {
  const q = usePeople();
  const list = q.data?.people ?? [];
  const live = list.filter((p) => !p.archived);
  const archived = list.filter((p) => p.archived);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <PageTitle title="People" sub="Who to catch up with, and what to remember." />
      {q.error && <Panel role="alert">{q.error.message}</Panel>}
      {q.isPending && <CardsSkeleton label="Loading people" rows={[2, 2]} />}
      {q.data && q.data.nudges.length > 0 && (
        <section aria-labelledby="nudges-h" className="flex flex-col gap-3">
          <SectionHead id="nudges-h" title="Nudges" />
          <ul className="m-0 flex list-none flex-col gap-2 p-0">
            {q.data.nudges.map((n, i) => (
              <Panel as="li" key={`${n.kind}-${n.person_id}-${i}`} className="text-body-md text-foreground">
                <Link to={`/people/${n.person_id}`} className="text-foreground no-underline hover:underline">
                  {n.text}
                </Link>
              </Panel>
            ))}
          </ul>
        </section>
      )}
      {q.data && q.data.upcoming.length > 0 && (
        <section aria-labelledby="upcoming-h" className="flex flex-col gap-3">
          <SectionHead id="upcoming-h" title="Coming up" />
          <ul className="m-0 flex list-none flex-col gap-2 p-0">
            {q.data.upcoming.map((d) => (
              <Panel as="li" key={d.date_id} className="flex items-center justify-between gap-3 text-body-md text-foreground">
                <Link to={`/people/${d.person_id}`} className="text-foreground no-underline hover:underline">
                  {d.name} · {d.label || d.kind}
                  {d.turns != null && ` (turns ${d.turns})`}
                </Link>
                <span className="text-body-sm text-muted-foreground">{d.days_away === 0 ? "today" : `${shortDate(d.next_on)} · in ${d.days_away} ${d.days_away === 1 ? "day" : "days"}`}</span>
              </Panel>
            ))}
          </ul>
        </section>
      )}
      <AskForm label="Add a person">{(close) => <AddPerson onDone={close} />}</AskForm>
      {q.data && live.length === 0 && (
        <Panel>
          <p className="m-0 text-body-md text-muted-foreground">No one yet. Add someone you want to keep in touch with.</p>
        </Panel>
      )}
      {CIRCLES.map((c) => {
        const group = live.filter((p) => p.circle === c.key);
        if (group.length === 0) return null;
        return (
          <section key={c.key} aria-labelledby={`circle-${c.key}-h`} className="flex flex-col gap-3">
            <SectionHead id={`circle-${c.key}-h`} title={c.label} note={group.length} />
            <ul className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
              {group.map((p) => (
                <Row key={p.person_id} p={p} />
              ))}
            </ul>
          </section>
        );
      })}
      {archived.length > 0 && (
        <section aria-labelledby="archived-h" className="flex flex-col gap-3">
          <SectionHead id="archived-h" title="Archived" />
          <ul className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
            {archived.map((p) => (
              <Row key={p.person_id} p={p} />
            ))}
          </ul>
        </section>
      )}
    </main>
  );
}
