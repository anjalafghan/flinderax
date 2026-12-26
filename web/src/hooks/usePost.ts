// A write to an address chosen at the tap, through the app's one keyed save (`useKeyedWrite`).
import { useQueryClient } from "@tanstack/react-query";

import api from "@/services/api";
import { useKeyedWrite } from "./useKeyedWrite";

export function usePost<T, R = unknown>(refresh: readonly unknown[]) {
  const qc = useQueryClient();
  const w = useKeyedWrite<{ url: string; body: T }, R>(
    ({ url, body }, key) => api.post<R>(url, body, { headers: { "Idempotency-Key": key } }).then((r) => r.data),
    { refresh: () => qc.invalidateQueries({ queryKey: refresh }) },
  );
  return {
    isPending: w.isPending,
    error: w.error,
    reset: w.reset,
    /** Resolves true when it landed; a failure is in `error`. False too for a second tap of the same thing. */
    send: async (url: string, body: T) => {
      const sent = w.send({ url, body });
      return sent === null ? false : sent.then(() => true, () => false);
    },
  };
}
