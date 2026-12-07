import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link } from "react-router-dom";

import api from "@/services/api";
import { formatINR, toPaise } from "@/utils/money";
import { Bar, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";

interface Goal {
  goal_id: string;
  name: string;
  target_paise: number;
  target_date: string | null;
  saved_paise: number;
  percent: number;
  monthly_needed_paise: number | null;
  shares: { name: string; paise: number }[];
}

interface Out {
  in_couple: boolean;
  goals: Goal[];
}

const KEY = ["couple-goals"] as const;

/** Goals the two of you agreed on, that you both pay into. Hidden for someone who is not in a couple. */
export function CoupleGoalsCard({ className }: { className?: string }) {
  const qc = useQueryClient();
  const { data } = useQuery({
    queryKey: KEY,
    queryFn: async () => (await api.get<Out>("/api/couple-goals")).data,
    retry: 1,
  });
  const refresh = () => qc.invalidateQueries({ queryKey: KEY });
  const add = useMutation({
    mutationFn: ({ id, paise }: { id: string; paise: number }) =>
      api.post(`/api/couple-goals/${id}/contribute`, { amount_paise: paise }),
    onSuccess: refresh,
  });
  const start = useMutation({
    mutationFn: (g: {
      name: string;
      target_paise: number;
      target_date?: string;
    }) => api.post("/api/couple-goals", g),
    onSuccess: refresh,
  });
  const [amounts, setAmounts] = useState<Record<string, string>>({});
  const [form, setForm] = useState({ name: "", amount: "", date: "" });
  const [error, setError] = useState("");
  if (!data?.in_couple) return null;

  const put = (g: Goal) => {
    const paise = toPaise(amounts[g.goal_id] ?? "");
    if (!paise || paise <= 0)
      return setError("Enter an amount in rupees, like 2000.");
    setError("");
    add.mutate(
      { id: g.goal_id, paise },
      { onSuccess: () => setAmounts((a) => ({ ...a, [g.goal_id]: "" })) },
    );
  };
  const begin = () => {
    const paise = toPaise(form.amount);
    if (!form.name.trim() || !paise || paise <= 0)
      return setError("Give it a name and an amount in rupees.");
    setError("");
    start.mutate(
      {
        name: form.name.trim(),
        target_paise: paise,
        ...(form.date ? { target_date: form.date } : {}),
      },
      { onSuccess: () => setForm({ name: "", amount: "", date: "" }) },
    );
  };

  const field =
    "w-full rounded-input border border-separator bg-raised px-3 py-2 text-body-sm text-foreground placeholder:text-muted-foreground focus:outline-none focus-visible:ring-2 focus-visible:ring-shade-3 md:px-3.5";

  return (
    <section
      aria-labelledby="our-goals-title"
      className={cn("flex flex-col justify-between gap-3 rounded-card border border-separator bg-card p-4 md:gap-4 md:p-6", className)}
    >
      {data.goals.length > 0 && (
        <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
          {data.goals.map((g) => (
            <li key={g.goal_id} className="flex flex-col gap-1.5 py-3 first:pt-0">
              <div className="flex items-baseline justify-between gap-3">
                <span className="text-label-md text-foreground">{g.name}</span>
                <span className="font-mono text-label-sm tabular-nums text-muted-foreground">{g.percent}%</span>
              </div>
              <Bar pct={g.percent} accent="red" />
              <span className="text-body-sm text-muted-foreground">
                {formatINR(g.saved_paise)} of {formatINR(g.target_paise)}
                {g.monthly_needed_paise ? ` · ${formatINR(g.monthly_needed_paise)} a month to get there` : ""}
              </span>
              <span className="text-body-sm text-muted-foreground">
                {g.shares.map((s) => `${s.name} ${formatINR(s.paise)}`).join(" · ")}
              </span>
              <span className="flex flex-wrap items-center gap-2 pt-1">
                <input
                  aria-label={`Add to ${g.name}`}
                  inputMode="decimal"
                  placeholder="₹"
                  className={cn(field, "w-28 font-mono")}
                  value={amounts[g.goal_id] ?? ""}
                  onChange={(e) => setAmounts((a) => ({ ...a, [g.goal_id]: e.target.value }))}
                />
                <button type="button" className={pillClass} disabled={add.isPending} onClick={() => put(g)}>
                  Put in
                </button>
                <Link to={`/wedding/${g.goal_id}`} viewTransition className="text-label-sm text-foreground hover:underline">
                  Plan the budget
                </Link>
              </span>
            </li>
          ))}
        </ul>
      )}
      <div>
        <p className="m-0 text-label-sm uppercase tracking-wider text-muted-foreground">Our goals</p>
        <h2 id="our-goals-title" className="m-0 mt-0.5 text-section-title text-foreground md:mt-1">
          Start a goal together
        </h2>
      </div>
      <form
        className="flex flex-col gap-2.5 md:gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          begin();
        }}
      >
        <input
          aria-label="What are you saving for?"
          placeholder="What are you saving for?"
          className={field}
          value={form.name}
          onChange={(e) => setForm({ ...form, name: e.target.value })}
        />
        <div className="grid grid-cols-2 gap-2.5 md:gap-3">
          <input
            aria-label="How much (₹)?"
            placeholder="How much (₹)?"
            inputMode="decimal"
            className={cn(field, "font-mono")}
            value={form.amount}
            onChange={(e) => setForm({ ...form, amount: e.target.value })}
          />
          <input
            aria-label="By when (optional)"
            placeholder="By when (optional)"
            type="date"
            className={field}
            value={form.date}
            onChange={(e) => setForm({ ...form, date: e.target.value })}
          />
        </div>
        <button type="submit" className={cn(pillClass, "mt-1 self-start px-4")} disabled={start.isPending}>
          Start this goal
        </button>
      </form>
      {error && (
        <p role="alert" className="m-0 text-body-sm text-destructive">
          {error}
        </p>
      )}
    </section>
  );
}
