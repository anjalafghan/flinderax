import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import { current, dismiss } from "@/components/ui/toast";
import type { CommitmentOut } from "@/services/generated";
import { FixedPayments } from "./FixedPayments";

const realFetch = globalThis.fetch;

type Post = { url: string; body: Record<string, unknown>; key: string | null };
let posts: Post[];
/** What a POST answers, by path; anything else answers `{status: true}`. */
let replies: Record<string, { status: number; body: unknown }>;
/** A POST that never answers while set, to hold a write pending. */
let hold: string | null;

const row = (over: Partial<CommitmentOut>): CommitmentOut => ({
  commitment_id: "c1",
  label: "Office travel",
  amount_paise: 200000,
  day_of_month: 5,
  account_id: "hdfc",
  category: "travel",
  bucket: "needs",
  frequency: "monthly",
  due_month: null,
  every_months: 1,
  first_month: null,
  waiting_from: null,
  to_account_id: null,
  active: true,
  start_month: null,
  end_month: null,
  spread: false,
  card_id: null,
  paused_until: null,
  emi: false,
  ...over,
});

const LIST: CommitmentOut[] = [
  row({}),
  row({ commitment_id: "c2", label: "Ketto", amount_paise: 300000, day_of_month: 1, category: "donation", spread: true }),
  row({ commitment_id: "c3", label: "Perfume", amount_paise: 600000, day_of_month: 10, category: "shopping", every_months: 4, first_month: "2027-01" }),
  row({ commitment_id: "c4", label: "Gym", amount_paise: 150000, day_of_month: 20, category: "health", active: false }),
];

function serve(list: CommitmentOut[] = LIST) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      if (hold === url) return new Promise<Response>(() => {});
      const r = replies[url] ?? { status: 200, body: { status: true } };
      return new Response(JSON.stringify(r.body), { status: r.status });
    }
    if (url.startsWith("/api/plan/commitment/list")) return new Response(JSON.stringify(list), { status: 200 });
    if (url.startsWith("/api/card/get_all_cards"))
      return new Response(
        JSON.stringify({ cards: [{ card_id: "main", card_name: "Main Card", card_bank: "HDFC", card_primary_color: 0, card_secondary_color: 0, last_total_due_paise: 0, last_delta_paise: 0, last_4_digits: "7420" }] }),
        { status: 200 },
      );
    if (url.startsWith("/api/accounts"))
      return new Response(
        JSON.stringify([
          { account_id: "hdfc", name: "HDFC", kind: "bank" },
          { account_id: "kotak", name: "Kotak", kind: "bank" },
        ]),
        { status: 200 },
      );
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
}

let refreshed: string[];

function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } });
  const real = client.invalidateQueries.bind(client);
  client.invalidateQueries = ((f?: { queryKey?: readonly unknown[] }) => {
    refreshed.push(JSON.stringify(f?.queryKey));
    return real(f);
  }) as typeof client.invalidateQueries;
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <FixedPayments />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const item = (label: string) => screen.getByText(label).closest("li") as HTMLElement;

beforeEach(() => {
  posts = [];
  replies = {};
  hold = null;
  refreshed = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
  for (const t of current()) dismiss(t.id);
});

/** A payment opens its form and actions in one tap. */
const openActions = (li: HTMLElement) => fireEvent.click(within(li).getByRole("button", { name: /^Change / }));

