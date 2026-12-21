// A write that sends one Idempotency-Key per submit (a retry after no signal sends the same key, so the
// server does it once) and refreshes `refresh` when it is done.
import { useMutation, useQueryClient } from "@tanstack/react-query";

import api from "@/services/api";

const noSignal = (count: number, err: unknown) => count < 2 && err instanceof TypeError;

export function usePost<T, R = unknown>(refresh: readonly unknown[]) {
  const qc = useQueryClient();
  const m = useMutation({
    mutationFn: ({ url, body, key }: { url: string; body: T; key: string }) => api.post<R>(url, body, { headers: { "Idempotency-Key": key } }).then((r) => r.data),
    retry: noSignal,
    retryDelay: 300,
    onSettled: () => qc.invalidateQueries({ queryKey: refresh }),
  });
  return {
    isPending: m.isPending,
    error: m.error as Error | null,
    reset: m.reset,
    /** Resolves true when it landed; a failure is in `error`. */
    send: (url: string, body: T) =>
      m.mutateAsync({ url, body, key: crypto.randomUUID() }).then(
        () => true,
        () => false,
      ),
  };
}
