// The fixed payments page's reads and writes. Writes go through the Money place's `useWrite` (one
// Idempotency-Key per submit, the plan refreshed after), and refresh the list too.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { CommitmentOut, IdOut, PutOffOut } from "@/services/generated";
import { useWrite } from "../api";

export const commitmentKeys = { all: ["commitments"] as const };

// TODO(task8): use generated type
/**
 * What the fixed payment create and update routes read (`http/money/plan.rs::CommitmentPayload`,
 * deserialize-only on the server, so not a generated type). An update writes `to_account_id`,
 * `start_month` and `end_month` as sent, so an edit sends back what is stored for them.
 */
export interface CommitmentPayload {
  commitment_id?: string;
  label: string;
  amount_paise: number;
  day_of_month: number;
  account_id: string | null;
  to_account_id: string | null;
  category: string;
  /** Left out, the server takes the category's. */
  bucket?: string;
  frequency: "monthly" | "yearly";
  due_month: number | null;
  every_months: number;
  first_month: string | null;
  active: boolean;
  spread: boolean;
  start_month: string | null;
  end_month: string | null;
}

export type IdPayload = { id: string };

export const useCommitments = () =>
  useQuery({
    queryKey: commitmentKeys.all,
    queryFn: () => api.get<CommitmentOut[]>("/api/plan/commitment/list").then((r) => r.data),
  });

const refreshed = [commitmentKeys.all] as const;

export const useCreateCommitment = () => useWrite<CommitmentPayload, IdOut>("/api/plan/commitment/create", refreshed);
export const useUpdateCommitment = () => useWrite<CommitmentPayload>("/api/plan/commitment/update", refreshed);
export const useDeleteCommitment = () => useWrite<IdPayload>("/api/plan/commitment/delete", refreshed);
export const usePutOff = () => useWrite<IdPayload, PutOffOut>("/api/plan/commitment/put-off", refreshed);
export const usePutOffUndo = () => useWrite<IdPayload, PutOffOut>("/api/plan/commitment/put-off/undo", refreshed);
