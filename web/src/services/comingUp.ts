import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";

/** One thing on the way: a bill, a planned date, a birthday, a follow-up or a milestone. */
export interface ComingUpEntry {
  on: string;
  kind: "bill" | "date" | "birthday" | "follow_up" | "milestone" | "goal_ready";
  title: string;
  /** For bills and dates, the amount still to cover, already formatted. */
  detail: string;
  link: string;
  days_away: number;
  when: string;
}

export const comingUpKey = ["coming-up"] as const;

/** The next fortnight, soonest first. Today's card and the life-balance strip share it. */
export const useComingUp = () =>
  useQuery({
    queryKey: comingUpKey,
    queryFn: async () =>
      (await api.get<{ items: ComingUpEntry[] }>("/api/coming-up?days=14")).data.items,
    retry: 1,
  });
