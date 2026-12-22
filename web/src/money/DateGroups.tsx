import { useState } from "react";
import { Link } from "react-router-dom";

import { Input } from "@/components/ui/input";
import { Chip, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { ApiError } from "@/services/api";
import type { ConfirmOut, DateGroup, GroupDate, GroupTxn } from "@/services/generated";
import { useConfirmGroup, useDateGroups, useSkipGroup } from "./api";
import { dayRange, inr, shortDate } from "./format";
import { todayIst } from "@/utils/day";

/** A confirm that landed: what the page says until the next one. */
type Done = ConfirmOut & { title: string };

/**
 * "Was this one date?": Dates payments on one or two days in a row, asked once. Without Dates the
 * read is refused, and the section shows nothing (M15).
 */
export function DateGroups() {
  const q = useDateGroups();
  const [done, setDone] = useState<Done | null>(null);
  const groups = q.data?.groups ?? [];
  // Each question is a long form, so one is asked at a time.
  const [all, setAll] = useState(false);
  const shown = all ? groups : groups.slice(0, 1);
  if (groups.length === 0 && !done) return null;
  return (
    <section aria-labelledby="date-groups-h" className="flex flex-col gap-3">
      <SectionHead id="date-groups-h" title="Was this one date?" note={groups.length > 0 ? `${groups.length} to answer` : undefined} />
      {done && <DoneLine done={done} />}
      {shown.map((g) => (
        <Group key={`${g.first_day}-${g.rows.map((r) => r.txn_id).join(",")}`} g={g} onDone={setDone} />
      ))}
      {shown.length < groups.length && (
        <button type="button" className={`${pillClass} self-start md:min-h-11`} onClick={() => setAll(true)}>
          Show {groups.length - shown.length} more
        </button>
      )}
    </section>
  );
}

function DoneLine({ done }: { done: Done }) {
  return (
    <Panel role="status" className="surface-enter flex flex-wrap items-center justify-between gap-2">
      <div className="flex min-w-0 flex-col gap-0.5">
        <p className="m-0 text-body-md text-foreground">
          Linked {done.linked} {done.linked === 1 ? "payment" : "payments"} to “{done.title}”. Date total {inr(done.total_paise)}.
        </p>
        {done.replaced_cost_paise != null && (
          <p className="m-0 text-body-sm text-muted-foreground">It replaces the {inr(done.replaced_cost_paise)} typed for it.</p>
        )}
      </div>
      <Link to={`/joy/kept#k${done.history_id}`} className={pillClass}>
        See it in Kept
      </Link>
    </Panel>
  );
}

/** Which date the payments go to: one offered by its history id, or a new one. */
type Target = { kind: "kept"; id: number } | { kind: "new" };

function Group({ g, onDone }: { g: DateGroup; onDone: (d: Done) => void }) {
  const confirm = useConfirmGroup();
  const skip = useSkipGroup();
  // Dates rows start ticked, card rows unticked (D5); of one payment recorded twice, only one.
  const [ticked, setTicked] = useState<Set<string>>(() => firstTicks(g.rows));
  // A date already kept on these days is the likely one; otherwise a new date.
  const [target, setTarget] = useState<Target>(g.dates[0] ? { kind: "kept", id: g.dates[0].history_id } : { kind: "new" });
  const [showOthers, setShowOthers] = useState(false);
  const [title, setTitle] = useState(g.title);
  const [place, setPlace] = useState("");
  const [day, setDay] = useState(g.first_day);
  const twinOf = new Map([...g.rows, ...g.card_rows].flatMap((r) => (r.twin_of ? [[r.txn_id, r.twin_of] as const] : [])));
  const toggle = (id: string) =>
    setTicked((t) => {
      const n = new Set(t);
      if (n.has(id)) n.delete(id);
      else {
        n.add(id);
        // A hand-typed card row and its bank text are one payment: ticking one unticks the other (M-1).
        const twin = twinOf.get(id);
        if (twin) n.delete(twin);
      }
      return n;
    });
  // In the order offered: Dates rows, then card rows.
  const payments = [...g.rows, ...g.card_rows].filter((r) => ticked.has(r.txn_id));
  const ids = payments.map((r) => r.txn_id);
  const others = g.other_dates ?? [];
  const selected = target.kind === "kept" ? [...g.dates, ...others].find((d) => d.history_id === target.id) : undefined;
  const eligible = (d: GroupDate) => !d.only_for_day || payments.every((r) => r.day === d.only_for_day);
  const name = target.kind === "kept" ? (selected?.title ?? "") : title.trim();
  const pending = confirm.isPending || skip.isPending;
  const yes = () =>
    confirm.submit(target.kind === "kept" ? { txn_ids: ids, history_id: target.id } : { txn_ids: ids, title: name, on: day || g.first_day, ...(place.trim() ? { place: place.trim() } : {}) },
      (out) =>
      onDone({ ...out, title: name }),
    );
  const no = () => skip.submit({ txn_ids: [...g.rows, ...g.card_rows].map((r) => r.txn_id) });
  const error = confirm.error ?? skip.error;
  const n = g.rows.length;
  const radio = `group-${g.first_day}-${g.rows[0]?.txn_id ?? ""}`;
  const dateOption = (d: GroupDate) => (
    <label key={d.history_id} className="flex min-h-11 items-center gap-2 text-body-md text-foreground md:min-h-8">
      <input
        type="radio"
        name={radio}
        className="accent-foreground"
        checked={selected === d}
        disabled={!eligible(d)}
        onChange={() => setTarget({ kind: "kept", id: d.history_id })}
      />
      <Chip>{shortDate(d.day)}</Chip>
      <span className="min-w-0 wrap-anywhere">
        Part of “{d.title}”
        {d.typed_cost_paise != null && <span className="block text-body-sm text-muted-foreground">Replaces the {inr(d.typed_cost_paise)} typed for it</span>}
        {d.only_for_day && !eligible(d) && <span className="block text-body-sm text-muted-foreground">Select only payments from {shortDate(d.only_for_day)}</span>}
      </span>
    </label>
  );
  return (
    <Panel as="article" className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md font-semibold text-foreground">
        {n} Dates {n === 1 ? "payment" : "payments"} on {dayRange(g.first_day, g.last_day)}, {inr(g.total_paise)}
      </p>
      <ul className="m-0 flex list-none flex-col gap-1 p-0">
        {g.rows.map((r) => (
          <Row key={r.txn_id} r={r} on={ticked.has(r.txn_id)} toggle={toggle} />
        ))}
      </ul>
      {g.card_rows.length > 0 && (
        <fieldset className="m-0 flex flex-col gap-1 border-0 p-0">
          <legend className="mb-1 p-0 text-body-sm text-muted-foreground">Card payments those days (cards carry no note): were any part of it?</legend>
          <ul className="m-0 flex list-none flex-col gap-1 p-0">
            {g.card_rows.map((r) => (
              <Row key={r.txn_id} r={r} on={ticked.has(r.txn_id)} toggle={toggle} />
            ))}
          </ul>
        </fieldset>
      )}
      <fieldset className="m-0 flex min-w-0 flex-col gap-2 border-0 p-0">
        <legend className="mb-1 p-0 text-label-sm uppercase tracking-wider text-muted-foreground">Which date</legend>
        {g.dates.map(dateOption)}
        {others.length > 0 && (
          <button type="button" className={`${pillClass} self-start`} aria-expanded={showOthers} onClick={() => setShowOthers(!showOthers)}>
            {showOthers ? "Hide other dates" : "Show dates on other days"}
          </button>
        )}
        {others.filter((d) => showOthers || d === selected).map(dateOption)}
        <div className="flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2 text-body-md text-foreground">
            <input type="radio" name={radio} className="accent-foreground" checked={target.kind === "new"} onChange={() => setTarget({ kind: "new" })} />A new date
          </label>
          {target.kind === "new" && (
            <Input aria-label="Name of the date" value={title} maxLength={80} onChange={(e) => setTitle(e.target.value)} className="max-w-xs" />
          )}
        </div>
        {target.kind === "new" && (
          <div className="flex flex-wrap items-center gap-2">
            <Input aria-label="Place (optional)" placeholder="Where? (optional)" value={place} maxLength={80} onChange={(e) => setPlace(e.target.value)} className="max-w-xs" />
            <Input aria-label="Day it happened" type="date" value={day} max={todayIst()} onChange={(e) => setDay(e.target.value)} className="w-auto" />
          </div>
        )}
      </fieldset>
      <div className="flex flex-wrap gap-2">
        <button type="button" className={pillClass} disabled={pending || ids.length === 0 || name === "" || (selected && !eligible(selected))} onClick={yes}>
          Yes, one date
        </button>
        <button type="button" className={pillClass} disabled={pending} onClick={no}>
          Not one date
        </button>
      </div>
      {error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {/* A sealed surprise must not be named: its refusal reads like any other. */}
          {error instanceof ApiError && error.status === 403 ? "That date can't take these payments." : error.message}
        </p>
      )}
    </Panel>
  );
}

