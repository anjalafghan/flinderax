// The fixed payments page's reads and writes. Writes go through the Money place's `useWrite` (one
// Idempotency-Key per submit, the plan refreshed after), and refresh the list too.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { CommitmentOut, CommitmentPayload, IdOut, PutOffOut } from "@/services/generated";
import type { Sendable } from "@/utils/sendable";
import { useWrite } from "../api";

export const commitmentKeys = { all: ["commitments"] as const };

/**
 * What the fixed payment create and update routes read. An update writes `to_account_id`,
 * `start_month` and `end_month` as sent, so an edit sends back what is stored for them.
 */
export type CommitmentBody = Sendable<CommitmentPayload>;

export type IdPayload = { id: string };

export const useCommitments = () =>
  useQuery({
    queryKey: commitmentKeys.all,
    queryFn: () => api.get<CommitmentOut[]>("/api/plan/commitment/list").then((r) => r.data),
  });

const refreshed = [commitmentKeys.all, ["bills"]] as const;

export const useCreateCommitment = () => useWrite<CommitmentBody, IdOut>("/api/plan/commitment/create", refreshed);
export const useUpdateCommitment = () => useWrite<CommitmentBody>("/api/plan/commitment/update", refreshed);
export const useDeleteCommitment = () => useWrite<IdPayload>("/api/plan/commitment/delete", refreshed);
export const usePutOff = () => useWrite<IdPayload, PutOffOut>("/api/plan/commitment/put-off", refreshed);
export const usePutOffUndo = () => useWrite<IdPayload, PutOffOut>("/api/plan/commitment/put-off/undo", refreshed);
