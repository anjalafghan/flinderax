import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { Plan } from "@/services/generated";
import { renderPage } from "@/test/page";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { MoneyIn } from "./MoneyIn";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const withAsk = {
  money_in: [{ id: "t1", account_id: "hdfc", on: "2026-12-18", amount_paise: 3_179_721, text: "₹31,797.21 came into HDFC savings on 18 Dec. What was it?" }],
} as unknown as Plan;

test("the server's words, and each answer sends its id once with a key", async () => {
  const posts = fakeApi({});
  renderPage(<MoneyIn plan={withAsk} />);
  expect(screen.getByText("₹31,797.21 came into HDFC savings on 18 Dec. What was it?")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Save it" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.url).toBe("/api/money/money_in/answer");
  expect(posts[0]!.body).toEqual({ id: "t1", answer: "save" });
  expect(posts[0]!.key).toBeTruthy();
  expect(screen.getByRole("button", { name: "Spend it" })).toBeTruthy();
});

test("nothing to ask, nothing shown", () => {
  const { container } = renderPage(<MoneyIn plan={{ money_in: [] } as unknown as Plan} />);
  expect(container.textContent).toBe("");
});
