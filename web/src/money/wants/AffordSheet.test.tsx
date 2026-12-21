import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { AffordAnswer } from "@/services/generated";
import { renderPage } from "@/test/page";
import { AffordSheet } from "./AffordSheet";
import { fakeFetch, fitsIf, notWithin12, wants } from "./testData";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

function ask(answer: AffordAnswer) {
  const f = fakeFetch({}, (url) => (url === "/api/plan/afford" ? answer : { ...wants, say: "Done" }));
  globalThis.fetch = f.fetch;
  renderPage(<AffordSheet wants={wants} onClose={() => {}} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Price" }), { target: { value: "4,000" } });
  fireEvent.click(screen.getByRole("button", { name: "Ask" }));
  return f.posts;
}

describe("AffordSheet", () => {
  test("a FitsIf answer shows its steps and Do this sends them back as shown", async () => {
    const posts = ask(fitsIf);
    expect(await screen.findByText("Fits if you pause Want B")).toBeTruthy();
    expect(screen.getByText("Want B is ready a month later")).toBeTruthy();
    expect(screen.getByText("₹3,000 Personal money free + ₹2,532 Pause Want B − ₹4,000 Price = ₹1,532 Left")).toBeTruthy();
    const asked = posts.find((p) => p.url === "/api/plan/afford")!.body;
    expect(asked).toMatchObject({ amount: "4,000", when: "now", envelope_id: null, pay: { mode: "now" } });
    fireEvent.click(screen.getByRole("button", { name: "Do this" }));
    await waitFor(() => expect(posts.some((p) => p.url === "/api/wants/afford/apply")).toBe(true));
    const apply = posts.find((p) => p.url === "/api/wants/afford/apply")!;
    expect(apply.body).toEqual({ ask: asked, steps: fitsIf.steps, name: null });
    expect(apply.key).toBeTruthy();
  });

  test("Not within 12 months says what it would take and offers nothing to do", async () => {
    ask(notWithin12);
    expect(await screen.findByText("Not within 12 months")).toBeTruthy();
    expect(screen.getByText("It would take ₹33,334 a month for 12 months")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Do this" })).toBeNull();
  });

  test("the months to pick are the server's words", () => {
    globalThis.fetch = fakeFetch({}).fetch;
    renderPage(<AffordSheet wants={wants} onClose={() => {}} />);
    const when = screen.getByRole("combobox", { name: "When" });
    expect([...when.querySelectorAll("option")].map((o) => o.textContent)).toEqual(["Now", "January", "February"]);
  });

  test("an EMI shows the monthly, the extra and how it is kept", async () => {
    const emi: AffordAnswer = {
      ...notWithin12,
      verdict: "emi_fits",
      headline: "Fits on EMI: ₹2,611 a month for 6 months",
      say: "Costs ₹666 more than paying now (interest, fee and GST)",
      emi: { assessment:"Comfortable", warnings:[], monthly_paise: 261_100, months: 6, fees_paise: 0, total_paise: 1_566_600, extra_paise: 66_600, until: "2027-06-01", kept_text: "Estimated instalments of ₹2,611 a month on your card until June" },
    };
    const f = fakeFetch({}, () => emi);
    globalThis.fetch = f.fetch;
    renderPage(<AffordSheet wants={wants} onClose={() => {}} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Price" }), { target: { value: "15,000" } });
    fireEvent.click(screen.getByRole("radio", { name: "EMI" }));
    fireEvent.change(screen.getByRole("spinbutton", { name: "Months" }), { target: { value: "6" } });
    fireEvent.change(screen.getByRole("textbox", { name: "Interest % a year" }), { target: { value: "15" } });
    fireEvent.change(screen.getByRole("textbox", { name: "Fee" }), { target: { value: "199" } });
    fireEvent.click(screen.getByRole("button", { name: "Ask" }));
    expect(await screen.findByText("Estimated instalments of ₹2,611 a month on your card until June")).toBeTruthy();
    expect(screen.getByText("₹2,611 a month")).toBeTruthy();
    expect(screen.getByText("₹666 extra")).toBeTruthy();
    expect(f.posts[0]!.body).toMatchObject({ amount: "15,000", fee: "199", pay: { mode: "emi", months: 6, rate_bps: 1500 } });
  });

  test("FitsLater's pauses wait for their month; Do this makes the envelope", async () => {
    const later: AffordAnswer = {
      ...fitsIf,
      verdict: "fits_later",
      headline: "Fits in March if you put ₹2,000 a month",
      steps: [{ kind: "pause", goal_id: "b", name: "Want B", paise: 253_200, effect: "pause Want B in January" }],
      month: "2027-02-28",
      monthly_paise: 200_000,
      new_envelope: { goal_id: null, name: null, target_paise: 400_000, monthly_paise: 200_000, by: "2027-03-01" },
    };
    const posts = ask(later);
    expect(await screen.findByText("Fits in March if you put ₹2,000 a month")).toBeTruthy();
    expect(screen.getByText(/done when the month comes/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Do this" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(screen.getByRole("textbox", { name: "Name the new envelope" }), { target: { value: "Shoes" } });
    fireEvent.click(screen.getByRole("button", { name: "Do this" }));
    await waitFor(() => expect(posts.some((p) => p.url === "/api/wants/afford/apply")).toBe(true));
    expect(posts.find((p) => p.url === "/api/wants/afford/apply")!.body).toMatchObject({ steps: later.steps, name: "Shoes" });
  });

  test("an envelope that covers it: Do this marks it bought", async () => {
    const covered: AffordAnswer = { ...fitsIf, verdict: "fits_now", headline: "Fits from Want B", steps: [] };
    const f = fakeFetch({}, (url) => (url === "/api/plan/afford" ? covered : { ...wants, say: "Bought Want B" }));
    globalThis.fetch = f.fetch;
    renderPage(<AffordSheet wants={wants} onClose={() => {}} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Price" }), { target: { value: "4,000" } });
    fireEvent.change(screen.getByRole("combobox", { name: "From an envelope" }), { target: { value: "b" } });
    fireEvent.click(screen.getByRole("button", { name: "Ask" }));
    fireEvent.click(await screen.findByRole("button", { name: "Do this" }));
    await waitFor(() => expect(f.posts.some((p) => p.url === "/api/wants/bought")).toBe(true));
    expect(f.posts.find((p) => p.url === "/api/wants/bought")!.body).toEqual({ goal_id: "b", price: "4,000", paid_from: { from: "spending" } });
  });
});
