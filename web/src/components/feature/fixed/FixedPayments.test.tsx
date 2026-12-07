import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";

import { renderPage } from "@/test/page";
import type { Account, Commitment } from "@/services/types";
import { FixedPayments } from "./FixedPayments";

// Synthetic data only.
const commitment = (over: Partial<Commitment>): Commitment => ({
  commitment_id: "c1",
  label: "Phone bill",
  amount_paise: 59_900,
  day_of_month: 5,
  account_id: "a1",
  category: "phone",
  bucket: "needs",
  frequency: "monthly",
  due_month: null,
  every_months: 1,
  first_month: null,
  to_account_id: null,
  active: true,
  start_month: null,
  end_month: null,
  spread: false,
  ...over,
});

const accounts = [
  { account_id: "a1", name: "Everyday account" },
] as unknown as Account[];

let list: Commitment[];
let calls: { method: string; url: string; body?: unknown }[];
const realFetch = globalThis.fetch;

beforeEach(() => {
  calls = [];
  list = [
    commitment({}),
    commitment({
      commitment_id: "c2",
      label: "Index fund SIP",
      amount_paise: 1_000_000,
      day_of_month: 10,
      category: "sip",
      bucket: "savings",
    }),
    commitment({
      commitment_id: "c3",
      label: "Car insurance",
      amount_paise: 2_400_000,
      day_of_month: 15,
      category: "insurance",
      frequency: "yearly",
      due_month: 3,
    }),
  ];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    calls.push({
      method,
      url,
      body: init?.body ? JSON.parse(String(init.body)) : undefined,
    });
    if (url === "/api/plan/commitment/list")
      return new Response(JSON.stringify(list), { status: 200 });
    if (url === "/api/plan/commitment/create")
      return new Response(JSON.stringify({ id: "new", status: true }), {
        status: 200,
      });
    return new Response(JSON.stringify([]), { status: 200 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = realFetch;
});

const creates = () =>
  calls.filter((c) => c.url === "/api/plan/commitment/create");

describe("FixedPayments", () => {
  test("lists what the server returned, grouped into monthly debits and set-asides", async () => {
    renderPage(<FixedPayments accounts={accounts} />);
    expect(await screen.findByText("Phone bill")).toBeTruthy();
    expect(screen.getByText("Index fund SIP")).toBeTruthy();
    expect(screen.getByText("Car insurance")).toBeTruthy();
    expect(screen.getByText("Monthly debits")).toBeTruthy();
    expect(screen.getByText("Yearly and every few months")).toBeTruthy();
    expect(screen.getByText(/across 3 active payments/)).toBeTruthy();
    // The filters count what they would show.
    const filters = screen.getByRole("group", { name: "Show fixed payments" });
    expect(
      within(filters).getByRole("button", { name: /^All\s*3$/ }),
    ).toBeTruthy();
    expect(
      within(filters).getByRole("button", { name: /^Set-asides\s*1$/ }),
    ).toBeTruthy();
  });

  test("a filter narrows the list to what matches it", async () => {
    renderPage(<FixedPayments accounts={accounts} />);
    await screen.findByText("Phone bill");
    const filters = screen.getByRole("group", { name: "Show fixed payments" });
    fireEvent.click(within(filters).getByRole("button", { name: /^Set-asides/ }));
    expect(
      within(filters).getByRole("button", { name: /^Set-asides/ }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Car insurance")).toBeTruthy();
    expect(screen.queryByText("Phone bill")).toBeNull();
    expect(screen.queryByText("Index fund SIP")).toBeNull();
  });

  test("says what to add when there is nothing yet", async () => {
    list = [];
    renderPage(<FixedPayments accounts={accounts} />);
    expect(await screen.findByText(/Nothing yet\. Add a SIP/)).toBeTruthy();
  });

  test("adding a payment checks the name, amount and day, then sends it in paise", async () => {
    renderPage(<FixedPayments accounts={accounts} />);
    await screen.findByText("Phone bill");
    fireEvent.click(screen.getByRole("button", { name: /add fixed payment/i }));
    const dialog = await screen.findByRole("dialog");

    // Nothing typed: refused with one message, nothing sent.
    fireEvent.submit(within(dialog).getByLabelText("Name").closest("form")!);
    expect(
      await within(dialog).findByText(
        "Add a name, a positive amount and the day of the month (1-31).",
      ),
    ).toBeTruthy();
    expect(creates()).toHaveLength(0);

    fireEvent.change(within(dialog).getByLabelText("Name"), {
      target: { value: "  Internet " },
    });
    fireEvent.change(within(dialog).getByLabelText("Amount"), {
      target: { value: "1,199.50" },
    });
    fireEvent.change(within(dialog).getByLabelText("Day of month"), {
      target: { value: "32" },
    });
    fireEvent.submit(within(dialog).getByLabelText("Name").closest("form")!);
    expect(creates()).toHaveLength(0);

    fireEvent.change(within(dialog).getByLabelText("Day of month"), {
      target: { value: "7" },
    });
    fireEvent.submit(within(dialog).getByLabelText("Name").closest("form")!);
    await waitFor(() => expect(creates()).toHaveLength(1));
    expect(creates()[0]!.body).toMatchObject({
      label: "Internet",
      amount_paise: 119_950,
      day_of_month: 7,
      account_id: null,
      frequency: "monthly",
      every_months: 1,
      first_month: null,
      active: true,
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});
