import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { AuditView, CreatedToken, TokenView } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Connector } from "./Connector";
import { ago } from "./format";

const realFetch = globalThis.fetch;
const HOUR = 3_600_000;
const iso = (msAgo: number) => new Date(Date.now() - msAgo).toISOString().replace(/\.\d+Z$/, "Z");

// Not a real token: a made-up value of the right shape.
const SECRET = "joy_TEST000000000000000000000000000000000000000000";

const made: CreatedToken = {
  token: SECRET,
  id: "tok9",
  name: "Laptop",
  scopes: ["money:read", "dates:read", "dates:write"],
  created_at: iso(0),
  expires_at: null,
};

const live: TokenView = {
  id: "tok1",
  name: "Phone",
  scopes: ["money:read", "dates:read"],
  created_at: iso(48 * HOUR),
  last_used_at: iso(2 * HOUR),
  expires_at: null,
  revoked_at: null,
};
const revoked: TokenView = { ...live, id: "tok2", name: "Old one", revoked_at: iso(HOUR) };

const audit: AuditView[] = Array.from({ length: 12 }, (_, i) => ({
  id: 100 - i,
  token_id: "tok1",
  method: "POST",
  route: i === 0 ? "/api/dates/groups/confirm" : "/api/ingest/parse",
  status: i === 0 ? 201 : 200,
  created_at: iso((i + 1) * HOUR),
}));

type Post = { url: string; body: unknown; key: string | null };
let posts: Post[];
let copied: string[];

/** Serves the list (after a create, the new token joins it as a TokenView), the audit and the POSTs. */
/** `"lost"`: a POST to /api/tokens reached the server but its answer never came back (a TypeError). */
function serve(reply: { status: number; body: unknown } | "lost" = { status: 201, body: made }) {
  let tokens: TokenView[] = [live, revoked];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      if (url === "/api/tokens" && reply === "lost") throw new TypeError("Load failed");
      if (reply === "lost") return new Response("{}", { status: 404 });
      if (url === "/api/tokens" && reply.status < 300) {
        const { id, name, scopes, created_at, expires_at } = made;
        tokens = [{ id, name, scopes, created_at, expires_at, last_used_at: null, revoked_at: null }, ...tokens];
      }
      if (url.endsWith("/revoke")) tokens = tokens.map((t) => (url.includes(t.id) ? { ...t, revoked_at: iso(0) } : t));
      return new Response(JSON.stringify(url.endsWith("/revoke") ? { ok: true } : reply.body), { status: url.endsWith("/revoke") ? 200 : reply.status });
    }
    if (url === "/api/tokens/audit") return new Response(JSON.stringify(audit), { status: 200 });
    if (url === "/api/tokens") return new Response(JSON.stringify(tokens), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
  copied = [];
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: async (t: string) => void copied.push(t) },
  });
  localStorage.clear();
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLInputElement;

