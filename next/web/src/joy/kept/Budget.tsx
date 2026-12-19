import { SharedFunding } from "@/money/SharedFunding";
import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type FormEvent,
} from "react";
import {
  addCustomDate,
  addSpend,
  deleteSpend,
  rollover,
  setBudget,
} from "./api";
import { useKept } from "./ctx";
import { useStateFrom } from "../components/useStateFrom";
import { todayIst } from "@/utils/day";
import { isBudgetHash, type RolloverChoice } from "./helpers";
import { datesMoney } from "../money";
import { reduced } from "./motion";
import type { HistoryView } from "./types";
import { useAction } from "./useAction";
import { useFold } from "./useFold";

/** The bar starts empty and fills to its value; later changes tween through the CSS transition. */
function useFill(pct: number): number {
  const [shown, setShown] = useState(reduced() ? pct : 0);
  useEffect(() => {
    const id = requestAnimationFrame(() => setShown(pct));
    return () => cancelAnimationFrame(id);
  }, [pct]);
  return shown;
}

const bar = (pct: number) => ({ "--pct": pct }) as CSSProperties;
const MONEY = {
  inputMode: "numeric",
  pattern: "[0-9, ]*",
  autoComplete: "off",
} as const;

function Err({ text }: { text: string }) {
  return text ? (
    <p className="k-form-err" role="alert">
      {text}
    </p>
  ) : null;
}

function BudgetBar({ v }: { v: HistoryView }) {
  const { budget } = v;
  const fill = useFill(budget.pct);
  const money = (p: number) => datesMoney(p, budget.currency, `${budget.currency}0`);
  if (budget.budget_paise === null) {
    return (
      <div className="budget-line">
        <p>
          <strong>{money(budget.spent_paise)}</strong> spent on dates this month
        </p>
      </div>
    );
  }
  return (
    <div className={`budget-line${budget.over ? " is-over" : ""}`}>
      <p>
        <strong>{money(budget.spent_paise)}</strong> of{" "}
        {money(budget.budget_paise)} spent on dates this
        month
        {budget.over && (
          <span className="k-worth hand"> · over budget, worth it</span>
        )}
      </p>
      <span className="budget-bar" style={bar(fill)} aria-hidden="true" />
    </div>
  );
}

function RolloverForm({ v }: { v: HistoryView }) {
  const { finish } = useKept();
  const { busy, err, act } = useAction();
  const r = v.budget.rollover;
  if (!r) return null;
  const money = (p: number) => datesMoney(p, v.budget.currency);
  const choose = (choice: RolloverChoice) =>
    act(async () => finish(await rollover(choice), { focus: "#k-budget" }));
  return (
    <div className="k-budget-form">
      <p>
        {r.month} is over: {money(r.spent_paise)} of {money(r.budget_paise)},
        so {money(r.left_paise)} left.
      </p>
      <p className="k-hint">
        Left over from {r.month}: choose what happens to it.
      </p>
      <div className="k-inline">
        <button
          className="k-btn"
          type="button"
          disabled={busy}
          onClick={() => void choose("roll")}
        >
          Roll {money(r.left_paise)} over
        </button>
        <button
          className="k-btn"
          type="button"
          disabled={busy}
          onClick={() => void choose("fresh")}
        >
          Start fresh
        </button>
      </div>
      <Err text={err} />
    </div>
  );
}

function BudgetEdit({ v, hash }: { v: HistoryView; hash: string }) {
  const { finish } = useKept();
  const { busy, err, act } = useAction();
  const input = useRef<HTMLInputElement>(null);
  const summary = useRef<HTMLElement>(null);
  const fold = useFold(false, () => input.current?.focus());
  const [amount, setAmount] = useStateFrom(v.budget.budget_raw, [
    v.budget.budget_raw,
  ]);

  // Landing on #budget opens the editor and puts the cursor in it.
  const { setOpen } = fold;
  useEffect(() => {
    if (!isBudgetHash(hash)) return;
    setOpen(true);
    requestAnimationFrame(() => {
      input.current?.focus({ preventScroll: true });
      input.current?.closest("details")?.scrollIntoView({
        block: "center",
        behavior: reduced() ? "auto" : "smooth",
      });
    });
  }, [hash, setOpen]);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    void act(async () => {
      const go = await setBudget(amount);
      fold.setOpen(false);
      await finish(go, { focus: "#k-budget-edit-summary" });
    });
  };
  return (
    <details className="k-budget-edit" id="k-budget-edit" {...fold.props}>
      <summary ref={summary} id="k-budget-edit-summary">
        {v.budget.budget ? "Change budget" : "Set a monthly budget"}
      </summary>
      <form className="k-budget-form" onSubmit={submit}>
        <label className="k-label" htmlFor="budget">
          Monthly budget for dates
        </label>
        <div className="k-inline">
          <input
            ref={input}
            className="k-field"
            id="budget"
            name="amount"
            type="text"
            {...MONEY}
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            placeholder="e.g. 6000"
            aria-describedby="budget-hint"
          />
          <button className="k-btn" type="submit" disabled={busy}>
            Save
          </button>
          <button
            className="k-btn"
            type="button"
            disabled={busy}
            onClick={() => setAmount(v.budget.budget_raw)}
          >
            Revert
          </button>
        </div>
        <p className="k-hint" id="budget-hint">
          Leave it empty for no budget. It’s a guide, not a rule.
        </p>
        <Err text={err} />
      </form>
    </details>
  );
}

