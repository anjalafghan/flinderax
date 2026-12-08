import { afterEach, describe, expect, it } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import RewardsPage from "@/pages/RewardsPage";
import type { Discipline, DisciplineOverview } from "@/services/discipline";
import { mockApi, renderPage } from "@/test/page";

// Synthetic data only: one ticked discipline half way through its week, one read from the bank,
// rewards of each kind, a star menu and a fund.

const days = (start: number, done: number[], today: number, manual = true) =>
  Array.from({ length: 7 }, (_, i) => {
    const day = `2026-12-${String(start + i).padStart(2, "0")}`;
    return { day, done: done.includes(i), can_change: manual && start + i <= today };
  });

const base = {
  started_on: "2026-11-16",
  watch_words: "",
  watch_category: null,
  last_week: null,
  run: 2,
  best_run: 3,
  kept_weeks: 3,
  stars: 3,
  skips_left: 1,
  today_note: "",
};

const gym: Discipline = {
  ...base,
  discipline_id: "gym",
  name: "Gym",
  per_week: 4,
  kind: "days",
  this_week: { start: "2026-12-07", days: days(7, [0, 1], 9), done: 2, kept: false, skipped: false, can_skip: true },
  done_today: false,
  today_clean: null,
};

const delivery: Discipline = {
  ...base,
  discipline_id: "nd",
  name: "No food delivery",
  per_week: 7,
  kind: "abstain",
  watch_words: "swiggy, zomato",
  this_week: { start: "2026-12-07", days: days(7, [0, 1], 9, false), done: 2, kept: false, skipped: false, can_skip: true },
  done_today: false,
  today_clean: true,
};

const reward = {
  claimed_on: null,
  claimed_cost_paise: null,
  done_on: null,
  set_on: "2026-11-16",
  cost_paise: 0,
};

const overview: DisciplineOverview = {
  today: "2026-12-09",
  this_week_start: "2026-12-07",
  week_start: 1,
  max_active: 8,
  full_run: 2,
  quarter_kept: 7,
  disciplines: [gym, delivery],
  rewards: [
    { ...reward, reward_id: "r1", name: "New running shoes", kind: "treat", discipline_id: "gym", weeks_target: 12, progress: 3, cost_paise: 500_000, state: "locked" },
    { ...reward, reward_id: "r2", name: "Date jar wildcard", kind: "wildcard", discipline_id: "nd", weeks_target: 2, progress: 2, state: "earned" },
    { ...reward, reward_id: "r3", name: "Back massage", kind: "partner", discipline_id: null, weeks_target: 2, progress: 2, state: "claimed", claimed_on: "2026-12-08", claimed_cost_paise: 0 },
  ],
  fund: { monthly_paise: 100_000, since: "2026-11", paid_in_paise: 200_000, spent_paise: 0, balance_paise: 200_000 },
  stars: { earned: 6, spent: 2, balance: 4, perks: [{ perk_id: "p1", name: "Lazy morning", note: "No alarms", stars: 2 }], recent: [] },
  partner_name: "diyaya",
  owed_by_me: [{ reward_id: "x1", name: "Foot rub", claimed_on: "2026-12-06" }],
};

describe("RewardsPage", () => {
  afterEach(cleanup);

  it("shows the strip, the disciplines, the milestones and the star menu", async () => {
    mockApi({ "/api/rewards/discipline": overview });
    renderPage(<RewardsPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Rewards & Disciplines" })).toBeInTheDocument();
    expect(screen.getByText("2 disciplines still open this week")).toBeInTheDocument();
    expect(screen.getByText("7 wks kept this quarter")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Gym" })).toBeInTheDocument();
    expect(screen.getByText("Clean today so far · Auto")).toBeInTheDocument();
    expect(screen.getByText("Owed by diyaya")).toBeInTheDocument();
    expect(screen.getByText("diyaya earned it 6 Dec. You owe it.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Claim & pick a slip" })).toBeInTheDocument();
    expect(screen.getByText("3 / 12 wks")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Lazy morning" })).toBeInTheDocument();
  });

  it("checks in with one tap and filters to the bank-read ones", async () => {
    const { requested } = mockApi({ "/api/rewards/discipline": overview, "/api/rewards/discipline/check": { status: true } });
    renderPage(<RewardsPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Check in today" }));
    await waitFor(() => expect(requested).toContain("/api/rewards/discipline/check"));

    fireEvent.click(screen.getByRole("tab", { name: "Abstain · Auto" }));
    expect(screen.queryByRole("heading", { name: "Gym" })).toBeNull();
    expect(screen.getByRole("heading", { name: "No food delivery" })).toBeInTheDocument();
  });

  it("explains itself before there is anything to show", async () => {
    mockApi({ "/api/rewards/discipline": { ...overview, disciplines: [], rewards: [], owed_by_me: [], full_run: 0 } });
    renderPage(<RewardsPage />);
    expect(await screen.findByText(/Pick one or two things to hold yourself to/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Start your first/ })).toBeInTheDocument();
  });
});
