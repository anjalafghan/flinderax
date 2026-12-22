import { afterEach, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import type { Plan } from "@/services/generated";
import { KeptMoney } from "./KeptMoney";
import { plan } from "./testData";

afterEach(cleanup);

test("Goals progress counts the cash backing each goal, never its allocation", () => {
  const target_paise = 10_000_000;
  const p = {
    ...plan,
    budget: { goals: [{ target_paise, saved_paise: 2_384_444 }] },
    funding: { accounts: [], goals: [{ target_paise, funded_paise: 41_716, allocated_paise: 2_384_444 }] },
  } as unknown as Plan;
  render(<MemoryRouter><KeptMoney plan={p} /></MemoryRouter>);
  const bar = screen.getByRole("progressbar", { name: "Goals funded" });
  expect(bar.getAttribute("aria-valuenow")).toBe("41716");
  expect(screen.getByText("₹99,582.84 to go")).toBeTruthy();
});