/** The kinds a custom date can be, as the jar names them. */
const KINDS: [string, string][] = [
  ["local", "Around town"],
  ["home", "At home, together"],
  ["day_trip", "Day trip"],
  ["travel", "Travel"],
  ["apart", "Long distance"],
];

/** One tap fills the name for the days people most often want to mark. */
const SUGGESTIONS = [
  "The day we met",
  "Our first date",
  "Our first trip",
  "Just because",
];

/** A day we want to remember that never was a slip: the day we met, a first date, an evening out.
 * It lands in Kept, ready for photos, a rating and lines. */
export function CustomDateFold({ fold }: { fold: ReturnType<typeof useFold> }) {
  const { finish } = useKept();
  const { busy, err, act } = useAction();
  const [title, setTitle] = useState("");
  const [place, setPlace] = useState("");
  const [setting, setSetting] = useState("local");
  const [on, setOn] = useState(todayIst);
  const [cost, setCost] = useState("");
  const reset = () => {
    setTitle("");
    setPlace("");
    setSetting("local");
    setOn(todayIst());
    setCost("");
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    void act(async () => {
      const go = await addCustomDate({ title, place, setting, on, cost });
      reset();
      fold.setOpen(false);
      await finish(go);
    });
  };
  const today = todayIst();
  return (
    <details className="k-budget-edit" id="k-add" {...fold.props}>
      <summary>Mark a day to remember</summary>
      <form className="k-budget-form" onSubmit={submit}>
        <label className="k-label" htmlFor="custom-title">
          What happened?
        </label>
        <input
          className="k-field k-add-title"
          id="custom-title"
          name="title"
          type="text"
          maxLength={80}
          required
          autoComplete="off"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="e.g. The day we met"
        />
        <div
          className="k-inline k-add-ideas"
          role="group"
          aria-label="Quick names"
        >
          {SUGGESTIONS.map((t) => (
            <button
              key={t}
              className="btn btn-quiet"
              type="button"
              aria-pressed={title === t}
              onClick={() => setTitle(t)}
            >
              {t}
            </button>
          ))}
        </div>
        <label className="k-label" htmlFor="custom-on">
          When?
        </label>
        <div className="k-inline">
          <input
            className="k-field"
            id="custom-on"
            name="on"
            type="date"
            max={today}
            value={on}
            onChange={(e) => setOn(e.target.value)}
          />
          {on !== today && (
            <button
              className="btn btn-quiet"
              type="button"
              onClick={() => setOn(today)}
            >
              Today
            </button>
          )}
        </div>
        <details className="k-add-more">
          <summary>Where, what kind, what it cost (optional)</summary>
          <div className="k-inline">
            <input
              className="k-field"
              name="place"
              type="text"
              maxLength={80}
              autoComplete="off"
              value={place}
              onChange={(e) => setPlace(e.target.value)}
              placeholder="Where?"
              aria-label="Where"
            />
            <select
              className="k-field"
              name="setting"
              value={setting}
              onChange={(e) => setSetting(e.target.value)}
              aria-label="Kind of date"
            >
              {KINDS.map(([k, l]) => (
                <option key={k} value={k}>
                  {l}
                </option>
              ))}
            </select>
            <input
              className="k-field"
              name="cost"
              type="text"
              {...MONEY}
              value={cost}
              onChange={(e) => setCost(e.target.value)}
              placeholder="Cost"
              aria-label="What it cost"
            />
          </div>
        </details>
        <div className="k-inline">
          <button className="k-btn" type="submit" disabled={busy}>
            Keep this day
          </button>
          <button
            className="k-btn"
            type="button"
            disabled={busy}
            onClick={reset}
          >
            Clear
          </button>
        </div>
        <p className="k-hint">
          It goes straight into Kept for photos, a rating and your lines. It
          won’t be added to the jar.
        </p>
        <Err text={err} />
      </form>
    </details>
  );
}

