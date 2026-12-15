import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import { plan } from "@/money/pots/testData";
import { failWith, mockApi, renderPage } from "@/test/page";
import TodayPage from "./Today";

afterEach(cleanup);

describe("Today", () => {
  test("the order: hero, pots line, month line, freshness, savings dip, gaps", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(<TodayPage />);
    await screen.findByRole("heading", { name: "Left to spend until payday" });
    const at = (n: Node | string) => (typeof n === "string" ? document.body.textContent!.indexOf(n) : -1);
    const order = [
      "Left to spend until payday",
      "Needs ₹3,000 left",
      "Spending is on track",
      "HDFC from bank text",
      "taken from your goals",
      "Kotak is ₹6,839 short",
    ].map((t) => at(t));
    expect(order.every((i) => i >= 0)).toBe(true);
    expect([...order].sort((x, y) => x - y)).toEqual(order);
    expect(screen.queryByText(/Safe to spend/)).toBeNull();
    expect(screen.getByText(/until 30 Dec/)).toBeTruthy();
  });

  test("a gap shows in red with a link to its account on Money (PF6)", async () => {
    mockApi({ "/api/dashboard/summary": plan });
    renderPage(<TodayPage />);
    const links = await screen.findAllByRole("link", { name: "Kotak is ₹6,839 short" });
    const last = links[links.length - 1]!;
    expect(last.getAttribute("href")).toBe("/money#account-kotak");
    expect(last.className).toContain("text-accent-red");
  });

  test("a failed load says so", async () => {
    mockApi({ "/api/dashboard/summary": failWith(500, { message: "Not now" }) });
    renderPage(<TodayPage />);
    expect(await screen.findByRole("alert")).toBeTruthy();
  });
});
