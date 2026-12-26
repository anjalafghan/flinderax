import { useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  customKey,
  dressCustom,
  getCustomDates,
  type CustomDate,
  type DressBody,
} from "./api";
import { dressBody } from "./helpers";
import { useAction } from "./useAction";

const FIELDS: [keyof Omit<DressBody, "in_jar">, string][] = [
  ["notes", "What it was like"],
  ["venue", "Venue"],
  ["area", "Area"],
  ["tags", "Tags, with commas"],
  ["url", "Link"],
];

function DressForm({
  d,
  onDone,
}: {
  d: CustomDate;
  onDone: (said: string) => void;
}) {
  const qc = useQueryClient();
  const { busy, err, act } = useAction();
  const [f, setF] = useState<Record<string, string>>({});
  const [inJar, setInJar] = useState(false);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const body = dressBody(f, inJar);
    if (Object.keys(body).length === 0) return;
    void act(async () => {
      const r = await dressCustom(d.slip_id, body);
      await qc.invalidateQueries({ queryKey: customKey });
      onDone(
        r.in_jar
          ? "Saved, and it is in the jar now."
          : r.filled.length > 0
            ? "Saved."
            : "Nothing new: those were already filled in.",
      );
    });
  };
  return (
    <form className="k-budget-form" onSubmit={submit}>
      {FIELDS.map(([k, label]) => (
        <div key={k}>
          <label className="k-label" htmlFor={`dress-${d.slip_id}-${k}`}>
            {label}
          </label>
          {k === "notes" ? (
            <textarea
              className="k-field"
              id={`dress-${d.slip_id}-${k}`}
              rows={3}
              maxLength={2000}
              placeholder={d[k]}
              value={f[k] ?? ""}
              onChange={(e) => setF({ ...f, [k]: e.target.value })}
            />
          ) : (
            <input
              className="k-field"
              id={`dress-${d.slip_id}-${k}`}
              type={k === "url" ? "url" : "text"}
              autoComplete="off"
              placeholder={d[k]}
              value={f[k] ?? ""}
              onChange={(e) => setF({ ...f, [k]: e.target.value })}
            />
          )}
        </div>
      ))}
      <label className="k-check">
        <input
          type="checkbox"
          checked={inJar}
          onChange={(e) => setInJar(e.target.checked)}
        />{" "}
        Also put it in the jar
      </label>
      <p className="k-hint">
        Only blanks are filled; what is already there stays.
      </p>
      <div className="k-inline">
        <button className="k-btn" type="submit" disabled={busy}>
          Save details
        </button>
      </div>
      {err && (
        <p className="k-err" role="alert">
          {err}
        </p>
      )}
    </form>
  );
}

/** Days marked by hand: add the details a jar slip has. Shows nothing when there are none. */
export function HandMarkedDays() {
  const q = useQuery({ queryKey: customKey, queryFn: getCustomDates });
  const [open, setOpen] = useState<number | null>(null);
  const [said, setSaid] = useState("");
  const days = q.data ?? [];
  if (days.length === 0) return null;
  return (
    <section className="k-money-sec" aria-labelledby="k-hand-h">
      <h2 id="k-hand-h">Days we marked by hand</h2>
      <ul role="list" className="k-hint">
        {days.map((d) => (
          <li key={d.slip_id}>
            {d.title}{" "}
            <span className="soft">
              · {d.kept_on.join(", ")}
              {d.dressed ? " · details added" : ""}
            </span>{" "}
            <button
              className="k-btn"
              type="button"
              aria-expanded={open === d.slip_id}
              onClick={() => {
                setSaid("");
                setOpen(open === d.slip_id ? null : d.slip_id);
              }}
            >
              Fill in details
            </button>
            {open === d.slip_id && (
              <DressForm
                d={d}
                onDone={(m) => {
                  setSaid(m);
                  setOpen(null);
                }}
              />
            )}
          </li>
        ))}
      </ul>
      {said && (
        <p className="k-hint" role="status">
          {said}
        </p>
      )}
    </section>
  );
}
