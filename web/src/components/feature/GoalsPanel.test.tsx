import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { GoalsPanel } from "./GoalsPanel";

let payload: unknown;
const realFetch = globalThis.fetch;

const view = () =>
  render(
    <MemoryRouter>
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <GoalsPanel />
      </QueryClientProvider>
    </MemoryRouter>,
  );

const base = {
  goals: [],
  available_paise: 0,
  unallocated_paise: 0,
  months_covered_tenths: null,
  emergency_suggested_paise: null,
  wants_paise: 0,
};

beforeEach(() => {
  globalThis.fetch = (async (url: string) =>
    new Response(JSON.stringify(String(url).endsWith("/api/goals") ? payload : []), {
      status: 200,
    })) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("GoalsPanel", () => {
  test("says what Kotak holds against what the goals count as saved", async () => {
    payload = {
      ...base,
      reserve: { account_name: "Kotak", savings_paise: 3_000_000, goals_saved_paise: 4_500_000, short_paise: 1_500_000 },
    };
    view();
    const line = await screen.findByTestId("reserve-holds");
    expect(line.textContent).toContain("Kotak holds ₹30,000 of savings");
    expect(line.textContent).toContain("₹45,000 your goals count as saved: ₹15,000 short.");
  });

  test("says nothing when no goal counts anything as saved", async () => {
    payload = {
      ...base,
      reserve: { account_name: "Kotak", savings_paise: 3_000_000, goals_saved_paise: 0, short_paise: 0 },
    };
    view();
    await screen.findByText(/fill from your savings in priority order/i);
    expect(screen.queryByTestId("reserve-holds")).toBeNull();
  });

  test("a saved-up goal says to take the money out of the reserve and buy it", async () => {
    payload = {
      ...base,
      reserve: { account_name: "Kotak", savings_paise: 500_000, goals_saved_paise: 500_000, short_paise: 0 },
      goals: [
        {
          id: "g1", name: "Shoes", bucket: "wants", ready: true, status: "done",
          target_paise: 500_000, saved_paise: 500_000, this_month_paise: 0, needs_monthly_paise: 0,
          months_left: 0, reached_by: null, fixes: [], kind: "custom", target_date: "2027-04-30", priority: 1,
        },
      ],
    };
    view();
    expect(await screen.findByText("Ready to buy")).toBeInTheDocument();
    const line = screen.getByRole("button", { name: "Bought" }).closest("li");
    expect(line?.textContent).toMatch(/Shoes: take ₹5,000(\.00)? out of Kotak and buy it\./);
    expect(screen.getByRole("button", { name: "Bought" })).toBeInTheDocument();
  });
});