describe("Claude connector", () => {
  test("names the address and ticks Read money, Read Dates and Change Dates", async () => {
    serve();
    renderPage(<Connector />);
    expect(await screen.findByRole("heading", { name: "Claude connector" })).toBeTruthy();
    expect(screen.getByText(`Connector address: ${location.origin}/mcp`)).toBeTruthy();
    expect(box("Read money").checked).toBe(true);
    expect(box("Change money").checked).toBe(false);
    expect(box("Read Dates").checked).toBe(true);
    expect(box("Change Dates").checked).toBe(true);
    expect(box("Dismiss bank texts").checked).toBe(false);
  });

  test("lists live tokens with their scopes and last use, never a revoked one", async () => {
    serve();
    renderPage(<Connector />);
    expect(await screen.findByText("Phone · Read money, Read Dates · last used 2 h ago")).toBeTruthy();
    expect(screen.queryByText(/Old one/)).toBeNull();
  });

  test("Make a token posts the name and scopes with a key, shows the token once, then never again", async () => {
    serve();
    renderPage(<Connector />);
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Laptop" } });
    fireEvent.click(screen.getByRole("button", { name: "Make a token" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/tokens");
    expect(posts[0]!.body).toEqual({ name: "Laptop", scopes: ["money:read", "dates:read", "dates:write"] });
    expect(posts[0]!.key).toBeTruthy();

    expect(await screen.findByText("Copy this token now: it is shown only once.")).toBeTruthy();
    expect(screen.getByText(SECRET)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await waitFor(() => expect(copied).toEqual([SECRET]));

    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByText("Laptop · Read money, Read Dates, Change Dates · not used yet")).toBeTruthy();
    expect(screen.queryByText(SECRET)).toBeNull();
    expect(document.body.innerHTML).not.toContain(SECRET);
    expect(JSON.stringify({ ...localStorage })).not.toContain(SECRET);
  });

  test("Expires sends expires_in_days, and Never leaves it out", async () => {
    serve();
    renderPage(<Connector />);
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Temp" } });
    fireEvent.change(screen.getByLabelText("Expires"), { target: { value: "90" } });
    fireEvent.click(screen.getByRole("button", { name: "Make a token" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ name: "Temp", scopes: ["money:read", "dates:read", "dates:write"], expires_in_days: 90 });
  });

  test("the chosen scopes are sent in the scope order", async () => {
    serve();
    renderPage(<Connector />);
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Inbox" } });
    fireEvent.click(box("Read Dates"));
    fireEvent.click(box("Change Dates"));
    fireEvent.click(box("Dismiss bank texts"));
    fireEvent.click(box("Change money"));
    fireEvent.click(screen.getByRole("button", { name: "Make a token" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ name: "Inbox", scopes: ["money:read", "money:write", "inbox:write"] });
  });

  test("Make a token waits for a name and a scope", async () => {
    serve();
    renderPage(<Connector />);
    const make = (await screen.findByRole("button", { name: "Make a token" })) as HTMLButtonElement;
    expect(make.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Laptop" } });
    expect(make.disabled).toBe(false);
    for (const name of ["Read money", "Read Dates", "Change Dates"]) fireEvent.click(box(name));
    expect(make.disabled).toBe(true);
  });

  test("a refusal shows the server's words and no token", async () => {
    serve({ status: 400, body: { error: "Name must be 1 to 80 characters." } });
    renderPage(<Connector />);
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Laptop" } });
    fireEvent.click(screen.getByRole("button", { name: "Make a token" }));
    expect(await screen.findByText("Name must be 1 to 80 characters.")).toBeTruthy();
    expect(screen.queryByText(/shown only once/)).toBeNull();
  });

  // A lost answer is not sent again: the retry would only meet the first one's 409 (the key is
  // never replayed), and a token nobody saw may now exist.
  test("a lost answer is not retried and says to check the list", async () => {
    serve("lost");
    renderPage(<Connector />);
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Laptop" } });
    fireEvent.click(screen.getByRole("button", { name: "Make a token" }));
    expect(await screen.findByText("It may have worked. If you didn't see a token, check the list and revoke any you don't recognise.")).toBeTruthy();
    expect(posts.length).toBe(1);
  });

  test("Revoke asks once more, then posts to the token's revoke with a key", async () => {
    serve();
    renderPage(<Connector />);
    fireEvent.click(await screen.findByRole("button", { name: "Revoke Phone" }));
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Tap again to revoke Phone" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/tokens/tok1/revoke");
    expect(posts[0]!.key).toBeTruthy();
    await waitFor(() => expect(screen.queryByText(/^Phone ·/)).toBeNull());
  });

  test("Recent changes by tokens: the newest 10, with method, route, status and when", async () => {
    serve();
    renderPage(<Connector />);
    // The raw log waits behind a button.
    fireEvent.click(await screen.findByRole("button", { name: "What tokens changed" }));
    expect(await screen.findByRole("heading", { name: "Recent changes by tokens" })).toBeTruthy();
    const rows = await screen.findAllByRole("listitem", { name: /^(POST)/ });
    expect(rows.length).toBe(10);
    expect(rows[0]!.textContent).toBe("POST /api/dates/groups/confirm · 201 · 1 h ago");
  });
});

describe("ago", () => {
  const now = Date.parse("2026-12-14T12:00:00Z");
  test("words a time as how long ago", () => {
    expect(ago("2026-12-14T11:59:40Z", now)).toBe("just now");
    expect(ago("2026-12-14T11:55:00Z", now)).toBe("5 min ago");
    expect(ago("2026-12-14T09:00:00Z", now)).toBe("3 h ago");
    expect(ago("2026-12-13T09:00:00Z", now)).toBe("yesterday");
    expect(ago("2026-12-10T12:00:00Z", now)).toBe("4 days ago");
    expect(ago("2026-11-01T12:00:00Z", now)).toBe("1 Nov");
    expect(ago("2025-11-01T12:00:00Z", now)).toBe("1 Nov 2025");
    // A clock a little ahead of the server's is not "in the future".
    expect(ago("2026-12-14T12:00:30Z", now)).toBe("just now");
  });
});
