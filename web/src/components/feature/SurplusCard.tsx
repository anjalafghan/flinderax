import { useSurplus } from "@/hooks/usePlanner";
import { formatINR } from "@/utils/money";

/** Money the plan doesn't need, and what to do with it, in order. Suggestions only: nothing moves by itself. */
export function SurplusCard() {
  const { data } = useSurplus();
  if (!data || !data.suggestions.length) return null;
  return (
    <section aria-labelledby="surplus-h">
      <h2 id="surplus-h" className="section-head">
        Money to spare
      </h2>
      <div className="glass overflow-hidden rounded-2xl">
        {data.idle_paise > 0 && (
          <p className="m-0 px-4 pt-3.5 text-[15px] text-muted-foreground md:px-5 md:text-[13px]">
            {formatINR(data.idle_paise)} is beyond what this pay period needs. Some ideas, in order:
          </p>
        )}
        <ol className="m-0 list-none p-0">
          {data.suggestions.map((s) => (
            <li key={s.kind} className="ledger-row block px-4 py-3.5 md:px-5">
              <div className="text-[17px] md:text-[15px]">{s.title}</div>
              <p className="m-0 mt-0.5 text-[15px] text-muted-foreground md:text-[13px]">{s.why}</p>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}
