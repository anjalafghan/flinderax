import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { renderPage } from "@/test/page";
import { TakeBackSheet } from "./TakeBackSheet";
import { envelopeB, fakeFetch, preview, wants } from "./testData";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("TakeBackSheet", () => {
  test("confirm waits for the preview of the amount typed, then sends its saved figure", async () => {
    let release: () => void = () => {};
    const held = new Promise<void>((r) => (release = r));
    const f = fakeFetch({}, async (url) => {
      if (url === "/api/wants/take-back/preview") {
        await held;
        return preview;
      }
      return { ...wants, say: "Move ₹2,000 from Kotak to HDFC, then say you moved it" };
    });
    globalThis.fetch = f.fetch;
    renderPage(<TakeBackSheet envelope={envelopeB} onClose={() => {}} />);
    const spend = () => screen.getByRole("button", { name: "Take it back to spend" }) as HTMLButtonElement;
    const keep = () => screen.getByRole("button", { name: "Leave it in savings" }) as HTMLButtonElement;
    expect(spend().disabled).toBe(true);
    fireEvent.change(screen.getByRole("textbox", { name: "How much" }), { target: { value: "2,000" } });
    await waitFor(() => expect(f.posts.some((p) => p.url === "/api/wants/take-back/preview")).toBe(true));
    expect(f.posts.find((p) => p.url === "/api/wants/take-back/preview")!.body).toEqual({ goal_id: "b", amount: "2,000" });
    expect(spend().disabled).toBe(true);
    expect(keep().disabled).toBe(true);
    release();
    expect(await screen.findByText("Take ₹2,000 from Want B? Want B is ready in March, not February.")).toBeTruthy();
    expect(screen.getByText("Move ₹2,000 from Kotak to HDFC")).toBeTruthy();
    // "Leave it in savings" is final, and says so before it is chosen (M14).
    expect(screen.getByText("Less is promised to Want B, and this can't be undone. No money moves.")).toBeTruthy();
    await waitFor(() => expect(spend().disabled).toBe(false));
    fireEvent.click(spend());
    await waitFor(() => expect(f.posts.some((p) => p.url === "/api/wants/take-back")).toBe(true));
    const sent = f.posts.find((p) => p.url === "/api/wants/take-back")!;
    expect(sent.body).toEqual({ goal_id: "b", amount: "2,000", to_spending: true, expect_saved_paise: 700_000 });
    expect(sent.key).toBeTruthy();
  });

  test("an amount beyond the funded balance can be released but never moved", async () => {
    const f = fakeFetch({}, () => ({ ...preview, funded_paise: 41_716, text: "Only ₹417.16 is funded." }));
    globalThis.fetch = f.fetch;
    renderPage(<TakeBackSheet envelope={{ ...envelopeB, funded_paise: 41_716 }} onClose={() => {}} />);
    fireEvent.change(screen.getByRole("textbox", { name: "How much" }), { target: { value: "2,000" } });
    await screen.findByText("Only ₹417.16 is funded.");
    expect(screen.queryByText(/Move ₹/)).toBeNull();
    expect((screen.getByRole("button", { name: "Take it back to spend" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Leave it in savings" }) as HTMLButtonElement).disabled).toBe(false);
  });

  test("a changed amount needs its own preview before confirming", async () => {
    const f = fakeFetch({}, (url, body) => (url === "/api/wants/take-back/preview" && (body as { amount: string }).amount === "2,000" ? preview : new Promise(() => {})));
    globalThis.fetch = f.fetch;
    renderPage(<TakeBackSheet envelope={envelopeB} onClose={() => {}} />);
    const amount = screen.getByRole("textbox", { name: "How much" });
    fireEvent.change(amount, { target: { value: "2,000" } });
    await screen.findByText(preview.text);
    fireEvent.change(amount, { target: { value: "3,000" } });
    await waitFor(() => expect((screen.getByRole("button", { name: "Take it back to spend" }) as HTMLButtonElement).disabled).toBe(true));
  });
});
