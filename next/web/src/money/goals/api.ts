// The goals page's reads and writes (the server's goal routes, borrow B2). Every write goes
// through the Money place's `useWrite`: one Idempotency-Key per submit, and once it lands the plan,
// the questions, the moves, the wants and both goal lists are read again.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { ArchivedGoal, GoalId, GoalPayload, GoalsOut } from "@/services/generated";
import type { Sendable } from "@/utils/sendable";
import { useWrite } from "../api";

export const goalKeys = {
  goals: ["goals"] as const,
  archived: ["goals", "archived"] as const,
};

export const useGoals = () => useQuery({ queryKey: goalKeys.goals, queryFn: () => api.get<GoalsOut>("/api/goals").then((r) => r.data) });
export const useArchivedGoals = () =>
  useQuery({ queryKey: goalKeys.archived, queryFn: () => api.get<ArchivedGoal[]>("/api/goals/archived").then((r) => r.data) });

/** The server's `GoalPayload`: the form's "By" is `target_date` (PF-I11: a `by` would be dropped); `goal_id` only on update. */
export type GoalBody = Sendable<GoalPayload>;

/** Both goal lists sit under `["goals"]`, so one key refreshes them. */
const also = [goalKeys.goals] as const;

export const useCreateGoal = () => useWrite<GoalBody, GoalId>("/api/goals/create", also);
export const useUpdateGoal = () => useWrite<GoalBody, GoalId>("/api/goals/update", also);
export const useArchiveGoal = () => useWrite<{ goal_id: string }>("/api/goals/archive", also);
export const useUnarchiveGoal = () => useWrite<{ goal_id: string }>("/api/goals/unarchive", also);
/** Negative takes money back out. */
export const useContribute = () => useWrite<{ goal_id: string; amount_paise: number; note?: string }>("/api/goals/contribute", also);
export const useBoughtGoal = () => useWrite<{ goal_id: string }>("/api/goals/bought", also);
export const useSkipGoal = () => useWrite<{ goal_id: string; skip: boolean }>("/api/goals/skip", also);
