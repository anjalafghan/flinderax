import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import api from "@/services/api";
import { toast } from "@/components/ui/toast";
import { keys } from "@/hooks/usePlanner";
import { rewardError } from "@/services/rewards";

export interface DisciplineDay {
  day: string;
  done: boolean;
  /** Can be ticked now: this week or last, not ahead of today. */
  can_change: boolean;
}

export interface DisciplineWeek {
  start: string;
  days: DisciplineDay[];
  done: number;
  /** Days it asks for: per_week, fewer in the week it started. */
  need: number;
  kept: boolean;
  skipped: boolean;
  can_skip: boolean;
}

export interface Discipline {
  discipline_id: string;
  name: string;
  per_week: number;
  kind: DisciplineKind;
  watch_words: string;
  watch_category: string | null;
  this_week: DisciplineWeek;
  last_week: DisciplineWeek | null;
  /** Kept weeks in a row. */
  run: number;
  best_run: number;
  /** One per week kept by doing it. */
  stars: number;
  /** Let-offs still free this month (0 or 1). */
  skips_left: number;
  done_today: boolean;
  today_note: string;
  /** Read from the bank feed: no debit it watches for today, so far. */
  today_clean: boolean | null;
}

/** days: ticked by hand. abstain: read from the bank texts. */
export type DisciplineKind = "days" | "abstain";

/** treat: free or from the fund. wildcard: pick a slip from the jar. partner: your partner owes it. */
export type DisciplineRewardKind = "treat" | "wildcard" | "partner";

export type DisciplineRewardState = "locked" | "earned" | "claimed";

export interface DisciplineReward {
  reward_id: string;
  name: string;
  kind: DisciplineRewardKind;
  /** null: unlocks on full weeks (every discipline kept). */
  discipline_id: string | null;
  weeks_target: number;
  progress: number;
  cost_paise: number;
  state: DisciplineRewardState;
  claimed_on: string | null;
  /** A partner reward your partner has given you. */
  done_on: string | null;
}

export interface Perk {
  perk_id: string;
  name: string;
  note: string;
  stars: number;
}

export interface StarSpend {
  spend_id: string;
  name: string;
  stars: number;
  spent_on: string;
}

export interface Stars {
  earned: number;
  spent: number;
  balance: number;
  perks: Perk[];
  recent: StarSpend[];
}

/** A partner reward your partner claimed: you owe it. */
export interface Owed {
  reward_id: string;
  name: string;
  claimed_on: string;
}

export interface DisciplineFund {
  /** null until a monthly amount is set. */
  monthly_paise: number | null;
  paid_in_paise: number;
  spent_paise: number;
  balance_paise: number;
}

export interface DisciplineOverview {
  today: string;
  max_active: number;
  disciplines: Discipline[];
  full_run: number;
  /** Kept weeks this quarter, across disciplines. */
  quarter_kept: number;
  rewards: DisciplineReward[];
  fund: DisciplineFund;
  stars: Stars;
  partner_name: string | null;
  owed_by_me: Owed[];
}

export interface NewDiscipline {
  name: string;
  per_week: number;
  kind: DisciplineKind;
  watch_words?: string;
  watch_category?: string | null;
}

export interface DisciplineRewardInput {
  name: string;
  kind: DisciplineRewardKind;
  discipline_id: string | null;
  weeks_target: number;
  cost_paise: number;
}

export const disciplineKey = ["discipline"] as const;

const BASE = "/api/rewards/discipline";
const data = <T>(p: Promise<{ data: T }>) => p.then((r) => r.data);

