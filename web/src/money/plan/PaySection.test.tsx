import { afterEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { IncomeOut, PlanSettings } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeFetch } from "@/money/wants/testData";
import { PaySection } from "./PaySection";
import { SETTING_LABELS } from "./api";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const salary: IncomeOut = { income_id: "i1", label: "Salary", amount_paise: 15_000_000, day_of_month: 30, account_id: "hdfc" };

const settings: PlanSettings = {
  spending_paise: null,
  spending_bps: 2500,
  allocation_day: 10,
  savings_floor_paise: 5_000_000,
  recovery_months: 3,
  week_start: 1,
  auto_post: true,
  green_per_week_paise: 300_000,
  pays_next_month_from_day: 25,
  holder_names: "A Person",
};

function serve(incomes: IncomeOut[] = [salary]) {
  const f = fakeFetch(
    {
      "/api/plan/income/list": incomes,
      "/api/plan/settings/get": settings,
      "/api/accounts": [{ account_id: "hdfc", name: "HDFC", role: "spending" }],
    },
    () => ({ status: true, id: "new" }),
  );
  globalThis.fetch = f.fetch;
  return f.posts;
}

/** Opens a setting's row and returns its control. */
const openSetting = (label: string) => {
  fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${label.replace(/[()]/g, "\\$&")}`) }));
  return screen.getByLabelText(label, { selector: "input, select, textarea" });
};

describe("PaySection", () => {
  test("accounts are not edited here: a link sends you to Money › Accounts", async () => {
    serve();
    renderPage(<PaySection />);
    const link = await screen.findByRole("link", { name: "Money › Accounts" });
    expect(link.getAttribute("href")).toBe("/money/accounts#new-account");
    expect(screen.queryByRole("form", { name: "Add account" })).toBeNull();
  });

  test("editing the salary posts its amount in paise and its day", async () => {
    const posts = serve();
    renderPage(<PaySection />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit Salary" }));
    const form = screen.getByRole("form", { name: "Edit Salary" });
    fireEvent.change(within(form).getByLabelText("Amount"), { target: { value: "1,60,000" } });
    fireEvent.change(within(form).getByLabelText("Day of month"), { target: { value: "28" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/plan/income/update");
    expect(posts[0]!.key).toBeTruthy();
    expect(posts[0]!.body).toMatchObject({ income_id: "i1", label: "Salary", amount: "1,60,000", day_of_month: 28, account_id: "hdfc" });
  });

  test("a new income is added with the rupees as typed and a day", async () => {
    const posts = serve([]);
    renderPage(<PaySection />);
    fireEvent.click(await screen.findByRole("button", { name: "Add income" }));
    const form = await screen.findByRole("form", { name: "Add income" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Rent in" } });
    fireEvent.change(within(form).getByLabelText("Amount"), { target: { value: "12000" } });
    fireEvent.change(within(form).getByLabelText("Day of month"), { target: { value: "5" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add income" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/plan/income/create", body: { label: "Rent in", amount: "12000", day_of_month: 5, account_id: null } });
  });

  test("every setting is a row with what it is now, and opens its control, one at a time", async () => {
    serve();
    renderPage(<PaySection />);
    expect(await screen.findByText("25% of your income")).toBeTruthy();
    expect(screen.getByText("₹50,000".replace(",", ""))).toBeTruthy();
    for (const field of Object.keys(settings) as (keyof PlanSettings)[]) {
      // spending_paise and spending_bps share one box: an amount or a percentage.
      const label = SETTING_LABELS[field];
      expect(label).toBeTruthy();
      const control = openSetting(label);
      expect(control).toBeTruthy();
      expect(screen.getAllByRole("form").length).toBe(1);
      fireEvent.click(screen.getByRole("button", { name: "Close" }));
    }
  });

  test("a save sends the figure as typed with the rest as they were; what was typed in another row is dropped", async () => {
    const posts = serve();
    renderPage(<PaySection />);
    await screen.findByText("25% of your income");
    fireEvent.change(openSetting(SETTING_LABELS.spending_paise), { target: { value: "20000" } });
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    fireEvent.click(screen.getByRole("button", { name: "Leave" }));
    fireEvent.change(openSetting(SETTING_LABELS.savings_floor_paise), { target: { value: "60,000" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/plan/settings/update");
    expect(posts[0]!.body).toMatchObject({ spending: "25%", spending_paise: null, spending_bps: null, savings_floor: "60,000", savings_floor_paise: null, allocation_day: 10 });
  });

  test("a background refetch does not overwrite an open settings edit", async () => {
    const gets: Record<string, unknown> = {
      "/api/plan/income/list": [salary],
      "/api/plan/settings/get": settings,
      "/api/accounts": [{ account_id: "hdfc", name: "HDFC", role: "spending" }],
    };
    globalThis.fetch = fakeFetch(gets, () => ({ status: true })).fetch;
    renderPage(<PaySection />);
    await screen.findByText("25% of your income");
    const floor = openSetting(SETTING_LABELS.savings_floor_paise) as HTMLInputElement;
    fireEvent.change(floor, { target: { value: "60,000" } });
    // The server's settings change (say, from the other phone) and the page refetches.
    gets["/api/plan/settings/get"] = { ...settings, recovery_months: 5 };
    window.dispatchEvent(new Event("visibilitychange"));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect((screen.getByLabelText(SETTING_LABELS.savings_floor_paise, { selector: "input" }) as HTMLInputElement).value).toBe("60,000");
  });

  test("a form nobody has touched follows the server's settings", async () => {
    const gets: Record<string, unknown> = {
      "/api/plan/income/list": [salary],
      "/api/plan/settings/get": settings,
      "/api/accounts": [{ account_id: "hdfc", name: "HDFC", role: "spending" }],
    };
    globalThis.fetch = fakeFetch(gets, () => ({ status: true })).fetch;
    renderPage(<PaySection />);
    await screen.findByText("25% of your income");
    gets["/api/plan/settings/get"] = { ...settings, spending_bps: 3000 };
    window.dispatchEvent(new Event("visibilitychange"));
    await screen.findByText("30% of your income");
  });

  test("Reset keeps a confirmation", async () => {
    const posts = serve();
    renderPage(<PaySection />);
    await screen.findByText("25% of your income");
    fireEvent.click(screen.getByRole("button", { name: "Reset to defaults" }));
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: /Tap again to reset/ }));
    await waitFor(() => expect(posts.map((p) => p.url)).toEqual(["/api/plan/settings/reset"]));
  });

  test("an income delete keeps a confirmation", async () => {
    const posts = serve();
    renderPage(<PaySection />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit Salary" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove Salary" }));
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: /Tap again to remove Salary/ }));
    await waitFor(() => expect(posts[0]).toMatchObject({ url: "/api/plan/income/delete", body: { id: "i1" } }));
  });
});
