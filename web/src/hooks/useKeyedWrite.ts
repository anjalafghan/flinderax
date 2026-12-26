import { useMutation } from "@tanstack/react-query";
import { useRef } from "react";

/** A request that never got an answer: safe to send again under the same key. */
const noAnswer = (err: unknown) => err instanceof TypeError;
const NO_SIGNAL = "No signal. What you typed is still here: try again when you are back online.";

interface Options {
  /** What to refresh once it has settled, saved or refused. */
  refresh: () => Promise<unknown>;
  /**
   * What to say when no answer came, for a save whose answer the server never repeats (a secret). It is
   * then sent once per tap, each under a new key: the same key would only be refused.
   */
  lost?: string;
  /** Forget the answer as soon as nothing shows it (it holds a secret). */
  secret?: boolean;
}

/**
 * The one way the app saves with an Idempotency-Key. The key outlives a failure: the same thing sent
 * again after an error or a lost answer carries the same key, so the server does it once. A success
 * frees the key, and something different gets a new one. The same thing tapped twice before the button
 * has turned off is sent once.
 */
export function useKeyedWrite<V, R>(run: (body: V, key: string) => Promise<R>, { refresh, lost, secret }: Options) {
  const held = useRef<{ sig: unknown; key: string } | null>(null);
  const inFlight = useRef(new Set<unknown>());
  const m = useMutation({
    mutationFn: ({ body, key }: { body: V; key: string }) => run(body, key),
    // Offline, a paused save would leave the form disabled without a word: send it, fail, and say so.
    networkMode: "always",
    retry: (count, err) => !lost && count < 2 && noAnswer(err),
    retryDelay: 300,
    ...(secret ? { gcTime: 0 } : {}),
    onSettled: refresh,
  });
  return {
    isPending: m.isPending,
    error: noAnswer(m.error) ? new Error(lost ?? NO_SIGNAL) : (m.error as Error | null),
    data: m.data,
    reset: m.reset,
    /** Forget the held key: what it did has been undone, so the next tap is a new write. */
    forget: () => {
      held.current = null;
      m.reset();
    },
    /** The answer, or null when the same thing is already on its way. Rejects when it is refused. */
    send: (body: V): Promise<R> | null => {
      // Two files look alike as text, so a form is only the same as itself.
      const form = body instanceof FormData || Object.values(body ?? {}).some((v) => v instanceof FormData);
      const sig: unknown = form ? body : JSON.stringify(body);
      if (inFlight.current.has(sig)) return null;
      inFlight.current.add(sig);
      const before = held.current;
      const mine = !lost && before && before.sig === sig ? before : { sig, key: crypto.randomUUID() };
      held.current = mine;
      return m
        .mutateAsync({ body, key: mine.key })
        .then((data) => {
          if (held.current === mine) held.current = null;
          return data;
        })
        .finally(() => inFlight.current.delete(sig));
    },
  };
}
