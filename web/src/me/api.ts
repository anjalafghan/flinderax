// Me's reads and writes for the Claude connector's tokens and the bank-texts key. Both secrets (a
// new token, a new key) come back once, from a POST: they are handed to the asking card and never
// kept in the query or mutation caches, in storage or in a URL.
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { useKeyedWrite } from "@/hooks/useKeyedWrite";
import api from "@/services/api";
import type { MonthReview, AuditView, CreateToken, CreatedToken, HealthOut, KeyStatus, LinkOut, NewKey, TokenView } from "@/services/generated";

export const meKeys = {
  /** The token list; the audit sits under it, so a change to tokens refreshes both. */
  tokens: ["tokens"] as const,
  audit: ["tokens", "audit"] as const,
  ingestKey: ["ingest", "key"] as const,
  calendar: ["reminders", "link"] as const,
};

export const useTokens = () => useQuery({ queryKey: meKeys.tokens, queryFn: () => api.get<TokenView[]>("/api/tokens").then((r) => r.data) });
export const useTokenAudit = () => useQuery({ queryKey: meKeys.audit, queryFn: () => api.get<AuditView[]>("/api/tokens/audit").then((r) => r.data) });
export const useKeyStatus = () => useQuery({ queryKey: meKeys.ingestKey, queryFn: () => api.get<KeyStatus>("/api/ingest/key/status").then((r) => r.data) });

/**
 * The app's keyed save (`useKeyedWrite`), refreshing `refresh` when done. The answer goes
 * only to `onSuccess`: the mutation is reset as soon as it lands and is never cached (`gcTime: 0`),
 * so a secret in it lives only in the card that shows it.
 *
 * `lost`, for a POST that answers a secret: it is never retried, because a request that reached the
 * server but lost its answer would be retried into a 409 (a secret's answer is never replayed), and
 * the person sees `lost` instead of a network error.
 */
function usePost<T, R>(refresh: readonly unknown[], lost?: string) {
  const qc = useQueryClient();
  const w = useKeyedWrite<{ url: string; body: T }, R>(
    ({ url, body }, key) => api.post<R>(url, body, { headers: { "Idempotency-Key": key } }).then((r) => r.data),
    { refresh: () => qc.invalidateQueries({ queryKey: refresh }), lost, secret: true },
  );
  return {
    isPending: w.isPending,
    error: w.error,
    reset: w.reset,
    submit: (url: string, body: T, onSuccess?: (data: R) => void) =>
      void w.send({ url, body })?.then(
        (data) => {
          w.reset();
          onSuccess?.(data);
        },
        () => {},
      ),
  };
}

export const useCreateToken = () => {
  const post = usePost<CreateToken, CreatedToken>(meKeys.tokens, "It may have worked. If you didn't see a token, check the list and revoke any you don't recognise.");
  return { ...post, submit: (body: CreateToken, onSuccess: (t: CreatedToken) => void) => post.submit("/api/tokens", body, onSuccess) };
};
export const useRevokeToken = () => {
  const post = usePost<Record<string, never>, { ok: boolean }>(meKeys.tokens);
  return { ...post, submit: (id: string) => post.submit(`/api/tokens/${encodeURIComponent(id)}/revoke`, {}) };
};
/** The private calendar link (made on first read). */
export const useCalendarLink = () => useQuery({ queryKey: meKeys.calendar, queryFn: () => api.get<LinkOut>("/api/reminders/link").then((r) => r.data) });

/** A new calendar link: the old one stops working at once. */
export const useNewCalendarLink = () => {
  const post = usePost<Record<string, never>, LinkOut>(meKeys.calendar);
  return { ...post, submit: () => post.submit("/api/reminders/link/reset", {}) };
};

export const useRotateKey = () => {
  const post = usePost<Record<string, never>, NewKey>(
    meKeys.ingestKey,
    "It may have worked. If you didn't see a new key, make another: the old one may have stopped working.",
  );
  return { ...post, submit: (onSuccess: (k: NewKey) => void) => post.submit("/api/ingest/key/rotate", {}, onSuccess) };
};

export const healthKey = ["health"] as const;
export const useHealth = () => useQuery({ queryKey: healthKey, queryFn: () => api.get<HealthOut>("/api/health").then((r) => r.data) });

/** The review of one finished pay period (`start` is a period's first day; the last one when left out). */
export const reviewKey = (start?: string) => ["review", start ?? "last"] as const;
export const useReview = (start?: string) =>
  useQuery({ queryKey: reviewKey(start), queryFn: () => api.get<MonthReview>(start ? `/api/review/month?start=${encodeURIComponent(start)}` : "/api/review/month").then((r) => r.data) });