function OtherSpendFold({ v }: { v: HistoryView }) {
  const { finish } = useKept();
  const { busy, err, act } = useAction();
  const fold = useFold(v.other_spend.length > 0);
  const [amount, setAmount] = useState("");
  const [note, setNote] = useState("");
  const [on, setOn] = useState("");
  const [forDate, setForDate] = useState("");
  // Kept dates this money could be about; a sealed one is not ours to see.
  const dates = v.months
    .flatMap((m) => m.items)
    .filter((k) => !k.sealed)
    .slice(0, 40);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    void act(async () => {
      const go = await addSpend(amount, note, on, forDate ? Number(forDate) : null);
      setAmount("");
      setNote("");
      setOn("");
      setForDate("");
      await finish(go, { focus: "#k-spend-list" });
    });
  };
  return (
    <details className="k-budget-edit" {...fold.props}>
      <summary>Add spending that wasn’t a slip</summary>
      <form className="k-budget-form" onSubmit={submit}>
        <label className="k-label" htmlFor="spend-amount">
          What we spent
        </label>
        <div className="k-inline">
          <input
            className="k-field"
            id="spend-amount"
            name="amount"
            type="text"
            {...MONEY}
            required
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            placeholder="e.g. 1800"
          />
          <input
            className="k-field"
            name="note"
            type="text"
            maxLength={80}
            autoComplete="off"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Where? (optional)"
            aria-label="Where"
          />
          <input
            className="k-field"
            name="on"
            type="date"
            value={on}
            onChange={(e) => setOn(e.target.value)}
            aria-label="Date (blank is today)"
          />
          {dates.length > 0 && (
            <select
              className="k-field"
              name="history_id"
              value={forDate}
              onChange={(e) => setForDate(e.target.value)}
              aria-label="For which date?"
            >
              <option value="">For which date? (optional)</option>
              {dates.map((k) => (
                <option key={k.id} value={k.id}>
                  {k.title} · {k.day_label}
                </option>
              ))}
            </select>
          )}
          <button className="k-btn" type="submit" disabled={busy}>
            Add
          </button>
          <button
            className="k-btn"
            type="button"
            disabled={busy}
            onClick={() => {
              setAmount("");
              setNote("");
              setOn("");
              setForDate("");
            }}
          >
            Clear
          </button>
        </div>
        <p className="k-hint">
          Counts toward this month’s budget. Leave the date blank for today.
        </p>
        <Err text={err} />
      </form>
      {v.other_spend.length > 0 && (
        <ul className="k-hint" id="k-spend-list" tabIndex={-1}>
          {v.other_spend.map((o) => (
            <li key={o.id}>
              {o.on} · {o.amount}
              {o.note && ` · ${o.note}`}{" "}
              <button
                className="k-btn"
                type="button"
                disabled={busy}
                aria-label={`Remove ${o.amount}`}
                onClick={() =>
                  window.confirm("Delete this spend?") &&
                  void act(async () =>
                    finish(await deleteSpend(o.id), {
                      focus: "#k-spend-list, #k-budget",
                    }),
                  )
                }
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
    </details>
  );
}

/** `.k-budget`: this month's budget, its editor, past months and other spending. */
export function Budget({ v, hash }: { v: HistoryView; hash: string }) {
  return (
    <div className="k-budget" id="k-budget" tabIndex={-1}>
      <BudgetBar v={v} />
          <SharedFunding />
      {v.budget.carry_note && <p className="k-hint">{v.budget.carry_note}</p>}
      <RolloverForm v={v} />
      {v.cost_insight && <p className="k-insight">{v.cost_insight}</p>}
      <BudgetEdit v={v} hash={hash} />
      {v.past.length > 0 && (
        <details className="k-budget-edit">
          <summary>Past months</summary>
          <ul className="k-hint">
            {v.past.map((m) => (
              <li key={m.label}>
                {m.label} · {datesMoney(m.spent_paise, v.budget.currency)}
                {m.budget_paise !== null &&
                  ` of ${datesMoney(m.budget_paise, v.budget.currency)}`}
              </li>
            ))}
          </ul>
        </details>
      )}
      <OtherSpendFold v={v} />
    </div>
  );
}
