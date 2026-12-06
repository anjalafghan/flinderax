import { useState } from "react";
import { Plus } from "lucide-react";
import { toast } from "@/components/ui/toast";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import {
  useAddDietHabit,
  useRemoveDietHabit,
  useUpdateDietHabit,
  type DietOverview,
  type NewHabit,
} from "@/services/diet";

const SECTION =
  "relative flex flex-col gap-4 overflow-hidden glass rounded-2xl p-5";
const MAX_HABITS = 5;
const DAYS = [1, 2, 3, 4, 5, 6, 7];

/** Presets, custom habits, a days target for each, and a way to stop tracking one. */
export function HabitPicker({ overview }: { overview: DietOverview }) {
  const add = useAddDietHabit();
  const update = useUpdateDietHabit();
  const remove = useRemoveDietHabit();
  const [label, setLabel] = useState("");
  const [target, setTarget] = useState("5");
  const [error, setError] = useState<string | null>(null);
  // Adding is tucked away until asked for; with no habits yet it starts open.
  const [open, setOpen] = useState(
    () => overview.habits.filter((h) => h.active).length === 0,
  );

  const active = overview.habits.filter((h) => h.active);
  const presets = overview.presets.filter(
    (p) => !active.some((h) => h.preset_key === p.key),
  );
  const full = active.length >= MAX_HABITS;

  const onError = (e: Error) =>
    toast.error(e.message || "Couldn't save that. Try again.");

  const addHabit = (input: NewHabit) => {
    setError(null);
    add.mutate(input, {
      onSuccess: () => toast.success(`Now tracking ${input.label}.`),
      onError,
    });
  };

  const addCustom = () => {
    const text = label.trim();
    const days = Number(target);
    if (text.length < 1 || text.length > 60) {
      setError("Give the habit a name of up to 60 letters.");
      return;
    }
    addHabit({ label: text, target_days: days });
    setLabel("");
  };

  return (
    <section aria-labelledby="health-habits-title" className={SECTION}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <h2 id="health-habits-title" className="m-0 title-2">
            Your habits
          </h2>
          <p className="m-0 text-sm text-muted-foreground">
            {`Up to ${MAX_HABITS} at a time. Each one is a weekly target.`}
          </p>
        </div>
        <Button
          variant={open ? "outline" : "default"}
          size="sm"
          aria-expanded={open}
          aria-controls="habit-add-panel"
          disabled={full && !open}
          onClick={() => setOpen((o) => !o)}
        >
          {open ? (
            "Done adding"
          ) : (
            <>
              <Plus className="mr-1 h-4 w-4" aria-hidden />
              {`Add habit (${active.length}/${MAX_HABITS})`}
            </>
          )}
        </Button>
      </div>

      {active.length > 0 ? (
        <ul className="ledger divide-y divide-separator border-t border-separator">
          {active.map((h) => (
            <li
              key={h.id}
              className="flex flex-wrap items-center justify-between gap-3 py-2.5"
            >
              <span className="text-[15px]">{h.label}</span>
              <span className="flex items-center gap-2">
                <Label htmlFor={`habit-target-${h.id}`} className="sr-only">
                  {`Days a week for ${h.label}`}
                </Label>
                <Select
                  id={`habit-target-${h.id}`}
                  className="h-9 w-auto pr-8 text-[13px]"
                  value={String(h.target_days)}
                  onChange={(e) =>
                    update.mutate(
                      {
                        id: h.id,
                        patch: { target_days: Number(e.target.value) },
                      },
                      { onError },
                    )
                  }
                >
                  {DAYS.map((d) => (
                    <option key={d} value={d}>
                      {`${d} ${d === 1 ? "day" : "days"} / week`}
                    </option>
                  ))}
                </Select>
                <Button
                  variant="outline"
                  size="sm"
                  className="hover:text-over"
                  aria-label={`Stop tracking ${h.label}`}
                  onClick={() =>
                    remove.mutate(h.id, {
                      onSuccess: () =>
                        toast.success(`Stopped tracking ${h.label}.`),
                      onError,
                    })
                  }
                >
                  Stop
                </Button>
              </span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="empty-note m-0">
          No habits yet. Add one to start counting days each week.
        </p>
      )}

      {full && (
        <p className="m-0 text-[13px] text-muted-foreground">
          You can track up to five at a time. Stop one to add another.
        </p>
      )}

      {open && !full && (
        <div
          id="habit-add-panel"
          className="flex flex-col gap-4 border-t border-separator pt-4"
        >
          {presets.length > 0 && (
            <div className="flex flex-col gap-2">
              <h3 className="m-0 text-[13px] font-semibold text-muted-foreground">
                Start from one of these
              </h3>
              <div className="flex flex-wrap gap-2">
                {presets.map((p) => (
                  <Button
                    key={p.key}
                    variant="outline"
                    size="sm"
                    disabled={add.isPending}
                    onClick={() =>
                      addHabit({
                        label: p.label,
                        preset_key: p.key,
                        target_days: p.target_days,
                      })
                    }
                  >
                    {`${p.label}, ${p.target_days} days`}
                  </Button>
                ))}
              </div>
            </div>
          )}

          <form
            className="flex flex-wrap items-end gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              addCustom();
            }}
          >
            <div className="field min-w-[12rem] flex-1">
              <Label htmlFor="habit-custom-label">Or your own habit</Label>
              <Input
                id="habit-custom-label"
                value={label}
                maxLength={60}
                placeholder="e.g. Stretch after work"
                onChange={(e) => setLabel(e.target.value)}
              />
            </div>
            <div className="field w-28">
              <Label htmlFor="habit-custom-target">Days a week</Label>
              <Select
                id="habit-custom-target"
                value={target}
                onChange={(e) => setTarget(e.target.value)}
              >
                {DAYS.map((d) => (
                  <option key={d} value={d}>
                    {d}
                  </option>
                ))}
              </Select>
            </div>
            <Button type="submit" disabled={add.isPending}>
              Add habit
            </Button>
            {error && (
              <p role="alert" className="m-0 w-full text-sm text-destructive">
                {error}
              </p>
            )}
          </form>
        </div>
      )}
    </section>
  );
}
