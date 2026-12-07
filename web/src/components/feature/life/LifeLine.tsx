import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useLocation } from "react-router-dom";
import { ChevronDown, Trash2 } from "lucide-react";

import { ChoiceForm } from "@/components/feature/life/ChoiceForm";
import {
  LineChart,
  type ChartMarker,
  type ChartSeries,
} from "@/components/feature/LineChart";
import { Button } from "@/components/ui/button";
import { ResetButton } from "@/components/ui/reset-button";
import {
  clearChoices,
  describeChoice,
  dropChoice,
  freeLabel,
  getLifeline,
  keepChoice,
  lastsLabel,
  lifelineKey,
  tryChoices,
  updateChoice,
  type Band,
  type Choice,
  type Line,
  type LifelineOut,
  type SavedChoice,
  type TryOut,
} from "@/services/lifeline";
import { cn } from "@/utils/cn";
import { formatCompactINR, formatWholeINR } from "@/utils/money";
import { Kpi, Panel, SectionHead, pillClass } from "@/components/ui/panel";

/** What is being compared with the plan right now. `draft` is set while the choice is not saved yet. */
interface Preview {
  title: string;
  out: TryOut;
  draft?: Choice;
}

const rupees = formatWholeINR;

/** The plan in four answers, as the KPI strip. While a choice is being tried, each says what it is now. */
function Stats({ line, plan }: { line: Line; plan?: Line }) {
  const m = line.marks;
  const p = plan?.marks;
  const startAge = line.rows[0]?.age;
  const now = (value: string, was: string | undefined, note: string) =>
    was !== undefined && was !== value ? `Now: ${was}` : note;
  const free = freeLabel(m);
  const lasts = lastsLabel(m);
  const at60 = m.at_60_today_paise !== null ? formatCompactINR(m.at_60_today_paise) : null;
  const atEnd = formatCompactINR(m.at_end_today_paise);
  return (
    <section aria-label="Your plan in four answers" className="grid grid-cols-2 items-stretch gap-3 md:gap-4 lg:grid-cols-4">
      <Kpi
        label="Work becomes optional"
        dot={m.free_at_age === null ? "red" : "emerald"}
        value={free}
        note={now(
          free,
          p && freeLabel(p),
          m.free_at_age !== null && startAge !== undefined
            ? yearsFromToday(m.free_at_age - startAge)
            : "Not within the plan",
        )}
        noteClass={m.free_at_age !== null && !p ? "text-accent-emerald" : undefined}
      />
      <Kpi
        label="Money lasts"
        dot={m.runs_out_at_age === null ? "blue" : "red"}
        value={lasts}
        note={now(
          lasts,
          p && lastsLabel(p),
          m.runs_out_at_age === null ? "No year falls short" : "Savings run out that year",
        )}
        noteClass={m.runs_out_at_age === null ? undefined : "text-accent-red"}
      />
      {at60 !== null && (
        <Kpi
          label="At 60 (today's money)"
          value={at60}
          note={now(
            at60,
            p && p.at_60_today_paise !== null ? formatCompactINR(p.at_60_today_paise) : undefined,
            "Net worth, after inflation",
          )}
        />
      )}
      <Kpi
        label={`At ${m.end_age} (today's money)`}
        value={atEnd}
        note={now(atEnd, p && formatCompactINR(p.at_end_today_paise), "What is left at the end")}
      />
    </section>
  );
}

function yearsFromToday(n: number): string {
  if (n <= 0) return "From now";
  return n === 1 ? "1 year from today" : `${n} years from today`;
}

function Chart({
  plan,
  band,
  preview,
  bands,
}: {
  plan: Line;
  band: Band;
  preview: Preview | null;
  bands: boolean;
}) {
  const shown = preview ? preview.out.with : plan;
  const labels = shown.rows.map((r) => String(r.age));
  const values = (l: Line) => l.rows.map((r) => r.net_worth_today_paise);
  const pts = band.shift_bps / 100;
  const series: ChartSeries[] = preview
    ? [
        {
          label: "Without it",
          values: values(preview.out.base),
          stroke: "stroke-muted-foreground",
          dashed: true,
        },
        {
          label: "With it",
          values: values(preview.out.with),
          stroke: "stroke-accent-blue",
        },
      ]
    : [
        ...(bands
          ? [
              {
                label: `If returns are ${pts} points lower`,
                values: band.rows.map((r) => r.cautious_today_paise),
                stroke: "stroke-accent-amber",
                dashed: true,
              },
            ]
          : []),
        {
          label: "Your plan",
          values: values(plan),
          stroke: "stroke-accent-blue",
        },
        ...(bands
          ? [
              {
                label: `If returns are ${pts} points higher`,
                values: band.rows.map((r) => r.hopeful_today_paise),
                stroke: "stroke-accent-emerald",
                dashed: true,
              },
            ]
          : []),
      ];
  const markers: ChartMarker[] = shown.rows.flatMap((r, index) =>
    r.short_paise > 0
      ? [{ index, label: `Age ${r.age}: short by ${rupees(r.short_paise)}` }]
      : [],
  );
  return (
    <div className="-mx-1 rounded-input border border-separator bg-canvas px-1 py-2 md:mx-0 md:p-5">
      <LineChart
        labels={labels}
        series={series}
        markers={markers}
        markerLabel="A year the money falls short"
        ariaLabel="Net worth by age, in today's money"
        legend={false}
      />
    </div>
  );
}

