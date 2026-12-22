// On a slow line public/sw.js shows a saved copy and tells the page when the live answer lands
// (`{type: "late", url, ok}`). The query it feeds then asks again, and the worker hands over the answer
// it already has: no second download.
import type { QueryClient, QueryFilters } from "@tanstack/react-query";

import { noteLateFailure } from "@/hooks/useOffline";

/** The query a kept read feeds: one line for every address in the worker's `KEEP`. */
export function queryOf(path: string): QueryFilters | null {
  const url = new URL(path, "http://joy");
  switch (url.pathname) {
    case "/api/dashboard/summary":
      return { queryKey: ["plan"], exact: true };
    case "/api/today":
      return { queryKey: ["today"], exact: true };
    case "/api/bills/soon":
      return { queryKey: ["plan", "bills-soon"], exact: true };
    case "/api/goals":
      return { queryKey: ["goals"], exact: true };
    case "/api/ingest/transactions":
      return { queryKey: ["transactions", url.searchParams.get("month")], exact: true };
  }
  return /^\/api\/(dates|joy)\//.test(url.pathname) ? { queryKey: ["joy"] } : null;
}

export function listenForLate(qc: QueryClient): void {
  if (!("serviceWorker" in navigator)) return;
  navigator.serviceWorker.addEventListener("message", (e: MessageEvent) => {
    const m = e.data as { type?: string; url?: string; ok?: boolean } | null;
    if (m?.type !== "late" || !m.url) return;
    const { pathname, search } = new URL(m.url);
    if (!m.ok) return noteLateFailure(pathname + search);
    const filters = queryOf(pathname + search);
    if (filters) void qc.invalidateQueries(filters);
  });
}
