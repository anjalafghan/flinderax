// People's fixed word lists: the circles and the ways to catch up, as the server names them.
/** The circles, in the order the list shows them (the server's `CIRCLES`). */
export const CIRCLES = [
  { key: "family", label: "Family" },
  { key: "close", label: "Close friends" },
  { key: "friend", label: "Friends" },
  { key: "work", label: "Work" },
  { key: "other", label: "Other" },
] as const;

/** How a catch-up happened (the server's `CATCH_UP_KINDS`). */
export const CATCH_UP_KINDS = [
  { key: "call", label: "Call" },
  { key: "message", label: "Message" },
  { key: "met", label: "Met up" },
  { key: "visit", label: "Visit" },
  { key: "meal", label: "Coffee or a meal" },
  { key: "other", label: "Other" },
] as const;

export const kindLabel = (kind: string | null): string | null => CATCH_UP_KINDS.find((k) => k.key === kind)?.label ?? null;