/** The chart's key: a solid line for the plan, dashed for the bands (or for "without it"). */
function Legend({ preview, bands, pts }: { preview: boolean; bands: boolean; pts: number }) {
  const solid = (cls: string) => <span aria-hidden className={cn("h-0.5 w-4", cls)} />;
  const dashed = (cls: string) => <span aria-hidden className={cn("w-4 border-t border-dashed", cls)} />;
  return (
    <div className="flex flex-wrap items-center gap-4 text-body-sm">
      {preview ? (
        <>
          <span className="inline-flex items-center gap-2 text-foreground">{solid("bg-accent-blue")}With it</span>
          <span className="inline-flex items-center gap-2 text-muted-foreground">{dashed("border-muted-foreground")}Without it</span>
        </>
      ) : (
        <>
          <span className="inline-flex items-center gap-2 text-foreground">{solid("bg-accent-blue")}Your plan</span>
          {bands && (
            <>
              <span className="inline-flex items-center gap-2 text-muted-foreground">{dashed("border-accent-emerald")}+{pts}% returns</span>
              <span className="inline-flex items-center gap-2 text-muted-foreground">{dashed("border-accent-amber")}−{pts}% returns</span>
            </>
          )}
        </>
      )}
    </div>
  );
}

/** The years with something in them, as the strip of life choices under the chart. */
function Years({ line }: { line: Line }) {
  const rows = line.rows.filter((r) => r.events.length > 0);
  const free = line.marks.free_at_age;
  if (rows.length === 0 && free === null) return null;
  return (
    <ol
      className="m-0 grid list-none grid-cols-1 gap-2 p-0 sm:grid-cols-2 md:gap-3 lg:grid-cols-4"
      aria-label="The years ahead"
    >
      {rows.map((r) => (
        <li
          key={r.year}
          className="flex items-center justify-between gap-3 rounded-input border border-separator bg-canvas p-3.5"
        >
          <span className="min-w-0">
            <span className="block text-body-sm font-medium text-foreground">{r.events.join(", ")}</span>
            <span className="block text-body-sm text-muted-foreground">
              Age {r.age} · {r.year}
            </span>
          </span>
          <span className="shrink-0 rounded-sm border border-separator bg-raised px-2 py-0.5 font-mono text-body-sm text-foreground">
            In plan
          </span>
        </li>
      ))}
      {free !== null && (
        <li className="flex items-center justify-between gap-3 rounded-input border border-separator bg-canvas p-3.5">
          <span className="min-w-0">
            <span className="block text-body-sm font-medium text-foreground">Work optional</span>
            <span className="block text-body-sm text-accent-emerald">Age {free}</span>
          </span>
          <span className="shrink-0 rounded-sm border border-accent-emerald/35 bg-accent-emerald/15 px-2 py-0.5 font-mono text-body-sm text-accent-emerald">
            Target
          </span>
        </li>
      )}
    </ol>
  );
}

function Notes({ data, line }: { data: LifelineOut; line: Line }) {
  const w = data.working;
  return (
    <details className="group rounded-input border border-separator bg-canvas">
      <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-4 px-4 py-3 text-label-md">
        What this is worked out from
        <ChevronDown
          className="h-4 w-4 shrink-0 text-muted-foreground transition-transform group-open:rotate-180"
          aria-hidden
        />
      </summary>
      <div className="grid gap-3 px-4 pb-4 text-body-sm text-muted-foreground">
        <p className="m-0">
          Take-home {rupees(w.income_paise)} a month, spending{" "}
          {rupees(w.expenses_paise)} a month, and {rupees(w.wealth_paise)} to
          start with ({rupees(Math.max(w.accounts_paise, w.plan_saved_paise))}{" "}
          owned, {rupees(w.loans_paise)} of loans). {w.note}
        </p>
        <ul className="m-0 grid list-none gap-2 p-0">
          {line.notes.map((n) => {
            const estimate = n.startsWith("Estimate: ");
            return (
              <li key={n} className="flex items-start gap-2">
                {estimate && (
                  <span className="mt-0.5 shrink-0 rounded-sm border border-accent-amber/35 bg-accent-amber/15 px-2 text-label-sm text-accent-amber">
                    Estimate
                  </span>
                )}
                <span>{estimate ? n.slice("Estimate: ".length) : n}</span>
              </li>
            );
          })}
        </ul>
      </div>
    </details>
  );
}

