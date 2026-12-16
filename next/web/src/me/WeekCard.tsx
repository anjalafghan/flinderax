import { Panel, PillLink, SectionHead } from "@/components/ui/panel";
import { inr } from "@/money/format";
import { useTreats, useWeek } from "./goodWeek";

/** Me's This week card: the three ticks so far and the jar's unlocked money, linking on. */
export function WeekCard() {
  const week = useWeek();
  const treats = useTreats();
  const w = week.data?.this;
  return (
    <section aria-labelledby="week-card-h" className="flex flex-col gap-3">
      <SectionHead id="week-card-h" title="This week" note={w ? `${w.met} of 3` : undefined} />
      <Panel as="div" className="flex flex-col gap-3">
        {w && (
          <p className="m-0 text-body-sm text-muted-foreground">
            Gym {w.gym_days} of {week.data!.gym_target} · Ate healthy {w.healthy_days} of {week.data!.healthy_target}
            {treats.data?.jar.on ? ` · Treat jar ${inr(treats.data.jar.unlocked_paise)}` : ""}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <PillLink to="/me/week">Open this week</PillLink>
          <PillLink to="/me/treats">Treats</PillLink>
        </div>
      </Panel>
    </section>
  );
}

/** A Me sub-page's frame. */
export function MePage({ children }: { children: React.ReactNode }) {
  return (
    <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1200px] px-4 py-6 md:px-8 md:py-8">
      {children}
    </main>
  );
}
