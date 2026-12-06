import { afterEach, describe, expect, it, mock, spyOn } from "bun:test";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";

type ToastOptions = { action?: { label: string; onClick: () => void } };
const toasts: { text: string; options?: ToastOptions }[] = [];
mock.module("@/components/ui/toast", () => ({
  toast: {
    success: (text: string, options?: ToastOptions) =>
      toasts.push({ text, options }),
    error: () => {},
    info: () => {},
  },
}));

import { BillsPanel, DueSoonCard } from "@/components/feature/BillsPanel";
import { keys } from "@/hooks/usePlanner";
import { planApi } from "@/services/api";
import type { Bill, BillsResponse } from "@/services/types";
import { localIsoDate } from "@/utils/planner";

const inDays = (n: number) => {
  const d = new Date();
  d.setDate(d.getDate() + n);
  return localIsoDate(d);
};

const bill = (
  label: string,
  kind: Bill["kind"],
  commitment_id: string | null,
  date = inDays(10),
): Bill => ({
  date,
  label,
  amount_paise: 400_000,
  kind,
  account_id: null,
  covered_paise: 0,
  commitment_id,
});

function withData(data: BillsResponse) {
  const qc = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity, retry: false } },
  });
  qc.setQueryData([...keys.bills, 30], data);
  qc.setQueryData(keys.billSuggestions, []);
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <BillsPanel />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("BillsPanel", () => {
  afterEach(() => {
    cleanup();
    mock.restore();
  });

  it("offers Not this month only on a payment every few months, and puts it off", async () => {
    const putOff = spyOn(planApi, "putOff").mockResolvedValue({
      first_month: "2027-01",
      waiting_from: "2026-12",
    });
    const due = inDays(10);
    const month = new Date(`${due}T00:00:00Z`).toLocaleString("en-IN", {
      month: "long",
      timeZone: "UTC",
    });
    withData({
      bills: [
        bill("SIP", "monthly", "c-sip", due),
        bill("perfume", "periodic", "c-perfume", due),
      ],
      total_paise: 800_000,
      sinking_funds: [],
    });

    const buttons = screen.getAllByRole("button", { name: /^Not in / });
    expect(buttons).toHaveLength(1);
    expect(buttons[0]).toHaveTextContent(`Not in ${month}`);
    expect(buttons[0]).toHaveAccessibleName(
      `Not in ${month}: put perfume off a month`,
    );
    fireEvent.click(buttons[0]);
    await waitFor(() => expect(putOff).toHaveBeenCalledWith("c-perfume"));

    // The toast says where it went and offers Undo, which brings it back.
    const undo = spyOn(planApi, "undoPutOff").mockResolvedValue({
      first_month: "2026-12",
      waiting_from: null,
    });
    await waitFor(() =>
      expect(toasts.at(-1)?.text).toBe(
        "perfume moved to January. Nothing more is set aside until then.",
      ),
    );
    expect(toasts.at(-1)?.options?.action?.label).toBe("Undo");
    toasts.at(-1)?.options?.action?.onClick();
    expect(undo).toHaveBeenCalledWith("c-perfume");
  });
});

describe("DueSoonCard on its own", () => {
  const iso = (offset: number) => {
    const d = new Date();
    d.setDate(d.getDate() + offset);
    return localIsoDate(d);
  };

  function withData(data: BillsResponse) {
    const qc = new QueryClient();
    qc.setQueryData([...keys.bills, 30], data);
    return render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <DueSoonCard />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  }

  const bill = (offset: number, label: string) => ({
    date: iso(offset),
    label,
    amount_paise: 49_900,
    kind: "monthly" as const,
    account_id: null,
    covered_paise: 0,
    commitment_id: null,
  });

  describe("DueSoonCard", () => {
    it("lists the bills due within a week as a ledger with a total, and a link to all bills", () => {
      withData({
        bills: [
          bill(1, "Gym"),
          bill(2, "Phone"),
          bill(3, "Internet"),
          bill(4, "Rent"),
          bill(20, "Far away"),
        ],
        total_paise: 0,
        sinking_funds: [],
      });
      const card = screen.getByRole("region", { name: "Due soon" });
      expect(card).toHaveTextContent("Gym");
      expect(card).toHaveTextContent("Phone");
      expect(card).toHaveTextContent("Internet");
      expect(card).toHaveTextContent("Rent");
      expect(card).toHaveTextContent("Monthly · tomorrow");
      expect(card).toHaveTextContent("Total this week₹1,996");
      expect(card).not.toHaveTextContent("Far away");
      expect(screen.getByRole("link", { name: "All bills" })).toHaveAttribute(
        "href",
        "/plan#bills",
      );
    });

    it("hides itself when nothing is due within a week", () => {
      withData({ bills: [bill(15, "Later")], total_paise: 0, sinking_funds: [] });
      expect(screen.queryByRole("region", { name: "Due soon" })).toBeNull();
    });
  });
});