function Result({
  preview,
  busy,
  onKeep,
  onClose,
}: {
  preview: Preview;
  busy: boolean;
  onKeep: (inPlan: boolean) => void;
  onClose: () => void;
}) {
  const c = preview.out.consequences;
  return (
    <div
      className={cn(
        "grid gap-4 rounded-input border px-5 py-5",
        c.better
          ? "border-accent-emerald/35 bg-accent-emerald/10"
          : "border-accent-amber/35 bg-accent-amber/10",
      )}
      role="status"
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3 className="m-0 text-card-title text-foreground">{preview.title}</h3>
        <span
          className={cn(
            "rounded-sm border px-2.5 py-1 text-body-sm font-medium",
            c.better
              ? "border-accent-emerald/35 bg-accent-emerald/15 text-accent-emerald"
              : "border-accent-amber/35 bg-accent-amber/15 text-accent-amber",
          )}
        >
          {c.better ? "Leaves you better off" : "What it costs"}
        </span>
      </div>
      <ul className="m-0 grid list-disc gap-1.5 pl-5 text-body-md">
        {c.lines.map((l) => (
          <li key={l}>{l}</li>
        ))}
      </ul>
      <div className="flex flex-wrap gap-2">
        {preview.draft && (
          <>
            <Button onClick={() => onKeep(true)} disabled={busy}>
              Keep in my plan
            </Button>
            <Button
              variant="outline"
              onClick={() => onKeep(false)}
              disabled={busy}
            >
              Save for later
            </Button>
          </>
        )}
        <Button variant="ghost" onClick={onClose}>
          {preview.draft ? "Discard" : "Done"}
        </Button>
      </div>
    </div>
  );
}

