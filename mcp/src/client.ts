// A client for joy's API (next). It reads with GET, and writes only to WRITE_PATHS and WRITE_PATTERNS:
// a transaction's category, a reserve credit's purpose, an account's balance, the bank-text parser,
// clearing an inbox item, linking Dates payments to a date, filling in or editing a hand-marked day's slip,
// merging a jar slip into one, a fixed payment (added or changed, never deleted), a card's statement and due days, a transaction
// typed in or fixed, and a payee's untagged rows tagged. No other path can be written, whatever a
// tool asks for. It never deletes a transaction.
// Auth is the caller's own scoped API token (JOY_TOKEN, or the remote caller's Bearer): the server
// checks its scopes per path and audits every write. There is no password sign-in.
// Nothing here logs a path or a token.

export interface ClientConfig {
  baseUrl: string;
  token: string;
  fetch?: typeof fetch;
}

export class JoyError extends Error {
  constructor(
    message: string,
    readonly status?: number,
  ) {
    super(message);
  }
}

export function configFromEnv(
  env: Record<string, string | undefined> = process.env,
): ClientConfig {
  const baseUrl = (env.JOY_URL ?? "https://joy.fly.dev").replace(/\/+$/, "");
  if (!env.JOY_TOKEN)
    throw new JoyError("Set JOY_TOKEN to a scoped API token (and optionally JOY_URL).");
  return { baseUrl, token: env.JOY_TOKEN };
}

export class JoyClient {
  private readonly doFetch: typeof fetch;

  constructor(private readonly cfg: ClientConfig) {
    this.doFetch = cfg.fetch ?? fetch;
  }

  /** Who this client reads as (server and token), for caching one person's data apart from
   * another's. It holds the token: hash it before keeping it anywhere. */
  get identity(): string {
    return `${this.cfg.baseUrl}\n${this.cfg.token}`;
  }

  /** GET `path` (must start with /api/) and return the parsed JSON. */
  async get(
    path: string,
    query?: Record<string, string | number | undefined>,
  ): Promise<unknown> {
    if (!path.startsWith("/api/"))
      throw new JoyError("Only /api/ paths can be read.");
    const url = new URL(this.cfg.baseUrl + path);
    for (const [k, v] of Object.entries(query ?? {}))
      if (v !== undefined) url.searchParams.set(k, String(v));
    return this.send(url, { method: "GET", headers: { accept: "application/json" } });
  }

  /**
   * POST to one of the few paths the connector may write (`writable`), always with an Idempotency-Key,
   * so a retry or a second run is done once. `anyway` saves what joy refused as entered twice. Any other path is refused before a request is made.
   */
  async post(path: string, body: unknown, key: string, anyway = false): Promise<unknown> {
    if (!writable(path)) throw new JoyError("That path cannot be written.");
    if (!key) throw new JoyError("A write needs an idempotency key.");
    return this.send(new URL(this.cfg.baseUrl + path), {
      method: "POST",
      headers: { "content-type": "application/json", "idempotency-key": key, ...(anyway ? { "x-add-anyway": "1" } : {}) },
      body: JSON.stringify(body),
    });
  }

  /** Sends with the bearer token and returns the JSON. A 404 is always plain "Not found." (a sealed
   * surprise must look like nothing); other failures carry joy's message. */
  private async send(url: URL, init: RequestInit): Promise<unknown> {
    const res = await this.doFetch(url, {
      ...init,
      headers: { ...(init.headers as Record<string, string>), authorization: `Bearer ${this.cfg.token}` },
    });
    if (res.status === 404) throw new JoyError("Not found.", 404);
    if (!res.ok) {
      const why = await res
        .json()
        .then((b) => {
          const { message, code } = (b ?? {}) as { message?: string; code?: string };
          return code === "duplicate" ? `${message} Ask the person: if both are real, call again with add_anyway.` : message;
        })
        .catch(() => undefined);
      throw new JoyError(why || `The joy server answered ${res.status}.`, res.status);
    }
    return res.json();
  }
}

/** Everything the connector can write (preflight F-I12: the cutover's write tools, D10, plus "Can I
 * afford it?", a POST that changes nothing). */
export const WRITE_PATHS = [
  // money_set_category and money_fix_transaction: one transaction's category, amount, day or payee.
  "/api/ingest/transactions/update",
  // money_add_transaction: one transaction typed by hand.
  "/api/ingest/transactions/create",
  // money_categorize_payee: a payee's untagged rows.
  "/api/ingest/payees/categorize",
  // money_payee_rule: how a remembered payee is filed from now on.
  "/api/ingest/rules/set",
  // money_set_transfer_purpose: what a reserve credit was for.
  "/api/moves/purpose",
  // money_set_balance: what an account holds now.
  "/api/account/update_balance",
  // money_parse_text: joy's own bank-text parser.
  "/api/ingest/parse",
  // money_dismiss_unrecognized: clearing an inbox item.
  "/api/ingest/unrecognized/dismiss",
  // dates_create_custom and dates_link_transactions: Dates payments made one date.
  "/api/dates/groups/confirm",
  // money_can_i_spend: a question, not a change.
  "/api/plan/afford",
  // money_payment_save and money_payment_end: a fixed payment (ending one never deletes it).
  "/api/plan/commitment/create",
  "/api/plan/commitment/update",
  // money_payment_delete: a fixed payment removed for good (switched-off duplicates).
  "/api/plan/commitment/delete",
  // money_goal_save, money_goal_put_away, money_goal_skip: a goal changed, put away or skipped.
  "/api/goals/update",
  "/api/goals/archive",
  "/api/goals/skip",
  // money_card_days: a card's statement and due day (the rest of the card is sent back as read).
  "/api/card/update",
  // money_card_days and money_card_bill read a card through POSTs that change nothing.
  "/api/card/get_card",
  "/api/card/breakdown",
];
/** Writes whose path carries an id: filling in or editing a hand-marked day's slip, and merging a jar slip
 * into one (the server allows both only on a day marked by hand, and archives the jar slip, never deletes it). */
export const WRITE_PATTERNS = [/^\/api\/dates\/slips\/\d+\/(dress|merge)$/];

export const writable = (path: string) =>
  WRITE_PATHS.includes(path) || WRITE_PATTERNS.some((re) => re.test(path));