export const disciplineApi = {
  overview: () => data(api.get<DisciplineOverview>(BASE)),
  create: (b: NewDiscipline) =>
    data(api.post<{ id: string }>(`${BASE}/create`, b)),
  remove: (discipline_id: string) =>
    data(api.post(`${BASE}/remove`, { discipline_id })),
  check: (b: { discipline_id: string; day: string; done: boolean; note?: string }) =>
    data(api.post(`${BASE}/check`, b)),
  skip: (b: { discipline_id: string; week_start: string; skip: boolean }) =>
    data(api.post(`${BASE}/skip`, b)),
  setFund: (monthly_paise: number) =>
    data(api.post(`${BASE}/fund`, { monthly_paise })),
  createReward: (b: DisciplineRewardInput) =>
    data(api.post<{ id: string }>(`${BASE}/rewards/create`, b)),
  removeReward: (reward_id: string) =>
    data(api.post(`${BASE}/rewards/remove`, { reward_id })),
  claimReward: (reward_id: string) =>
    data(api.post(`${BASE}/rewards/claim`, { reward_id })),
  unclaimReward: (reward_id: string) =>
    data(api.post(`${BASE}/rewards/unclaim`, { reward_id })),
  rewardDone: (reward_id: string) =>
    data(api.post(`${BASE}/rewards/done`, { reward_id })),
  createPerk: (b: { name: string; note: string; stars: number }) =>
    data(api.post<{ id: string }>(`${BASE}/perks/create`, b)),
  removePerk: (perk_id: string) =>
    data(api.post(`${BASE}/perks/remove`, { perk_id })),
  spendPerk: (perk_id: string) =>
    data(api.post(`${BASE}/perks/spend`, { perk_id })),
};

export const useDiscipline = () =>
  useQuery({ queryKey: disciplineKey, queryFn: disciplineApi.overview, retry: 1 });

/** Rewards waiting on you: unlocked ones to claim, and partner rewards you owe. For the nav badge. */
export const useDisciplineBadge = () =>
  useQuery({
    queryKey: disciplineKey,
    queryFn: disciplineApi.overview,
    retry: 1,
    staleTime: 5 * 60_000,
    refetchOnWindowFocus: false,
    select: (o) => o.rewards.filter((r) => r.state === "earned").length + o.owed_by_me.length,
  });

/** A partner reward claimed and not yet given. */
export const isOwed = (r: DisciplineReward) => r.kind === "partner" && r.state === "claimed" && !r.done_on;

/** `fund`: it changes what the fund holds, which the reserve's spare money leaves alone. */
function useDisciplineMutation<V>(fn: (v: V) => Promise<unknown>, success?: string, fund = false) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: () => {
      if (success) toast.success(success);
      void qc.invalidateQueries({ queryKey: disciplineKey });
      if (fund) void qc.invalidateQueries({ queryKey: keys.surplus });
    },
    onError: (e: unknown) => toast.error(rewardError(e)),
  });
}

export const useAddDiscipline = () =>
  useDisciplineMutation(disciplineApi.create, "Added. Start this week");
export const useRemoveDiscipline = () =>
  useDisciplineMutation(disciplineApi.remove, "Stopped");
export const useCheckDay = () => useDisciplineMutation(disciplineApi.check);
export const useSkipWeek = () => useDisciplineMutation(disciplineApi.skip);
export const useSetDisciplineFund = () =>
  useDisciplineMutation(disciplineApi.setFund, "Fund saved", true);
export const useAddDisciplineReward = () =>
  useDisciplineMutation(disciplineApi.createReward, "Reward set");
export const useRemoveDisciplineReward = () =>
  useDisciplineMutation(disciplineApi.removeReward, "Reward removed");
export const useClaimDisciplineReward = () =>
  useDisciplineMutation(disciplineApi.claimReward, "Enjoy it, you earned it!", true);
export const useUnclaimDisciplineReward = () =>
  useDisciplineMutation(disciplineApi.unclaimReward, "Claim taken back", true);
export const useRewardDone = () =>
  useDisciplineMutation(disciplineApi.rewardDone, "Marked done");
export const useAddPerk = () =>
  useDisciplineMutation(disciplineApi.createPerk, "On the menu");
export const useRemovePerk = () =>
  useDisciplineMutation(disciplineApi.removePerk, "Taken off the menu");
export const useSpendPerk = () =>
  useDisciplineMutation(disciplineApi.spendPerk, "Enjoy it");
