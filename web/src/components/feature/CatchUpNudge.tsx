import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { Sun } from "lucide-react";

import { Button } from "@/components/ui/button";
import { toast } from "@/components/ui/toast";
import { useAddTouch } from "@/components/feature/people/mutations";
import { getPeople, peopleKey } from "@/services/people";
import { daysBetween, localIsoDate } from "@/utils/planner";
import { success } from "@/utils/motion";

/**
 * One gentle line on Today: the person most overdue for a catch-up, and a single tap to say you
 * called. Hidden when everyone is in rhythm.
 */
export function CatchUpNudge() {
  const { data } = useQuery({ queryKey: peopleKey, queryFn: getPeople, retry: 1 });
  const addTouch = useAddTouch();
  const person =
    data?.catch_up.find((p) => p.status === "overdue") ?? data?.catch_up.find((p) => p.status === "due_soon");
  if (!person) return null;

  const today = localIsoDate();
  const ago = person.last_contact_on ? daysBetween(person.last_contact_on, today) : null;
  const first = person.name.split(" ")[0];
  const line =
    ago === null
      ? `No catch-up with ${first} logged yet`
      : ago <= 1
        ? `Talked to ${first} ${ago === 0 ? "today" : "yesterday"}`
        : `Last talked to ${first} ${ago} days ago`;

  return (
    <aside
      aria-label={`Catch up with ${person.name}`}
      className="flex flex-wrap items-center justify-between gap-3 rounded-2xl bg-[hsl(var(--wheat)/0.14)] px-4 py-3"
    >
      <span className="flex min-w-0 items-center gap-3">
        <Sun className="h-5 w-5 shrink-0 text-wheat" strokeWidth={1.9} aria-hidden />
        <span className="flex min-w-0 flex-col">
          <Link to={`/people/${person.id}`} className="text-[15px] font-semibold text-foreground no-underline hover:underline">
            {line}
          </Link>
          <span className="text-[13px] text-muted-foreground">Time to catch up?</span>
        </span>
      </span>
      <Button
        size="sm"
        variant="secondary"
        disabled={addTouch.isPending}
        onClick={() =>
          addTouch.mutate(
            { personId: person.id, input: { kind: "call", on_day: today } },
            {
              onSuccess: () => {
                success();
                toast.success(`Logged a call with ${first}`);
              },
              onError: () => toast.error(`Couldn't log the call with ${first}. Try again.`),
            },
          )
        }
      >
        Called today
      </Button>
    </aside>
  );
}
