import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { Toaster } from "@/components/ui/toaster";
import type { ArchivedGoal, GoalFunding, GoalOut, GoalsOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeFetch } from "@/money/wants/testData";
import { GoalsSection } from "./GoalsSection";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

/** A goal all of whose saved money is backed, due on its date. */
const backed = (g: Omit<GoalOut, "funding">): GoalFunding => ({
  goal_id: g.id,
  name: g.name,
  account_id: "kotak",
  tier: "planned",
  target_paise: g.target_paise,
  allocated_paise: g.saved_paise,
  funded_paise: g.saved_paise,
  awaiting_paise: 0,
  available_paise: g.protected ? 0 : g.saved_paise,
  protected: g.protected,
  forecast: { outlook: "on_time", funded_by: g.ready_by, deadline: g.ready_by, behind_this_month: false, text: "All saved by Mar 2027, the month it is due." },
});

const goal = ({ funding, ...over }: Partial<GoalOut>): GoalOut => {
  const g = { ...base, ...over };
  return { ...g, funding: funding ?? backed(g) };
};

const base: Omit<GoalOut, "funding"> = {
  id: "g1",
  name: "Laptop",
  bucket: "wants",
  kind: "custom",
  target_date: "2027-03-01",
  priority: 1,
  repeat_months: null,
  hold: "move",
  can_skip: true,
  safety_net: false,
  target_paise: 12_000_000,
  saved_paise: 4_000_000,
  this_month_paise: 2_000_000,
  needs_monthly_paise: 2_000_000,
  months_left: 4,
  status: "on_track",
  ready: false,
  reached_by: null,
  fixes: [],
  skipped_paise: 0,
  refill_left_paise: 0,
  protected: false,
  emergency: false,
  keep: false,
  account_id: null,
  drawn_paise: 0,
  untaken_paise: 0,
  ready_by: "2027-03-01",
  back_on_track_by: null,
};

const noSummary: GoalsOut["summary"] = { months_covered_tenths: null, saved_paise: 0, funded_paise: 0, target_paise: 0, active: 0, fill_order: [] };

function serve(goals: GoalOut[], archived: ArchivedGoal[] = [], summary: GoalsOut["summary"] = noSummary, more: Partial<GoalsOut> = {}) {
  const out: GoalsOut = { goals, reserve: null, recovery: [], summary, ...more };
  const f = fakeFetch(
    { "/api/goals": out, "/api/goals/archived": archived, "/api/accounts": [{ account_id: "hdfc", name: "HDFC" }], "/api/dashboard/summary": { today: "2026-12-15" } },
    (url) => (url.endsWith("/create") ? { goal_id: "new", status: true } : { status: true }),
  );
  globalThis.fetch = f.fetch;
  return f.posts;
}

const page = () =>
  renderPage(
    <>
      <GoalsSection />
      <Toaster />
    </>,
  );

