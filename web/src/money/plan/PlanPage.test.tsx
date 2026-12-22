import { afterEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { IncomeOut, PlanSettings } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeFetch } from "@/money/wants/testData";
import PlanPage from "./PlanPage";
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

describe("PlanPage", () => {
  test("accounts are not edited here: a link sends you to Money › Accounts", async () => {
    serve();
    renderPage(<PlanPage />);
    const link = await screen.findByRole("link", { name: "Money › Accounts" });
    expect(link.getAttribute("href")).toBe("/money/accounts#new-account");
    expect(screen.queryByRole("form", { name: "Add account" })).toBeNull();
  });

  test("editing the salary posts its amount in paise and its day", async () => {
    const posts = serve();
    renderPage(<PlanPage />);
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
    renderPage(<PlanPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add income" }));
    const form = await screen.findByRole("form", { name: "Add income" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Rent in" } });
    fireEvent.change(within(form).getByLabelText("Amount"), { target: { value: "12000" } });
    fireEvent.change(within(form).getByLabelText("Day of month"), { target: { value: "5" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add income" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/plan/income/create", body: { label: "Rent in", amount: "12000", day_of_month: 5, account_id: null } });
  });

  test("every field from settings/get renders with its label", async () => {
    serve();
    renderPage(<PlanPage />);
    await screen.findByDisplayValue("25%");
    for (const field of Object.keys(settings) as (keyof PlanSettings)[]) {
      // spending_paise and spending_bps share one box: an amount or a percentage.
      const label = SETTING_LABELS[field];
      expect(label).toBeTruthy();
      expect(screen.getByLabelText(label)).toBeTruthy();
    }
  });

  test("saving the settings sends the spending and the floor as typed (the server reads them)", async () => {
    const posts = serve();
    renderPage(<PlanPage />);
    await screen.findByDisplayValue("25%");
    fireEvent.change(screen.getByLabelText(SETTING_LABELS.spending_paise), { target: { value: "20000" } });
    fireEvent.change(screen.getByLabelText(SETTING_LABELS.savings_floor_paise), { target: { value: "60,000" } });
    fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/plan/settings/update");
    expect(posts[0]!.body).toMatchObject({ spending: "20000", spending_paise: null, spending_bps: null, savings_floor: "60,000", savings_floor_paise: null, allocation_day: 10 });
  });

  test("a background refetch does not overwrite an open settings edit", async () => {
    const gets: Record<string, unknown> = {
      "/api/plan/income/list": [salary],
      "/api/plan/settings/get": settings,
      "/api/accounts": [{ account_id: "hdfc", name: "HDFC", role: "spending" }],
    };
    globalThis.fetch = fakeFetch(gets, () => ({ status: true })).fetch;
    renderPage(<PlanPage />);
    await screen.findByDisplayValue("25%");
    const floor = screen.getByLabelText(SETTING_LABELS.savings_floor_paise) as HTMLInputElement;
    fireEvent.change(floor, { target: { value: "60,000" } });
    // The server's settings change (say, from the other phone) and the page refetches.
    gets["/api/plan/settings/get"] = { ...settings, recovery_months: 5 };
    window.dispatchEvent(new Event("visibilitychange"));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect((screen.getByLabelText(SETTING_LABELS.savings_floor_paise) as HTMLInputElement).value).toBe("60,000");
  });

  test("a form nobody has touched follows the server's settings", async () => {
    const gets: Record<string, unknown> = {
      "/api/plan/income/list": [salary],
      "/api/plan/settings/get": settings,
      "/api/accounts": [{ account_id: "hdfc", name: "HDFC", role: "spending" }],
    };
    globalThis.fetch = fakeFetch(gets, () => ({ status: true })).fetch;
    renderPage(<PlanPage />);
    await screen.findByDisplayValue("25%");
    gets["/api/plan/settings/get"] = { ...settings, spending_bps: 3000 };
    window.dispatchEvent(new Event("visibilitychange"));
    await screen.findByDisplayValue("30%");
  });

  test("Reset keeps a confirmation", async () => {
    const posts = serve();
    renderPage(<PlanPage />);
    await screen.findByDisplayValue("25%");
    fireEvent.click(screen.getByRole("button", { name: "Reset to defaults" }));
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: /Tap again to reset/ }));
    await waitFor(() => expect(posts.map((p) => p.url)).toEqual(["/api/plan/settings/reset"]));
  });

  test("an income delete keeps a confirmation", async () => {
    const posts = serve();
    renderPage(<PlanPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Remove Salary" }));
    expect(posts.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: /Tap again to remove Salary/ }));
    await waitFor(() => expect(posts[0]).toMatchObject({ url: "/api/plan/income/delete", body: { id: "i1" } }));
  });
});
