import { Sheet } from "@/components/ui/sheet";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState, type FormEvent } from "react";

import { AskForm } from "@/components/ui/ask-form";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { PageTitle } from "@/components/ui/page-title";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { usePost } from "@/hooks/usePost";
import type { Point } from "@/services/generated";
import { localDay } from "@/utils/day";
import { healthKey, useHealth } from "./api";
import { longDay } from "./format";

const W = 480;
const H = 170;
const PAD = { left: 40, right: 12, top: 12, bottom: 26 };
const DAY = 86_400_000;
const at = (iso: string) => Date.parse(`${iso}T00:00:00Z`);
const tenths = (v: number) => (v / 10).toFixed(1);

/** One measure over all the years, in plain SVG: the line and dots in colour, axes and labels in tokens. */
export function Chart({ measure, label, unit, points }: { measure: string; label: string; unit: string; points: Point[] }) {
  if (points.length === 0) return <p className="m-0 text-body-md text-muted-foreground">No {label.toLowerCase()} readings yet.</p>;
  const times = points.map((p) => at(p.on));
  const t0 = Math.min(...times);
  const t1 = Math.max(Math.max(...times), t0 + 30 * DAY);
  const lo = Math.min(...points.map((p) => p.value_x10));
  const hi = Math.max(...points.map((p) => p.value_x10));
  const pad = Math.max(10, Math.round((hi - lo) * 0.2));
  const [vMin, vMax] = [lo - pad, hi + pad];
  const x = (iso: string) => PAD.left + ((at(iso) - t0) / (t1 - t0)) * (W - PAD.left - PAD.right);
  const y = (v: number) => PAD.top + (1 - (v - vMin) / (vMax - vMin)) * (H - PAD.top - PAD.bottom);
  const firstYear = new Date(t0).getUTCFullYear();
  const lastYear = new Date(t1).getUTCFullYear();
  const years = Array.from({ length: lastYear - firstYear + 1 }, (_, i) => firstYear + i);
  const line = points.map((p) => `${x(p.on).toFixed(1)},${y(p.value_x10).toFixed(1)}`).join(" ");
  return (
    <svg role="img" aria-label={`${label} over the years`} viewBox={`0 0 ${W} ${H}`} className="h-auto w-full">
      <line x1={PAD.left} x2={W - PAD.right} y1={H - PAD.bottom} y2={H - PAD.bottom} className="stroke-separator" />
      <line x1={PAD.left} x2={PAD.left} y1={PAD.top} y2={H - PAD.bottom} className="stroke-separator" />
      {[vMin, vMax].map((v) => (
        <text key={v} x={PAD.left - 6} y={y(v) + 4} textAnchor="end" className="fill-muted-foreground text-[10px]">
          {tenths(v)}
        </text>
      ))}
      {years.map((yr) => {
        const jan = `${yr}-01-01`;
        const px = Math.min(Math.max(x(jan), PAD.left), W - PAD.right - 14);
        return (
          <text key={yr} x={px} y={H - 8} className="fill-muted-foreground text-[10px]">
            {yr}
          </text>
        );
      })}
      <polyline points={line} fill="none" strokeWidth={2} className="stroke-accent-blue" />
      {points.map((p) => (
        <circle key={p.on} cx={x(p.on)} cy={y(p.value_x10)} r={3.5} data-measure={measure} data-on={p.on} data-value={p.value_x10} className="fill-accent-blue">
          <title>{`${p.on}: ${tenths(p.value_x10)} ${unit}`}</title>
        </circle>
      ))}
    </svg>
  );
}

type Body = { kind: string; measured_on: string; value?: string; note?: string };
type DeleteBody = { mark_id: string };

