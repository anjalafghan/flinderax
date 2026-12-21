import { afterEach, expect, test } from "bun:test";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { SurplusOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { SpareCard } from "./SpareCard";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const surplus: SurplusOut = {
  reserve: {
    account_name: "Kotak",
    spare_paise: 3_000_000,
    steps: [
      { kind: "bill", id: "ins", due_on: "2027-01-12", title: "Put ₹11,496 toward Insurance", amount_paise: 1_149_600, why: "Insurance of ₹11,496 is due 12 Jan." },
      { kind: "goal", id: "trip", due_on: null, title: "Put ₹10,000 toward Trip", amount_paise: 1_000_000, why: "Trip is behind." },
    ],
    kept_paise: 850_400,
  },
};

test("the server's plan for the spare money, then apply sends the spare it was shown", async () => {
  const posts = fakeApi({ "/api/plan/surplus": surplus });
  renderPage(<SpareCard />);
  expect(await screen.findByText("Spare money in Kotak")).toBeTruthy();
  expect(screen.getByText("₹30,000")).toBeTruthy();
  expect(screen.getByText("Put ₹11,496 toward Insurance")).toBeTruthy();
  expect(screen.getByText("Trip is behind.")).toBeTruthy();
  expect(screen.getByText("Keep ₹8,504 as savings")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Apply this plan" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.url).toBe("/api/plan/spare/apply");
  expect(posts[0]!.body).toEqual({ spare_paise: 3_000_000 });
  expect(posts[0]!.key).toBeTruthy();
});

test("a reserve that changed since says so", async () => {
  fakeApi({ "/api/plan/surplus": surplus }, () => new Response(JSON.stringify({ message: "Kotak has changed since: look at the plan again" }), { status: 409 }));
  renderPage(<SpareCard />);
  fireEvent.click(await screen.findByRole("button", { name: "Apply this plan" }));
  expect(await screen.findByText(/has changed since/)).toBeTruthy();
});

test("no plan, no card", async () => {
  fakeApi({ "/api/plan/surplus": { reserve: { account_name: "Kotak", spare_paise: 10_000, steps: [], kept_paise: 10_000 } } });
  const { container } = renderPage(<SpareCard />);
  await act(() => new Promise((r) => setTimeout(r, 20)));
  expect(container.textContent).toBe("");
});
