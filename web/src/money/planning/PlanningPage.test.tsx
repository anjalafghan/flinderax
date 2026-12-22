import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderPage } from "@/test/page";
import { fakeFetch } from "../wants/testData";
import PlanningPage from "./PlanningPage";

afterEach(cleanup);

test("edit a household review, keep rupees as text and save once with the opening revision", async () => {
  const money = {
    tax_estimate: "0",
    tds: "0",
    advance: "0",
    essentials: "10000",
    retirement_spend: "0",
    retirement_assets: "0",
    extra_income: "0",
    purchase: "0",
    revolving: "0",
    support: "0",
    future_needs: "0",
    available_for_family: "0",
    health_target: "0",
    parents_target: "0",
    disability_target: "0",
    equity_exposure: "0",
    other_debt: "0",
    other_investments: "0",
    equity: "0",
    other_assets: "0",
    investing: "0",
    pension: "0",
  };
  const profile = {
    ...money,
    policies: [],
    liquid_deposits: ["closed"],
    tax_due: "",
    tax_year: "",
    target_months: 6,
    age: 0,
    retire: 60,
    through: 90,
    inflation_bps: 600,
    return_bps: 900,
    pension_bps: 700,
    step_bps: 0,
  };
  const review = {
    runway: {
      months: 30,
      lifestyle_months: 10,
      essential_paise: 1_000_000,
      lifestyle_paise: 3_000_000,
      emergency_paise: 3_000_000,
      target_paise: 6_000_000,
      gap_paise: 3_000_000,
      status: "Building security",
    },
    actions: [{ text: "Check your estimate", to: "#tax" }, { text: "Resolve it", to: "/money" }],
    wealth: {
      month: "2026-12",
      assets_paise: 0,
      debt_paise: 0,
      net_paise: 0,
      liquid_net_paise: 0,
      cards_paise: 0,
      invested_paise: 0,
      retirement_paise: 0,
    },
    tax_paise: 0,
    policies: [],
    scenarios: [],
    retirement: null,
  };
  const path = "/api/money/planning";
  const f = fakeFetch(
    { [path]: { profile, review, history: [], revision: 3, deposits: [["fd", "FD"]] }, "/api/dashboard/summary": {} },
    () => 4
  );
  globalThis.fetch = f.fetch;
  renderPage(<PlanningPage />);
  expect(await screen.findByText("3.0 months")).toBeTruthy();
  // Advice goes where it is put right: a page, or its part of the assumptions. Empty parts are one line.
  expect(screen.getByRole("link", { name: /Resolve it/ }).getAttribute("href")).toBe("/money");
  expect(screen.getByRole("button", { name: "Add your cover" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /Check your estimate/ }));
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  fireEvent.click(screen.getByRole("button", { name: "Edit assumptions" }));
  fireEvent.change(screen.getByLabelText(/Annual tax estimate/), { target: { value: "5000.05" } });
  fireEvent.click(screen.getByLabelText(/access FD/));
  fireEvent.click(screen.getByRole("button", { name: "Add policy" }));
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Health" } });
  fireEvent.click(screen.getByLabelText(/Include actual payments/));
  fireEvent.change(screen.getByLabelText(/Interest paid/), { target: { value: "0.50" } });
  const form = screen.getByRole("form") as HTMLFormElement;
  expect(form.checkValidity()).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Save financial review" }));
  await waitFor(() => expect(screen.getByText("Saved this month’s review.")).toBeTruthy());
  expect(f.posts).toHaveLength(1);
  expect(f.posts[0]?.key).toBeTruthy();
  expect(f.posts[0]?.body).toMatchObject({
    revision: 3,
    month: "2026-12",
    profile: { tax_estimate: "5000.05", liquid_deposits: ["fd"], policies: [{ name: "Health" }] },
    flows: { interest: "0.50" },
  });
});
