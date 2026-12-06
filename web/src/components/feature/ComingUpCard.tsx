import { Link } from "react-router-dom";
import { Cake, CalendarClock, Flag, Heart, MessageCircle, Receipt, ShoppingBag, type LucideIcon } from "lucide-react";

import { useComingUp, type ComingUpEntry } from "@/services/comingUp";
import { cn } from "@/utils/cn";

const SHOWN = 6;

/** A bill this close gets its own warm row, so it is not lost among birthdays. */
const BILL_SOON_DAYS = 3;

/** Each kind has an icon and a dot on the rail; colour says what kind of thing it is. */
const KIND: Record<ComingUpEntry["kind"], { icon: LucideIcon; dot: string; ink: string }> = {
  bill: { icon: Receipt, dot: "bg-[hsl(var(--sys-orange))]", ink: "text-[hsl(var(--sys-orange))]" },
  date: { icon: Heart, dot: "bg-[hsl(var(--sys-pink))]", ink: "text-[hsl(var(--sys-pink))]" },
  birthday: { icon: Cake, dot: "bg-wheat", ink: "text-wheat" },
  follow_up: { icon: MessageCircle, dot: "bg-tint", ink: "text-tint" },
  milestone: { icon: Flag, dot: "bg-[hsl(var(--sys-purple))]", ink: "text-[hsl(var(--sys-purple))]" },
  goal_ready: { icon: ShoppingBag, dot: "bg-[hsl(var(--sys-green))]", ink: "text-[hsl(var(--sys-green))]" },
};

function BillSoon({ item }: { item: ComingUpEntry }) {
  return (
    <div className="flex items-center justify-between gap-3 rounded-xl bg-warn-tint px-3.5 py-2.5">
      <span className="flex min-w-0 flex-col">
        <Link to={item.link || "/money"} className="truncate text-[15px] font-semibold text-foreground no-underline hover:underline">
          {item.title}
        </Link>
        <span className="text-[13px] font-medium text-warn">Due {item.when.toLowerCase()}</span>
      </span>
      {item.detail && <span className="shrink-0 font-rounded text-[17px] font-semibold tabular-nums">{item.detail}</span>}
    </div>
  );
}

/**
 * Bills, planned dates, birthdays and follow-ups on one rail, soonest first. A bill due within a few
 * days sits in a warm row above it. Hidden when nothing is coming.
 */
export function ComingUpCard() {
  const { data } = useComingUp();
  const items = (data ?? []).slice(0, SHOWN);
  if (items.length === 0) return null;
  const soon = items.filter((i) => i.kind === "bill" && i.days_away <= BILL_SOON_DAYS);
  const rest = items.filter((i) => !soon.includes(i));

  return (
    <section aria-labelledby="coming-up-title" className="glass flex flex-col gap-4 rounded-2xl px-5 py-5 sm:px-6">
      <h2 id="coming-up-title" className="m-0 flex items-center gap-2.5 title-2">
        <CalendarClock className="h-6 w-6 shrink-0 text-muted-foreground" strokeWidth={1.6} aria-hidden />
        Coming up
      </h2>

      {soon.length > 0 && (
        <div className="flex flex-col gap-2">
          {soon.map((i) => (
            <BillSoon key={`${i.kind}-${i.on}-${i.title}`} item={i} />
          ))}
        </div>
      )}

      {rest.length > 0 && (
        <ol className="relative m-0 ml-[5px] flex list-none flex-col gap-4 border-l border-separator p-0 pl-5">
          {rest.map((i) => {
            const k = KIND[i.kind] ?? KIND.milestone;
            return (
              <li key={`${i.kind}-${i.on}-${i.title}`} className="relative flex flex-col gap-0.5">
                <span aria-hidden className={cn("absolute -left-[25px] top-[5px] h-2.5 w-2.5 rounded-full ring-4 ring-card", k.dot)} />
                <span className="text-[13px] font-medium text-muted-foreground">{i.when}</span>
                <span className="flex min-w-0 items-center gap-2">
                  <k.icon className={cn("h-4 w-4 shrink-0", k.ink)} strokeWidth={2} aria-hidden />
                  <Link to={i.link || "/"} className="min-w-0 truncate text-[15px] font-medium text-foreground no-underline hover:underline">
                    {i.title}
                  </Link>
                </span>
                {i.detail && <span className="pl-6 text-[13px] tabular-nums text-muted-foreground">{i.detail}</span>}
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}
