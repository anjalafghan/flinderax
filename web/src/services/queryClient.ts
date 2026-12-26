import { QueryClient } from "@tanstack/react-query";

// Data is fresh for 30 s: moving between pages reuses it instead of refetching on every mount.
// Pages that need a different staleTime set their own. Coming back to the tab or the network
// refetches what is stale (the defaults, written out so a later edit can't drop them): a page left
// open overnight must not keep showing yesterday's money.
export const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 30_000, refetchOnWindowFocus: true, refetchOnReconnect: true } },
});
