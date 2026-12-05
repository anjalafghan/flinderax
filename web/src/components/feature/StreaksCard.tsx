import { useEffect } from "react";
import {
  CalendarCheck,
  Flame,
  Heart,
  PiggyBank,
  Upload,
  type LucideIcon,
} from "lucide-react";

import { useStreaks, type Streak } from "@/services/streaks";
import { success } from "@/utils/motion";
import {
  milestoneFor,
  milestoneKey,
  streakHeadline,
  streakLine,
  unitLabel,
  type StreakKind,
} from "@/utils/streaks";
import { cn } from "@/utils/cn";
import { RewardChips } from "@/components/feature/RewardChips";
import { useRewards } from "@/services/rewards";
import { forStreak } from "@/utils/rewards";
import { storageGet, storageSet } from "@/utils/storage";

/**
 * Each run has its own system colour, on its icon: keeping up orange, saving green, showing up blue, dates pink.
 */
const META: Record<
  StreakKind,
  {
    title: string;
    icon: LucideIcon;
    c: string;
  }
> = {
  logging: {
    title: "Keeping up",
    icon: Flame,
    c: "coral",
  },
  saved: {
    title: "Saving",
    icon: PiggyBank,
    c: "mint",
  },
  dates: {
    title: "Dates",
    icon: Heart,
    c: "rose",
  },
  activity: {
    title: "Showing up",
    icon: Upload,
    c: "sky",
  },
};

function seen(key: string): boolean {
  return storageGet(key) !== null;
}

function remember(key: string): void {
  // Without storage the celebration may repeat; that is harmless.
  storageSet(key, "1");
}

function Tile({ kind, streak }: { kind: StreakKind; streak: Streak }) {
  const { title, icon: Icon, c } = META[kind];
  const alive = streak.current > 0;
  const { data: rewards } = useRewards();
  return (
    <li className="relative flex min-w-0 flex-col gap-2 rounded-xl bg-raised px-4 py-4">
      <div className="flex items-center gap-2 text-[13px] font-medium text-muted-foreground">
        <span
          aria-hidden
          className={cn(
            "inline-flex h-7 w-7 items-center justify-center rounded-[8px]",
            alive ? "text-white" : "",
          )}
          style={{
            background: alive ? `hsl(var(--c-${c}))` : `hsl(var(--c-${c}) / 0.15)`,
            color: alive ? undefined : `hsl(var(--c-${c}))`,
          }}
        >
          <Icon
            className="h-4 w-4"
            strokeWidth={1.8}
          />
        </span>
        {title}
      </div>
      <p className="m-0 font-rounded text-[24px] leading-none">
        {streakHeadline(kind, streak)}
      </p>
      <p className="m-0 text-[13px] leading-snug text-muted-foreground">
        {streakLine(kind, streak)}
      </p>
      {streak.best > streak.current && streak.current > 0 && (
        <p className="m-0 text-xs text-muted-foreground">
          Best: {unitLabel(kind, streak.best)}
        </p>
      )}
      <RewardChips rewards={forStreak(rewards?.rewards, kind)} />
    </li>
  );
}

/** Runs worth cheering for. Hidden until there is something to cheer. */
export function StreaksCard() {
  const { data } = useStreaks();

  // The first time a run lands on a milestone, celebrate it once.
  useEffect(() => {
    if (!data) return;
    const kinds: [StreakKind, Streak | null][] = [
      ["logging", data.logging],
      ["saved", data.saved],
      ["dates", data.dates],
      ["activity", data.activity],
    ];
    for (const [kind, s] of kinds) {
      const n = s ? milestoneFor(kind, s.current) : null;
      if (n === null) continue;
      const key = milestoneKey(kind, n);
      if (seen(key)) continue;
      remember(key);
      success();
      break;
    }
  }, [data]);

  if (!data) return null;
  const tiles: [StreakKind, Streak][] = [
    ["logging", data.logging],
    ["saved", data.saved],
    ["activity", data.activity],
  ];
  if (data.dates) tiles.push(["dates", data.dates]);
  if (tiles.every(([, s]) => s.current === 0 && s.best === 0)) return null;

  return (
    <section aria-label="Your streaks" className="my-6 w-full">
      <div className="mb-3 flex items-center gap-2">
        <CalendarCheck
          className="h-6 w-6 text-brand"
          strokeWidth={1.6}
          aria-hidden
        />
        <h2 className="brand-text m-0 title-2">
          Your streaks
        </h2>
      </div>
      <ul className="m-0 grid list-none grid-cols-[repeat(auto-fit,minmax(220px,1fr))] gap-3 p-0">
        {tiles.map(([kind, s]) => (
          <Tile key={kind} kind={kind} streak={s} />
        ))}
      </ul>
    </section>
  );
}
