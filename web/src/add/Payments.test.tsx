import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import { mockApi, renderPage } from "@/test/page";
import { Payments } from "./Payments";

afterEach(cleanup);

const fixed = { commitment_id: "a", label: "Old club", amount_paise: 50_000, day_of_month: 5, category: "bills", active: true, frequency: "monthly", every_months: 1 };

describe("The + sheet's payments", () => {
  test("a fixed payment past its last month is marked Ended and listed last", async () => {
    mockApi({
      "/api/plan/commitment/list": [
        { ...fixed, end_month: "2020-01" },
        { ...fixed, commitment_id: "b", label: "Water", end_month: null },
      ],
      "/api/ingest/transactions": [],
    });
    renderPage(<Payments onEdit={() => {}} />);
    expect(await screen.findByRole("button", { name: /Old club · Ended/ })).toBeTruthy();
    const names = screen.getAllByRole("button").map((b) => b.textContent ?? "");
    expect(names.findIndex((n) => n.startsWith("Water"))).toBeLessThan(names.findIndex((n) => n.startsWith("Old club")));
  });
});
