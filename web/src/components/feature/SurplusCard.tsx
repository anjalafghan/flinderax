import { useSurplus } from "@/hooks/usePlanner";
import { SectionHead } from "@/components/ui/panel";
import { formatINR } from "@/utils/money";

/** Money the plan doesn't need, and what to do with it, in order. Suggestions only: nothing moves by itself. */
export function SurplusCard() {
  const { data } = useSurplus();
  if (!data || !data.suggestions.length) return null;
  return (
    <section aria-labelledby="surplus-h" className="flex flex-col gap-3 rounded-card border border-separator bg-card p-4 md:gap-4 md:p-6">
      <SectionHead id="surplus-h" title="Money to spare" note={data.idle_paise > 0 ? formatINR(data.idle_paise) : undefined} />
      {data.idle_paise > 0 && (
        <p className="m-0 text-body-sm text-muted-foreground">
          {formatINR(data.idle_paise)} is beyond what this pay period needs. Some ideas, in order:
        </p>
      )}
      <ol className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {data.suggestions.map((s) => (
          <li key={s.kind} className="flex flex-col gap-0.5 py-2.5">
            <span className="text-label-md text-foreground">{s.title}</span>
            <span className="text-body-sm text-muted-foreground">{s.why}</span>
          </li>
        ))}
      </ol>
    </section>
  );
}