describe("Fixed payments", () => {
  test("the list shows each payment by day, with how often and its state", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    const labels = screen.getAllByRole("listitem").map((li) => li.querySelector("h4")?.textContent);
    expect(labels).toEqual(["Ketto", "Office travel", "Perfume", "Gym"]);
    expect(within(item("Office travel")).getByText("₹2,000 a month · 5th")).toBeTruthy();
    expect(within(item("Ketto")).getByText("Paid in bits")).toBeTruthy();
    expect(within(item("Perfume")).getByText("Every 4 months")).toBeTruthy();
    expect(within(item("Gym")).getByText("Paused")).toBeTruthy();
    // The word on the page is "fixed payment", never the server's "commitment".
    expect(document.body.textContent).not.toMatch(/commitment/i);
  });

  test("editing amount and category refreshes the plan", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    openActions(item("Office travel"));
    const form = await screen.findByRole("form", { name: "Edit Office travel" });
    const amount = within(form).getByLabelText("Amount (₹)") as HTMLInputElement;
    expect(amount.value).toBe("2000");
    fireEvent.change(amount, { target: { value: "1,000" } });
    fireEvent.change(within(form).getByLabelText("Category"), { target: { value: "office_travel" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/plan/commitment/update");
    expect(posts[0]!.key).toBeTruthy();
    expect(posts[0]!.body).toMatchObject({
      commitment_id: "c1",
      label: "Office travel",
      amount: "1,000",
      day_of_month: 5,
      account_id: "hdfc",
      category: "office_travel",
      frequency: "monthly",
      every_months: 1,
      first_month: null,
      active: true,
      spread: false,
    });
    // A new category takes its own bucket on the server, so the old one isn't sent.
    expect(posts[0]!.body.bucket).toBeUndefined();
    await waitFor(() => {
      expect(refreshed).toContain(JSON.stringify(["plan"]));
      expect(refreshed).toContain(JSON.stringify(["commitments"]));
    });
    await waitFor(() => expect(screen.queryByRole("form", { name: "Edit Office travel" })).toBeNull());
  });

  test("an edit keeps what the form doesn't show (start, end, destination, bucket)", async () => {
    serve([row({ start_month: "2026-01", end_month: "2027-06", to_account_id: "kotak", bucket: "savings" })]);
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: /^Change / }));
    fireEvent.click(await screen.findByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ start_month: "2026-01", end_month: "2027-06", to_account_id: "kotak", bucket: "savings" });
  });

  test("the form sets where the money goes and when it starts", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    await waitFor(() => expect(within(form).getAllByRole("option", { name: "Kotak" }).length).toBe(2));
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "RD" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "5000" } });
    fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: "2" } });
    fireEvent.change(within(form).getByLabelText("Goes to account"), { target: { value: "kotak" } });
    fireEvent.change(within(form).getByLabelText("Starts"), { target: { value: "2027-02" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ to_account_id: "kotak", start_month: "2027-02" });
  });

  test("an edit can clear where it goes and when it starts", async () => {
    serve([row({ start_month: "2026-01", to_account_id: "kotak" })]);
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: /^Change / }));
    const form = await screen.findByRole("form", { name: "Edit Office travel" });
    fireEvent.change(within(form).getByLabelText("Goes to account"), { target: { value: "" } });
    fireEvent.change(within(form).getByLabelText("Starts"), { target: { value: "" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ to_account_id: null, start_month: null });
  });

  test("Add creates one, and offers 'paid in bits' only for a monthly one", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    expect(within(form).getByLabelText("Paid in bits through the month")).toBeTruthy();
    fireEvent.click(within(form).getByRole("button", { name: "Once a year" }));
    expect(within(form).queryByLabelText("Paid in bits through the month")).toBeNull();
    fireEvent.click(within(form).getByRole("button", { name: "Every few months" }));
    expect(within(form).queryByLabelText("Paid in bits through the month")).toBeNull();
    fireEvent.click(within(form).getByRole("button", { name: "Every month" }));

    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Ketto" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "3000" } });
    fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: "1" } });
    fireEvent.change(within(form).getByLabelText("Category"), { target: { value: "donation" } });
    fireEvent.change(within(form).getByLabelText("Paid by"), { target: { value: "hdfc" } });
    fireEvent.click(within(form).getByLabelText("Paid in bits through the month"));
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/plan/commitment/create");
    expect(posts[0]!.body).toEqual({
      label: "Ketto",
      amount: "3000",
      day_of_month: 1,
      account_id: "hdfc",
      to_account_id: null,
      category: "donation",
      frequency: "monthly",
      due_month: null,
      every_months: 1,
      first_month: null,
      active: true,
      spread: true,
      start_month: null,
      end_month: null,
      card_id: "",
      paused_until: "",
    });
  });

  test("every few months sends how often and the first month; yearly sends its month", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Perfume" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "6000" } });
    fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: "10" } });
    fireEvent.click(within(form).getByRole("button", { name: "Every few months" }));
    fireEvent.change(within(form).getByLabelText("Every how many months"), { target: { value: "4" } });
    fireEvent.change(within(form).getByLabelText("First due"), { target: { value: "2027-01" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ frequency: "monthly", every_months: 4, first_month: "2027-01", spread: false, due_month: null });

    fireEvent.click(await screen.findByRole("button", { name: "Add a fixed payment" }));
    const again = await screen.findByRole("form", { name: "Add a fixed payment" });
    fireEvent.change(within(again).getByLabelText("Name"), { target: { value: "Insurance" } });
    fireEvent.change(within(again).getByLabelText("Amount (₹)"), { target: { value: "24000" } });
    fireEvent.change(within(again).getByLabelText("Day of the month"), { target: { value: "15" } });
    fireEvent.click(within(again).getByRole("button", { name: "Once a year" }));
    fireEvent.change(within(again).getByLabelText("Month it's due"), { target: { value: "3" } });
    fireEvent.click(within(again).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]!.body).toMatchObject({ frequency: "yearly", due_month: 3, every_months: 1, first_month: null, spread: false });
  });

  test("amounts are typed in rupees: one that isn't an amount is refused before sending", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Phone" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: " " } });
    fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: "3" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    expect(await within(form).findByText("Type the amount in rupees, like 1,499 or 1,499.50")).toBeTruthy();
    expect(posts.length).toBe(0);
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "₹1,499.50" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    // As typed: the server reads the rupees.
    expect(posts[0]!.body.amount).toBe("₹1,499.50");
    expect(posts[0]!.body).not.toHaveProperty("amount_paise");
  });

  test("a server 422 message is shown next to the field it names", async () => {
    serve();
    replies["/api/plan/commitment/create"] = { status: 422, body: { code: "invalid", message: "label is too long", field: "label" } };
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Phone" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "499" } });
    fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: "4" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    const msg = await within(form).findByText("That name is too long");
    const name = within(form).getByLabelText("Name");
    expect(name.getAttribute("aria-invalid")).toBe("true");
    expect(name.getAttribute("aria-describedby")).toBe(msg.id);
    // Typing again clears it: it was about what was typed before.
    fireEvent.change(name, { target: { value: "Phone bill" } });
    await waitFor(() => expect(within(form).queryByText("That name is too long")).toBeNull());
  });

  test("a day that is not 1 to 31 is refused before anything is sent", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Phone" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "499" } });
    for (const bad of ["abc", "40", "0", ""]) {
      fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: bad } });
      fireEvent.click(within(form).getByRole("button", { name: "Add" }));
      expect(await within(form).findByText("The day must be between 1 and 31")).toBeTruthy();
    }
    expect(posts.length).toBe(0);
  });

  test("a second tap on Save while it is pending sends nothing", async () => {
    serve();
    hold = "/api/plan/commitment/update";
    show();
    await screen.findByText("Office travel");
    openActions(item("Office travel"));
    const save = await screen.findByRole("button", { name: "Save" });
    fireEvent.click(save);
    await waitFor(() => expect((screen.getByRole("button", { name: "Saving…" }) as HTMLButtonElement).disabled).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Saving…" }));
    await act(() => new Promise((r) => setTimeout(r, 20)));
    expect(posts.length).toBe(1);
  });

  test("Put off shows a toast with Undo calling put-off/undo", async () => {
    serve();
    replies["/api/plan/commitment/put-off"] = { status: 200, body: { first_month: "2027-02", waiting_from: "2027-01" } };
    show();
    await screen.findByText("Perfume");
    // Only a payment every few months can be put off.
    expect(within(item("Office travel")).queryByRole("button", { name: "Put off a month" })).toBeNull();
    openActions(item("Perfume"));
    fireEvent.click(screen.getByRole("button", { name: "Put off a month" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/plan/commitment/put-off", body: { id: "c3" } });
    await waitFor(() => expect(current().some((t) => t.action?.label === "Undo")).toBe(true));
    const t = current().find((x) => x.action?.label === "Undo")!;
    expect(t.title).toBe("Perfume put off to February 2027");
    act(() => t.action!.onClick());
    await waitFor(() => expect(posts.length).toBe(2));
    expect(posts[1]).toMatchObject({ url: "/api/plan/commitment/put-off/undo", body: { id: "c3" } });
    expect(posts[1]!.key).toBeTruthy();
    expect(posts[1]!.key).not.toBe(posts[0]!.key);
  });

  test("Delete keeps a confirmation", async () => {
    serve();
    show();
    await screen.findByText("Gym");
    openActions(item("Gym"));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Tap again to delete" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/plan/commitment/delete", body: { id: "c4" } });
  });

  test("the form asks want or need, who pays it, when it ends and a pause", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    for (const label of ["Want or need", "Paid by", "Ends after", "Pause until"]) expect(within(form).getByLabelText(label)).toBeTruthy();
    // "Paid by" offers the accounts and the cards.
    await waitFor(() => expect(within(form).getByRole("option", { name: "Main Card" })).toBeTruthy());
    expect(within(form).getAllByRole("option", { name: "HDFC" }).length).toBe(2);

    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "AC EMI" } });
    fireEvent.change(within(form).getByLabelText("Amount (₹)"), { target: { value: "3815" } });
    fireEvent.change(within(form).getByLabelText("Day of the month"), { target: { value: "13" } });
    fireEvent.change(within(form).getByLabelText("Want or need"), { target: { value: "savings" } });
    fireEvent.change(within(form).getByLabelText("Paid by"), { target: { value: "card:main" } });
    fireEvent.change(within(form).getByLabelText("Ends after"), { target: { value: "2027-01" } });
    fireEvent.change(within(form).getByLabelText("Pause until"), { target: { value: "2026-12" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ label: "AC EMI", amount: "3815", bucket: "savings", card_id: "main", account_id: null, end_month: "2027-01", paused_until: "2026-12" });
  });

  test("only a monthly payment can be paid by a card (S6-T11)", async () => {
    serve();
    show();
    await screen.findByText("Office travel");
    fireEvent.click(screen.getByRole("button", { name: "Add a fixed payment" }));
    const form = await screen.findByRole("form", { name: "Add a fixed payment" });
    await waitFor(() => expect(within(form).getByRole("option", { name: "Main Card" })).toBeTruthy());
    fireEvent.change(within(form).getByLabelText("Paid by"), { target: { value: "card:main" } });
    const often = within(form).getByRole("group", { name: "How often" });
    for (const cadence of ["Once a year", "Every few months"]) {
      fireEvent.click(within(often).getByRole("button", { name: cadence }));
      expect(within(form).queryByRole("option", { name: "Main Card" })).toBeNull();
      expect((within(form).getByLabelText("Paid by") as HTMLSelectElement).value).toBe("");
      expect(within(form).getByText("Only monthly payments can be paid by a card for now.")).toBeTruthy();
    }
    fireEvent.click(within(often).getByRole("button", { name: "Every month" }));
    expect(within(form).getByRole("option", { name: "Main Card" })).toBeTruthy();
  });

  test("the list shows who pays it and how many are left", async () => {
    const thisMonth = new Date(Date.now() + 330 * 60_000).toISOString().slice(0, 7);
    serve([row({ commitment_id: "emi", label: "AC EMI", amount_paise: 381500, day_of_month: 13, category: "emi", bucket: "savings", card_id: "main", account_id: "kotak", end_month: thisMonth })]);
    show();
    await screen.findByText("AC EMI");
    const li = item("AC EMI");
    expect(within(li).getByText("₹3,815 a month · 13th")).toBeTruthy();
    expect(await within(li).findByText("Paid by Main Card · 1 left")).toBeTruthy();
    // Editing it keeps the card.
    openActions(li);
    const form = await screen.findByRole("form", { name: "Edit AC EMI" });
    await waitFor(() => expect((within(form).getByLabelText("Paid by") as HTMLSelectElement).value).toBe("card:main"));
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ commitment_id: "emi", card_id: "main", bucket: "savings", end_month: thisMonth, paused_until: "" });
  });

  test("a refetch removing the payment keeps the open edit and its original id", async () => {
    const list = [row({})];
    serve(list);
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Change Office travel" }));
    const amount = screen.getByLabelText("Amount (₹)") as HTMLInputElement;
    fireEvent.change(amount, { target: { value: "500" } });
    list.length = 0;
    window.dispatchEvent(new Event("visibilitychange"));
    await screen.findByText(/No fixed payments yet/);
    expect(amount.isConnected).toBe(true);
    expect(amount.value).toBe("500");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts[0]?.body).toMatchObject({ commitment_id: "c1", amount: "500" }));
  });

  test("no fixed payments yet", async () => {
    serve([]);
    show();
    expect(await screen.findByText("No fixed payments yet. Add rent, bills and anything else paid every month.")).toBeTruthy();
  });
});
