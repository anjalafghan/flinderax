import { afterEach, describe, expect, mock, test } from "bun:test";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

import type { PickWrite, PotChoice } from "@/services/generated";
import { pickers } from "./fixtures";
import { Picker, type PickerProps } from "./Picker";

afterEach(cleanup);

function show(over: Partial<PickerProps> = {}) {
  const onPick = mock<(pot: PotChoice, write: PickWrite | null) => void>(() => {});
  const ui = (p: Partial<PickerProps>) => (
    <Picker payee="Merchant A" amount={245_000} on="2026-12-08" guess="savings" pots={pickers.picker} pending={false} onPick={onPick} {...over} {...p} />
  );
  return { onPick, ...render(ui({})), ui };
}

/** What a call to onPick said: the pot and what it writes. */
const said = (m: { mock: { calls: [PotChoice, PickWrite | null][] } }, i = -1) => {
  const [pot, write] = m.mock.calls.at(i)!;
  return { pot: pot.pot, write };
};
const answer = (kind: string, extra: Record<string, unknown> = {}) => ({
  route: "answer",
  body: { txn_id: "q", parts: [{ kind, amount_paise: 245_000, goal_id: null, commitment_id: null, ...extra }] },
});

const labels = (c: HTMLElement) => [...c.querySelectorAll("[role=group] button")].map((b) => b.textContent);

describe("Picker", () => {
  test("the question names the payee and the day", () => {
    show();
    expect(screen.getByText("₹2,450 to Merchant A on 8 Dec. What was it?")).toBeTruthy();
  });

  test("a heading of null leaves the sentence out, and a given one replaces it", () => {
    const { container, rerender, ui } = show({ heading: null });
    expect(container.querySelector("p")).toBeNull();
    rerender(ui({ heading: "₹9 went before 1 Dec" }));
    expect(screen.getByText("₹9 went before 1 Dec")).toBeTruthy();
  });

  test("a Kotak question offers From savings first and Split last", () => {
    const { container } = show();
    expect(labels(container)).toEqual(["From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split"]);
  });

  test("the guessed chip is inverted and pressed; the others are not", () => {
    show();
    const on = screen.getByRole("button", { name: "From savings" });
    expect(on.getAttribute("aria-pressed")).toBe("true");
    expect(on.className).toContain("bg-foreground");
    const off = screen.getByRole("button", { name: "Just spending" });
    expect(off.getAttribute("aria-pressed")).toBe("false");
    expect(off.className).not.toContain("bg-foreground");
  });

  test("a guess that isn't offered falls to the first one", () => {
    show({ guess: "date", without: ["date"] });
    expect(screen.getByRole("button", { name: "From savings" }).getAttribute("aria-pressed")).toBe("true");
  });

  test("one tap on a choice that names nothing submits, the guessed one too", () => {
    const { onPick } = show();
    fireEvent.click(screen.getByRole("button", { name: "Just spending" }));
    expect(said(onPick)).toEqual({ pot: "myself", write: answer("myself") as PickWrite });
    cleanup();
    const second = show();
    fireEvent.click(screen.getByRole("button", { name: "From savings" }));
    expect(said(second.onPick)).toEqual({ pot: "savings", write: answer("want_from_savings") as PickWrite });
  });

  test("a goal or a bill names which one first; Save is off until it is picked", () => {
    const { onPick } = show();
    fireEvent.click(screen.getByRole("button", { name: "A bill or fixed payment" }));
    expect(onPick).not.toHaveBeenCalled();
    const save = screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    const list = screen.getByRole("combobox", { name: "Which fixed payment" }) as HTMLSelectElement;
    expect([...list.options].map((o) => o.text)).toEqual(["Pick the payment", "Insurance", "Not one in particular"]);
    fireEvent.change(list, { target: { value: "need:" } });
    fireEvent.click(save);
    expect(said(onPick)).toEqual({ pot: "bill", write: answer("need") as PickWrite });
  });

  test("Saved or invested with one way is one tap; with two it asks", () => {
    const one = show({ pots: pickers.picker_one_way });
    fireEvent.click(screen.getByRole("button", { name: "Saved or invested" }));
    expect(said(one.onPick)).toEqual({ pot: "saved", write: answer("invested") as PickWrite });
    cleanup();
    const two = show();
    fireEvent.click(screen.getByRole("button", { name: "Saved or invested" }));
    expect(two.onPick).not.toHaveBeenCalled();
    expect([...(screen.getByRole("combobox", { name: "How it was saved" }) as HTMLSelectElement).options].map((o) => o.text)).toEqual(["Pick one", "Invested", "Money moved to HDFC"]);
  });

  test("Split is chosen, not submitted as an answer", () => {
    const { onPick } = show();
    fireEvent.click(screen.getByRole("button", { name: "Split" }));
    expect(said(onPick)).toEqual({ pot: "split", write: null });
  });

  test("a second tap while pending sends nothing", async () => {
    const { onPick, rerender, ui } = show();
    const tap = screen.getByRole("button", { name: "Just spending" });
    fireEvent.click(tap);
    // Before the parent has re-rendered as pending, and after: only the first went.
    fireEvent.click(tap);
    rerender(ui({ pending: true }));
    fireEvent.click(screen.getByRole("button", { name: "From savings" }));
    expect(onPick).toHaveBeenCalledTimes(1);
    expect((screen.getByRole("button", { name: "From savings" }) as HTMLButtonElement).disabled).toBe(true);
    // Once the write is over, the picker takes a tap again.
    rerender(ui({ pending: false }));
    await act(() => new Promise((r) => setTimeout(r, 300)));
    fireEvent.click(screen.getByRole("button", { name: "From savings" }));
    expect(onPick).toHaveBeenCalledTimes(2);
  });

  test("a bank row offers no From savings and no Split, and Just spending shows the category chips", () => {
    const onPick = mock<(pot: PotChoice, write: PickWrite | null) => void>(() => {});
    const { container } = render(
      <Picker
        payee="Swiggy"
        amount={30_000}
        on="2026-12-08"
        guess="myself"
        pots={pickers.bank_swiggy}
        category={{ current: "food", suggested: null }}
        pending={false}
        onPick={onPick}
      />,
    );
    expect(labels(container).slice(0, 3)).toEqual(["Just spending", "A date", "Saved or invested"]);
    expect(screen.getByRole("button", { name: "Just spending" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Groceries" }));
    expect(said(onPick)).toEqual({ pot: "myself", write: { route: "update", body: { txn_id: "s", category: "groceries" } } });
  });

  test("every pot is at least 44 px tall", () => {
    show();
    for (const b of screen.getAllByRole("button")) expect(b.className).toContain("min-h-11");
  });
});