/** The life line: net worth by age to 90, the four marks, and choices to try against it. */
export function LifeLine({ bands = true }: { bands?: boolean }) {
  const qc = useQueryClient();
  const location = useLocation();
  // Another page (Work) can hand over a choice to start from.
  const handed = (location.state as { choice?: Choice } | null)?.choice;
  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: lifelineKey,
    queryFn: getLifeline,
  });
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState<string | null>(null);

  const fail = (err: unknown) =>
    setError(
      err instanceof Error ? err.message : "That didn't work. Try again.",
    );
  const refresh = () => qc.invalidateQueries({ queryKey: lifelineKey });

  const attempt = useMutation({
    mutationFn: (v: {
      base: Choice[];
      with: Choice[];
      title: string;
      draft?: Choice;
    }) => tryChoices(v.base, v.with),
    onSuccess: (out, v) => {
      setError(null);
      setPreview({ title: v.title, out, draft: v.draft });
    },
    onError: fail,
  });
  const keep = useMutation({
    mutationFn: keepChoice,
    onSuccess: () => {
      setPreview(null);
      return refresh();
    },
    onError: fail,
  });
  const toggle = useMutation({
    mutationFn: (c: SavedChoice) => updateChoice(c.id, { in_plan: !c.in_plan }),
    onSuccess: () => {
      setPreview(null);
      return refresh();
    },
    onError: fail,
  });
  const clearAll = useMutation({
    mutationFn: clearChoices,
    onSuccess: () => {
      setPreview(null);
      return refresh();
    },
    onError: fail,
  });
  const drop = useMutation({
    mutationFn: (c: SavedChoice) => dropChoice(c.id),
    onSuccess: () => {
      setPreview(null);
      return refresh();
    },
    onError: fail,
  });

  if (isLoading)
    return (
      <div
        className="h-80 animate-pulse rounded-card bg-raised"
        aria-label="Loading your life line"
      />
    );
  if (isError || !data) {
    return (
      <div className="rounded-card border border-separator bg-card p-5 text-center text-body-md text-muted-foreground">
        Couldn't load your life line.{" "}
        <Button variant="link" className="h-auto p-0" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  const inPlan = data.choices.filter((c) => c.in_plan).map((c) => c.choice);
  const tryDraft = (choice: Choice) =>
    attempt.mutate({
      base: inPlan,
      with: [...inPlan, choice],
      title: describeChoice(choice),
      draft: choice,
    });
  const seeEffect = (c: SavedChoice) => {
    const others = data.choices
      .filter((x) => x.in_plan && x.id !== c.id)
      .map((x) => x.choice);
    attempt.mutate({
      base: others,
      with: [...others, c.choice],
      title: c.label,
    });
  };
  const shown = preview ? preview.out.with : data.line;
  const end = data.line.marks.end_age;

  const pts = data.band.shift_bps / 100;

  return (
    <>
      <Stats line={shown} plan={preview ? data.line : undefined} />

      <Panel aria-labelledby="lifeline-title" className="flex flex-col gap-4 md:gap-5">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h2 id="lifeline-title" className="m-0 text-section-title text-foreground">
              {preview
                ? "If you did this"
                : `Your plan, from ${data.line.rows[0]?.age ?? "now"} to ${end}`}
            </h2>
            <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">
              {!data.saved_profile
                ? "This runs on placeholder numbers. Fill in your details below to make it yours."
                : preview
                  ? "The dashed line is your plan as it is."
                  : bands
                    ? `Dashed lines show what happens if investments earn ${pts} points less or more every year.`
                    : "Net worth by age, in today's money."}
            </p>
          </div>
          <Legend preview={preview !== null} bands={bands} pts={pts} />
        </div>

        <Chart plan={data.line} band={data.band} preview={preview} bands={bands} />
        {shown.marks.unfunded.length > 0 && (
          <p className="m-0 rounded-input border border-accent-red/35 bg-accent-red/10 px-4 py-3 text-body-sm text-foreground">
            Savings can't fully pay for: {shown.marks.unfunded.join(", ")}.
          </p>
        )}
        <Years line={shown} />

        {preview && (
          <Result
            preview={preview}
            busy={keep.isPending}
            onClose={() => setPreview(null)}
            onKeep={(in_plan) =>
              preview.draft &&
              keep.mutate({
                label: preview.title.slice(0, 60),
                choice: preview.draft,
                in_plan,
              })
            }
          />
        )}
        {error && (
          <p role="alert" className="m-0 text-body-sm text-destructive">
            {error}
          </p>
        )}
      </Panel>

      <Panel aria-label="Choices" className="flex flex-col gap-5 md:gap-6">
        {data.choices.length > 0 && (
          <div className="grid gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <SectionHead as="h3" title="Your choices" />
              <ResetButton
                label="Reset: remove all choices"
                disabled={clearAll.isPending}
                confirm="Take every choice off your life line? Your details stay."
                onReset={() => clearAll.mutate()}
              />
            </div>
            <ul className="m-0 grid list-none gap-2 p-0">
              {data.choices.map((c) => (
                <li
                  key={c.id}
                  className="flex flex-col gap-2 rounded-input border border-separator bg-canvas px-4 py-3 sm:flex-row sm:items-center sm:justify-between sm:gap-4"
                >
                  <label className="flex min-h-11 min-w-0 flex-1 cursor-pointer items-center gap-3 text-body-md">
                    <input
                      type="checkbox"
                      role="switch"
                      className="h-5 w-5 shrink-0"
                      checked={c.in_plan}
                      disabled={toggle.isPending}
                      onChange={() => toggle.mutate(c)}
                      aria-label={`${c.label}: in my plan`}
                    />
                    <span className="min-w-0">
                      {c.label}
                      <span className="block text-body-sm text-muted-foreground">
                        {c.in_plan ? "In my plan" : "Not in my plan"}
                      </span>
                    </span>
                  </label>
                  <span className="flex shrink-0 items-center justify-between gap-1 max-sm:border-t max-sm:border-separator max-sm:pt-2">
                    <button
                      type="button"
                      className={pillClass}
                      onClick={() => seeEffect(c)}
                      disabled={attempt.isPending}
                    >
                      See its effect
                    </button>
                    <Button
                      variant="ghost"
                      size="icon"
                      className="h-11 w-11"
                      onClick={() => drop.mutate(c)}
                      disabled={drop.isPending}
                      aria-label={`Remove ${c.label}`}
                    >
                      <Trash2 className="h-4 w-4" aria-hidden />
                    </Button>
                  </span>
                </li>
              ))}
            </ul>
          </div>
        )}

        <div className="grid gap-4">
          <SectionHead as="h3" title="Try a choice" />
          <ChoiceForm
            key={handed ? JSON.stringify(handed) : "blank"}
            initial={handed}
            busy={attempt.isPending}
            onTry={tryDraft}
          />
        </div>

        <Notes data={data} line={shown} />
      </Panel>
    </>
  );
}