describe("GoalsSection", () => {
  test("the summary tiles: emergency cover and what is saved; the fill order is folded under the list", async () => {
    serve(
      [goal({ id: "w", name: "Bag" }), goal({ id: "n", name: "Backup", bucket: "needs" })],
      [],
      { months_covered_tenths: 42, saved_paise: 8_000_000, funded_paise: 8_000_000, target_paise: 24_000_000, active: 2, fill_order: ["n", "w"] },
    );
    page();
    const tiles = await screen.findByRole("region", { name: "Goals summary" });
    expect(tiles.textContent).toContain("4.2 months");
    expect(tiles.textContent).toContain("₹80,000");
    expect(tiles.textContent).toContain("of ₹2,40,000 across 2 goals");
    const order = screen.getByRole("list", { name: "Which goal fills first" });
    expect(within(order).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["1BackupSafety money", "2BagSaving up"]);
  });

  test("no monthly cost yet: the cover tile says so", async () => {
    serve([goal({})], [], { ...noSummary, active: 1, saved_paise: 4_000_000, funded_paise: 4_000_000, target_paise: 12_000_000, fill_order: ["g1"] });
    page();
    const tiles = await screen.findByRole("region", { name: "Goals summary" });
    expect(tiles.textContent).toContain("None yet");
    expect(tiles.textContent).toContain("across 1 goal");
  });

  test("each goal reads saved of target, a month's share and when it is fully funded", async () => {
    serve([goal({})]);
    page();
    expect(await screen.findByText("₹40,000 of ₹1,20,000 saved · ₹20,000 a month")).toBeTruthy();
    expect(screen.getByText("All saved by Mar 2027, the month it is due.")).toBeTruthy();
  });

  test("a goal partly promised elsewhere: only what is there counts as saved, what is missing is said, and when it is full", async () => {
    // The owner's savings backup on 21 Dec 2026 (ruling 2026-12-21-funded-money).
    const backup = goal({
      id: "b",
      name: "savings backup",
      bucket: "needs",
      target_paise: 10_000_000,
      saved_paise: 2_384_444,
      this_month_paise: 10_657,
      status: "behind",
      protected: true,
      funding: {
        goal_id: "b",
        name: "savings backup",
        account_id: "kotak",
        tier: "safety_net",
        target_paise: 10_000_000,
        allocated_paise: 2_384_444,
        funded_paise: 41_716,
        awaiting_paise: 2_342_728,
        available_paise: 0,
        protected: true,
        forecast: {
          outlook: "on_time",
          funded_by: "2028-01-01",
          deadline: "2028-03-30",
          behind_this_month: true,
          text: "Behind this month while the goals above it fill; all saved by Jan 2028, in time for Mar 2028.",
        },
      },
    });
    const recovery = {
      account_id: "kotak",
      name: "Kotak savings",
      balance_paise: 5_722_109,
      allocated_paise: 8_064_837,
      awaiting_paise: 2_342_728,
      overdrawn_paise: 0,
      from_savings_by: "2028-01-01",
      transfer_paise: 2_342_728,
      reduce: [{ goal_id: "b", name: "savings backup", paise: 2_342_728 }],
      impact: [{ goal_id: "b", name: "savings backup", as_is: "2028-01-01", after_transfer: "2027-12-01", after_reduce: "2028-01-01" }],
      text: "",
    };
    serve([backup], [], { ...noSummary, active: 1, saved_paise: 2_384_444, funded_paise: 41_716, target_paise: 10_000_000, fill_order: ["b"] }, { recovery: [recovery] });
    page();
    const card = (await screen.findByRole("heading", { name: "savings backup" })).closest("li") as HTMLElement;
    expect(within(card).getByText("₹417.16 of ₹1,00,000 saved · ₹106.57 a month")).toBeTruthy();
    expect(within(card).getByText("₹23,427.28 more is promised to it but isn't in the bank yet.")).toBeTruthy();
    expect(within(card).getByText(/all saved by Jan 2028, in time for Mar 2028/)).toBeTruthy();
    const tiles = screen.getByRole("region", { name: "Goals summary" });
    expect(tiles.textContent).toContain("₹417.16");
    expect(tiles.textContent).not.toContain("₹23,844.44");
    // The account: what is there, what is promised, and the three ways it closes. Nothing is done for you.
    const gap = screen.getByRole("region", { name: "Not in the bank yet" });
    expect(gap.textContent).toContain("Kotak savings promises ₹23,427.28 more than it holds");
    expect(gap.textContent).toContain("it catches up by January 2028");
    expect(within(gap).queryByRole("list")).toBeNull();
    fireEvent.click(within(gap).getByRole("button", { name: "Ways to close it" }));
    expect(gap.textContent).toContain("₹57,221.09");
    expect(gap.textContent).toContain("₹80,648.37");
    const ways = within(gap).getAllByRole("listitem").map((li) => li.textContent);
    expect(ways).toEqual([
      "Wait. The savings your goals don't take close it by January 2028, if you make the monthly move.",
      "Move ₹23,427.28 in from another account, only if you really have it. Then savings backup is full by December 2027.",
      "Or lower savings backup by ₹23,427.28 to what is really there: on the goal, Put money in with a minus amount.",
    ]);
    expect(gap.textContent).toContain("Joy never moves money or lowers a goal by itself.");
  });

  test("a dipped goal adds when it is back on track; a ready one says Ready to buy", async () => {
    serve([
      goal({ id: "d", name: "Trip", drawn_paise: 500_000, refill_left_paise: 400_000, back_on_track_by: "2027-03-01", ready_by: "2027-05-01" }),
      goal({ id: "r", name: "Phone", ready: true, status: "done", saved_paise: 12_000_000, this_month_paise: 0 }),
    ]);
    page();
    const trip = (await screen.findByRole("heading", { name: "Trip" })).closest("li")!;
    expect(within(trip as HTMLElement).getByText(/₹4,000 left to refill, estimated by March/)).toBeTruthy();
    const phone = screen.getByRole("heading", { name: "Phone" }).closest("li")!;
    expect(within(phone as HTMLElement).getByText("Ready to buy")).toBeTruthy();
  });

  test("the page never uses the words want or need", async () => {
    serve([goal({}), goal({ id: "n", name: "Cushion", bucket: "needs", target_date: null, ready_by: null })], [], {
      months_covered_tenths: 30,
      saved_paise: 1,
      funded_paise: 1,
      target_paise: 2,
      active: 2,
      fill_order: ["n", "g1"],
    });
    page();
    await screen.findByRole("heading", { name: "Cushion" });
    fireEvent.click(screen.getByRole("button", { name: "Add a goal" }));
    const text = document.body.textContent ?? "";
    expect(/\b(wants?|needs?)\b/i.test(text)).toBe(false);
  });

  test("create posts name, target, date, kind of saving, priority and repeat", async () => {
    const posts = serve([]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Add a goal" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Emergency cushion" } });
    fireEvent.change(screen.getByLabelText("Target"), { target: { value: "1,50,000" } });
    fireEvent.click(screen.getByRole("radio", { name: "Safety money" }));
    fireEvent.change(screen.getByLabelText(/^By/), { target: { value: "2027-06-01" } });
    fireEvent.change(screen.getByLabelText("Priority"), { target: { value: "2" } });
    fireEvent.change(screen.getByLabelText("Comes round again"), { target: { value: "4" } });
    fireEvent.click(screen.getByRole("button", { name: "Add goal" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/goals/create");
    expect(posts[0]!.key).toBeTruthy();
    expect(posts[0]!.body).toMatchObject({
      name: "Emergency cushion",
      target: "1,50,000",
      target_date: "2027-06-01",
      bucket: "needs",
      priority: 2,
      repeat_months: 4,
    });
  });

  test("Saving up for something is the other bucket, and it asks for a date", async () => {
    const posts = serve([]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Add a goal" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Camera" } });
    fireEvent.change(screen.getByLabelText("Target"), { target: { value: "50000" } });
    fireEvent.click(screen.getByRole("radio", { name: "Saving up for something" }));
    fireEvent.click(screen.getByRole("button", { name: "Add goal" }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/when/i);
    expect(posts.length).toBe(0);
    fireEvent.change(screen.getByLabelText(/^By/), { target: { value: "2027-02-01" } });
    fireEvent.click(screen.getByRole("button", { name: "Add goal" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ bucket: "wants", target: "50000", repeat_months: null });
    expect(posts[0]!.body).not.toHaveProperty("target_paise");
  });

  test("Archive gives a toast whose Undo brings the goal back", async () => {
    const posts = serve([goal({})]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Edit goal Laptop" }));
    fireEvent.click(screen.getByRole("button", { name: "Archive Laptop" }));
    expect(posts).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Tap again to archive" }));
    await waitFor(() => expect(posts.map((p) => p.url)).toEqual(["/api/goals/archive"]));
    expect(posts[0]!.body).toEqual({ goal_id: "g1" });
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(posts.map((p) => p.url)).toEqual(["/api/goals/archive", "/api/goals/unarchive"]));
    expect(posts[1]!.body).toEqual({ goal_id: "g1" });
  });

  test("Contribute sends the rupees as typed (the server reads them), a minus sign takes money out", async () => {
    const posts = serve([goal({})]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Edit goal Laptop" }));
    fireEvent.change(screen.getByLabelText("Amount put in"), { target: { value: "2,500.50" } });
    fireEvent.click(screen.getByRole("button", { name: "Put money in Laptop" }));
    await waitFor(() => expect(posts.length).toBe(1));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(posts[0]).toMatchObject({ url: "/api/goals/contribute", body: { goal_id: "g1", amount: "2,500.50" } });

    fireEvent.click(await screen.findByRole("button", { name: "Edit goal Laptop" }));
    fireEvent.change(screen.getByLabelText("Amount put in"), { target: { value: "  " } });
    fireEvent.click(screen.getByRole("button", { name: "Put money in Laptop" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(posts.length).toBe(1);
  });

  test("a goal's date round-trips as target_date (PF-I11): shown in the edit form, posted back unchanged", async () => {
    const posts = serve([goal({ target_date: "2027-03-01" })]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Edit goal Laptop" }));
    const form = screen.getByRole("form", { name: "Edit Laptop" });
    expect((within(form).getByLabelText(/^By/) as HTMLInputElement).value).toBe("2027-03-01");
    fireEvent.click(within(form).getByRole("button", { name: "Save goal" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/goals/update");
    expect(posts[0]!.body).toMatchObject({ goal_id: "g1", target_date: "2027-03-01", bucket: "wants", kind: "custom", hold: "move" });
    expect(posts[0]!.body).not.toHaveProperty("by");
  });

  test("a need can join the safety net from its form (F-I15)", async () => {
    const posts = serve([goal({ bucket: "needs", target_date: null, ready_by: null })]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Edit goal Laptop" }));
    const form = screen.getByRole("form", { name: "Edit Laptop" });
    fireEvent.click(within(form).getByRole("checkbox", { name: "Part of the safety net" }));
    fireEvent.click(within(form).getByRole("button", { name: "Save goal" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ goal_id: "g1", bucket: "needs", safety_net: true });
  });

  test("Contribute can carry a note, and leaves it out when blank", async () => {
    const posts = serve([goal({})]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Edit goal Laptop" }));
    fireEvent.change(screen.getByLabelText("Amount put in"), { target: { value: "100" } });
    fireEvent.change(screen.getByLabelText("Note (optional)"), { target: { value: " Diwali bonus " } });
    fireEvent.click(screen.getByRole("button", { name: "Put money in Laptop" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ goal_id: "g1", amount: "100", note: "Diwali bonus" });
  });

  test("a new safety-money goal can be the emergency fund and held in an account", async () => {
    const posts = serve([]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Add a goal" }));
    const form = await screen.findByRole("form", { name: "New goal" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Safety" } });
    fireEvent.change(within(form).getByLabelText("Target"), { target: { value: "100000" } });
    fireEvent.click(within(form).getByRole("radio", { name: "Safety money" }));
    fireEvent.click(within(form).getByRole("checkbox", { name: "This is my emergency fund" }));
    await waitFor(() => expect(within(form).getByRole("option", { name: "HDFC" })).toBeTruthy());
    fireEvent.change(within(form).getByLabelText("Held in"), { target: { value: "hdfc" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add goal" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toMatchObject({ kind: "emergency", bucket: "needs", account_id: "hdfc" });
  });

  test("the emergency fund is not offered again once there is one", async () => {
    serve([goal({ kind: "emergency", bucket: "needs", target_date: null, ready_by: null })]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Add a goal" }));
    const form = await screen.findByRole("form", { name: "New goal" });
    fireEvent.click(within(form).getByRole("radio", { name: "Safety money" }));
    expect(within(form).queryByRole("checkbox", { name: "This is my emergency fund" })).toBeNull();
  });

  test("an archived goal can be restored", async () => {
    const posts = serve([], [{ goal_id: "old", name: "Old bike", target_paise: 100_000, saved_paise: 50_000 }]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Put away goal Old bike" }));
    fireEvent.click(screen.getByRole("button", { name: "Restore Old bike" }));
    await waitFor(() => expect(posts[0]).toMatchObject({ url: "/api/goals/unarchive", body: { goal_id: "old" } }));
  });
});
