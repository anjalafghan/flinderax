import { authHeadersFor } from "@/session";
import { storageGet } from "@/utils/storage";

// Writes that must not be lost when there is no signal: a transaction typed on a phone, a new slip,
// a check-in. Each is sent with an Idempotency-Key; if the network fails it waits on the phone with
// that same key and is sent when the signal is back. The server does it once however often it is sent.

const STORE = "joy-outbox-v1";

/** What to tell someone whose write is waiting for a signal. */
export const QUEUED_NOTE =
  "No signal: saved on this phone. It will be sent when you are back online.";

export interface Queued {
  key: string;
  url: string;
  body: unknown;
  label: string;
  /** Session that created this write; legacy unscoped entries are never transmitted. */
  sessionId?: string;
}

export function loadQueue(): Queued[] {
  try {
    return JSON.parse(localStorage.getItem(STORE) ?? "[]") as Queued[];
  } catch {
    return [];
  }
}

function save(q: Queued[]) {
  try {
    localStorage.setItem(STORE, JSON.stringify(q));
  } catch {
    /* storage blocked: the item is lost with the tab, which is no worse than before */
  }
}

export function enqueue(item: Queued) {
  const sessionId = storageGet("token");
  if (!sessionId) return;
  save([...loadQueue(), { ...item, sessionId }]);
}

/** The header that makes a POST happen once however often it is sent (the server's Idempotency-Key layer). */
export const idempotencyHeader = (key: string): Record<string, string> => ({
  "Idempotency-Key": key,
});

const post = (url: string, body: unknown, key: string) =>
  fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      ...idempotencyHeader(key),
      ...authHeadersFor(storageGet("token")),
    },
    body: JSON.stringify(body),
  });

/**
 * Sends a POST. If the network is down it is kept for later. A refusal from the server comes back as the response.
 * `key` is the Idempotency-Key to send; pass one when the body also carries it, so both agree.
 */
export async function sendOrQueue(
  url: string,
  body: unknown,
  label: string,
  key: string = crypto.randomUUID(),
): Promise<{ queued: boolean; response?: Response }> {
  try {
    return { queued: false, response: await post(url, body, key) };
  } catch {
    if (!storageGet("token")) return { queued: false };
    enqueue({ key, url, body, label });
    return { queued: true };
  }
}

/** Sends what is waiting, oldest first. Stops at the first network or server failure (or a 409: still being handled); drops (and names) what the server refuses. */
export async function flush(): Promise<{
  sent: number;
  dropped: string[];
  left: number;
}> {
  const sessionId = storageGet("token");
  const all = loadQueue();
  let queue = sessionId ? all.filter((item) => item.sessionId === sessionId) : [];
  const otherSessions = all.filter((item) => item.sessionId !== sessionId);
  let sent = 0;
  const dropped: string[] = [];
  while (queue.length > 0) {
    const item = queue[0]!;
    let res: Response;
    try {
      res = await post(item.url, item.body, item.key);
    } catch {
      break;
    }
    // An expired login is recoverable: retain the write until this session is authenticated again.
    // A 409 means the server is still handling an earlier send with this key: keep it and try later.
    if (res.status >= 500 || res.status === 401 || res.status === 409) break;
    if (res.ok) sent += 1;
    else dropped.push(item.label);
    queue = queue.slice(1);
    save([...otherSessions, ...queue]);
  }
  return { sent, dropped, left: queue.length };
}

/** The line to show after a flush, or nothing when there is nothing to say. */
export function describeFlush(r: {
  sent: number;
  dropped: string[];
  left: number;
}): string | null {
  if (r.sent === 0 && r.dropped.length === 0) return null;
  const sent =
    r.sent > 0
      ? `Sent ${r.sent} saved ${r.sent === 1 ? "item" : "items"}.`
      : "";
  const lost =
    r.dropped.length > 0 ? ` Couldn't save: ${r.dropped.join(", ")}.` : "";
  return (sent + lost).trim();
}
