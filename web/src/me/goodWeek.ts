// The week and the treat jar's reads and writes (Stage 4). Every write sends one Idempotency-Key
// per submit (`useWrite`) and refreshes the week, the treats, the plan and the wants.
import { useQuery } from "@tanstack/react-query";

import { useWrite } from "@/money/api";
import api from "@/services/api";
import type { EnjoyBody, FoodBody, ShareBody, Sharing, TargetsBody, TickBody, TreatBudgetBody, TreatsOut, WeekOut, WeekSettingsOut } from "@/services/generated";

export const weekKeys = { week: ["week"] as const, treats: ["treats"] as const, settings: ["week", "settings"] as const };
const both = [weekKeys.week, weekKeys.treats];

export const useWeek = () => useQuery({ queryKey: weekKeys.week, queryFn: () => api.get<WeekOut>("/api/week").then((r) => r.data) });
export const useTreats = () => useQuery({ queryKey: weekKeys.treats, queryFn: () => api.get<TreatsOut>("/api/treats").then((r) => r.data) });

export const useWeekSettings = () =>
  useQuery({ queryKey: weekKeys.settings, queryFn: () => api.get<WeekSettingsOut>("/api/week/settings").then((r) => r.data) });
export const useTargets = () => useWrite<TargetsBody, WeekOut>("/api/week/targets", both);
export const useTick = () => useWrite<TickBody, WeekOut>("/api/week/tick", both);
export const useFood = () => useWrite<FoodBody, WeekOut>("/api/week/food", both);
export const useShareHabits = () => useWrite<ShareBody, Sharing>("/api/week/share", [weekKeys.week]);
export const useEnjoy = () => useWrite<EnjoyBody, TreatsOut>("/api/treats/enjoy", both);
export const useCancelTreat = () => useWrite<{ claim_id: string }, TreatsOut>("/api/treats/enjoy/cancel", both);
export const useTreatMoved = () => useWrite<{ take_back_id: string }, TreatsOut>("/api/treats/moved", both);
export const useTreatBudget = () => useWrite<TreatBudgetBody, TreatsOut>("/api/treats/budget", both);
export const useSaveTreat = (edit: boolean) => useWrite<Record<string, unknown>, TreatsOut>(edit ? "/api/treats/update" : "/api/treats/create", both);
export const useArchiveTreat = () => useWrite<{ treat_id: string }, TreatsOut>("/api/treats/archive", both);
export const useTreatSettings = () => useWrite<{ on: boolean }, TreatsOut>("/api/treats/settings", both);
