import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import type { AccountEarmarks } from "@/services/generated";
import { renderPage } from "@/test/page";
import { EarmarkBar } from "./EarmarkBar";

afterEach(cleanup);

const how = (paise: number) => ({ terms: [], result_paise: paise, result_label: "Free" });

/** HDFC ₹40,000: ₹10,000 bills, ₹20,000 savings to move, ₹10,000 left to spend. */
const hdfc: AccountEarmarks = {
  account_id: "hdfc",
  name: "HDFC",
  role: "spending",
  balance_paise: 4_000_000,
  balance_as_of: "2026-12-10T04:30:00Z",
  earmarks: [
    { kind: "fixed_payments", label: "Fixed payments", paise: 1_000_000, ref_id: null },
    { kind: "savings_to_move", label: "Savings to move", paise: 2_000_000, ref_id: null },
    { kind: "left_to_spend", label: "Left to spend", paise: 1_000_000, ref_id: null },
  ],
  free: { paise: 0, how: how(0) },
  gap: null,
  bank_check: null,
};

/** The gold fixture's Kotak: ₹19,424 against ₹27,303 promised. */
const kotak: AccountEarmarks = {
  account_id: "kotak",
  name: "Kotak",
  role: "reserve",
  balance_paise: 1_942_400,
  balance_as_of: "2026-12-10T00:00:00Z",
  earmarks: [
    { kind: "need_goal", label: "Emergency", paise: 2_000_000, ref_id: "em" },
    { kind: "need_goal", label: "Backup", paise: 634_500, ref_id: "bk" },
    { kind: "bill_set_aside", label: "Insurance", paise: 95_800, ref_id: "ins" },
  ],
  free: { paise: -787_900, how: how(-787_900) },
  gap: {
    paise: 787_900,
    causes: [{ txn_id: "gold", on: "2026-12-09", amount_paise: 3_291_000, took_paise: 787_900 }],
    text: "₹32,910 on 9 Dec took ₹7,879 of goal money",
  },
  bank_check: { at: "2026-12-10T05:30:00Z", expected_paise: 1_932_400, bank_paise: 1_942_400, diff_paise: 10_000 },
};

const widths = (c: HTMLElement) =>
  [...c.querySelectorAll<HTMLElement>("[data-earmark]")].map((s) => Number.parseFloat(s.style.width));

describe("EarmarkBar", () => {
  test("segments are sized by their share of the balance; left to spend is good", () => {
    const { container } = renderPage(<EarmarkBar account={hdfc} />);
    expect(widths(container)).toEqual([25, 50, 25]);
    const left = container.querySelector('[data-earmark="left_to_spend"]')!;
    expect(left.className).toContain("bg-good");
    expect(screen.queryByText(/short/)).toBeNull();
  });

  test("a gap is drawn in red after the bar, with each cause", () => {
    const { container } = renderPage(<EarmarkBar account={kotak} />);
    // Promised ₹27,303 is more than the ₹19,424 held: shares of what is promised, still in proportion.
    const w = widths(container);
    expect(w[0]! / w[1]!).toBeCloseTo(2_000_000 / 634_500, 5);
    expect(w.reduce((a, b) => a + b, 0)).toBeCloseTo(100, 5);
    const short = screen.getByText("₹7,879 short");
    expect(short.className).toContain("text-accent-red");
    expect(container.querySelector("[data-gap]")!.className).toContain("bg-accent-red");
    // The engine's summary as it wrote it; each cause from its own fields.
    expect(screen.getByText("₹32,910 on 9 Dec took ₹7,879 of goal money")).toBeTruthy();
    const cause = container.querySelector('[data-cause="gold"]')!;
    expect(cause.textContent).toBe("9 Dec · ₹32,910 out · took ₹7,879");
    expect(screen.getByText("Kotak says ₹19,424; joy expected ₹19,324")).toBeTruthy();
  });

  test("a gap's summary shows even with no cause", () => {
    const before = { ...kotak, gap: { paise: 787_900, causes: [], text: "₹7,879 short from before" } };
    renderPage(<EarmarkBar account={before} />);
    expect(screen.getByText("₹7,879 short from before")).toBeTruthy();
  });

  test("segments are set apart by a thin line, and the bar says its figures", () => {
    const { container } = renderPage(<EarmarkBar account={kotak} />);
    const segs = [...container.querySelectorAll<HTMLElement>("[data-earmark]")];
    expect(segs[0]!.className).not.toContain("border-l");
    for (const s of segs.slice(1)) expect(s.className).toContain("border-l-2 border-card");
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe(
      "Kotak ₹19,424: Emergency ₹20,000, Backup ₹6,345, Insurance ₹958; ₹7,879 short",
    );
    expect(screen.getByRole("button", { name: "Set Kotak balance" })).toBeTruthy();
  });

  test("no hex colours in any class name", () => {
    const { container } = renderPage(<EarmarkBar account={kotak} />);
    for (const el of container.querySelectorAll("*")) {
      expect(String(el.getAttribute("class") ?? "")).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
      expect(String(el.getAttribute("style") ?? "")).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
    }
  });

  test("an open tap's unpaid rest shows as tapped, not seen yet", () => {
    renderPage(<EarmarkBar account={kotak} unseenPaise={400_000} />);
    expect(screen.getByText("₹4,000 tapped, not seen yet")).toBeTruthy();
  });
});