/** One measure: its figure and chart, "Add weight" for a new one, and readings newest first. */
function Add({ kind, label, unit, points }: { kind: "weight" | "waist"; label: string; unit: string; points: Point[] }) {
  const write = usePost<Body>(healthKey);
  const [value, setValue] = useState("");
  const [on, setOn] = useState(() => localDay());
  const [note, setNote] = useState("");
  const remove = usePost<DeleteBody>(healthKey);
  const [reading, setReading] = useState<Point | null>(null);
  const submit = async (e: FormEvent, close: () => void) => {
    e.preventDefault();
    if (value.trim() && (await write.send("/api/health/add", { kind, measured_on: on, value: value.trim(), ...(note.trim() ? { note: note.trim() } : {}) }))) {
      setValue("");
      setNote("");
      close();
    }
  };
  const last = points[points.length - 1];
  return (
    <Panel as="div" className="flex flex-col gap-3">
      <SectionHead title={label} note={last ? `${tenths(last.value_x10)} ${unit}` : undefined} as="h3" />
      {/* One or two readings are a figure, not a trend: the chart comes with the third. */}
      {points.length > 0 && points.length < 3 ? (
        <p className="m-0 flex items-baseline gap-2">
          <span className="font-metric text-metric-xl tabular-nums">{tenths(last!.value_x10)}</span>
          <span className="text-body-sm text-muted-foreground">{`${unit} on ${longDay(last!.on)}. The chart starts with your third reading.`}</span>
        </p>
      ) : (
        <Chart measure={kind} label={label} unit={unit} points={points} />
      )}
      <AskForm label={`Add ${kind}`}>
        {(close) => (
      <form aria-label={`Add ${kind}`} onSubmit={(e) => void submit(e, close)} className="flex flex-wrap items-end gap-3">
        <label className="flex w-32 flex-col gap-1 text-label-sm text-muted-foreground">
          {`${label} (${unit})`}
          <Input inputMode="decimal" value={value} onChange={(e) => setValue(e.target.value)} placeholder="70.5" />
        </label>
        <label className="flex w-44 flex-col gap-1 text-label-sm text-muted-foreground">
          Measured on
          <Input type="date" value={on} max={localDay()} onChange={(e) => setOn(e.target.value)} />
        </label>
        <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
          Note (optional)
          <Input value={note} onChange={(e) => setNote(e.target.value)} maxLength={400} />
        </label>
        <button type="submit" className={pillClass} disabled={write.isPending}>
          {`Add ${kind}`}
        </button>
      </form>
        )}
      </AskForm>
      {points.length > 0 && (
        <ul aria-label={`Recent ${kind} readings`} className="m-0 flex max-h-64 list-none flex-col divide-y divide-separator overflow-y-auto p-0">
          {[...points].reverse().map((p) => (
            <li key={p.mark_id}>
              <button
                type="button"
                className="flex min-h-11 w-full items-center gap-1 py-2 text-left text-body-md text-foreground hover:bg-raised"
                onClick={() => {
                  remove.reset();
                  setReading(p);
                }}
              >
                {longDay(p.on)} · <span className="font-mono tabular-nums">{`${tenths(p.value_x10)} ${unit}`}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {reading && (
        <Sheet title={`${label} on ${longDay(reading.on)}`} onClose={() => setReading(null)}>
          <p className="m-0 font-mono text-metric-xl">{tenths(reading.value_x10)} {unit}</p>
          {remove.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{remove.error.message}</p>}
          <div className="border-t border-separator pt-4">
            <ConfirmButton
              className="min-h-11"
              disabled={remove.isPending}
              confirmLabel="Delete this reading?"
              onConfirm={() => void remove.send("/api/health/delete", { mark_id: reading.mark_id }).then((ok) => ok && setReading(null))}
            >
              Delete
            </ConfirmButton>
          </div>
        </Sheet>
      )}
      {write.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{write.error.message}</p>}
    </Panel>
  );
}

function Checkup({ last }: { last: string | null }) {
  const write = usePost<Body>(healthKey);
  const [on, setOn] = useState(() => localDay());
  const [note, setNote] = useState("");
  return (
    <Panel as="div" className="flex flex-col gap-3">
      <SectionHead title="Check-up" note={last ? `Last ${last}` : undefined} as="h3" />
      <div className="flex flex-wrap items-end gap-3">
        <label className="flex w-44 flex-col gap-1 text-label-sm text-muted-foreground">
          Check-up on
          <Input type="date" value={on} max={localDay()} onChange={(e) => setOn(e.target.value)} />
        </label>
        <label className="flex min-w-40 flex-1 flex-col gap-1 text-label-sm text-muted-foreground">
          Note (optional)
          <Input value={note} onChange={(e) => setNote(e.target.value)} maxLength={400} />
        </label>
        <button
          type="button"
          className={pillClass}
          disabled={write.isPending}
          onClick={() => void write.send("/api/health/add", { kind: "checkup", measured_on: on, ...(note.trim() ? { note: note.trim() } : {}) }).then((ok) => ok && setNote(""))}
        >
          Add check-up
        </button>
      </div>
      {write.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {write.error.message}
        </p>
      )}
    </Panel>
  );
}

/** Health: the due line, weight and waist as one chart each over all the years, and check-ups. */
export default function Health() {
  const q = useHealth();
  const h = q.data;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <PageTitle title="Health" sub={h?.due ?? (h ? "Up to date" : undefined)} />
      {q.error && <Panel role="alert">{q.error.message}</Panel>}
      {h?.next_due && <p className="m-0 text-body-md text-muted-foreground">{`Next weigh-in by ${longDay(h.next_due)}`}</p>}
      {q.isPending && <CardsSkeleton label="Loading health" />}
      {h && (
        <div className="grid gap-3 md:grid-cols-2">
          <Add kind="weight" label="Weight" unit="kg" points={h.weight} />
          <Add kind="waist" label="Waist" unit="cm" points={h.waist} />
          <Checkup last={h.last_checkup} />
        </div>
      )}
    </main>
  );
}