/** The Dates rows ticked at first: all, except the second of a payment recorded twice. */
function firstTicks(rows: GroupTxn[]): Set<string> {
  const out = new Set<string>();
  for (const r of rows) if (!(r.twin_of && out.has(r.twin_of))) out.add(r.txn_id);
  return out;
}

function Row({ r, on, toggle }: { r: GroupTxn; on: boolean; toggle: (id: string) => void }) {
  const who = r.merchant ?? "A payment";
  return (
    <li>
      <label className="flex items-center gap-3 rounded-input px-1 py-1 transition-colors duration-180 ease-state hover:bg-raised">
        <input
          type="checkbox"
          className="accent-foreground"
          checked={on}
          onChange={() => toggle(r.txn_id)}
          aria-label={`${who}, ${inr(r.amount_paise)} on ${shortDate(r.day)}`}
        />
        <Chip>{shortDate(r.day)}</Chip>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-body-md text-foreground">{who}</span>
          {(r.note || r.source_name) && (
            <span className="truncate text-body-sm text-muted-foreground">{[r.note, r.source_name].filter(Boolean).join(" · ")}</span>
          )}
          {r.twin_of && <span className="text-body-sm text-muted-foreground">Typed by hand and sent by the bank: one payment, tick one</span>}
        </span>
        <span className="font-mono text-body-md tabular-nums text-foreground">{inr(r.amount_paise)}</span>
      </label>
    </li>
  );
}
