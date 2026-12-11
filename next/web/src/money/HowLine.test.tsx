import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render } from "@testing-library/react";

import type { How } from "@/services/generated";
import { howText } from "./format";
import { HowLine } from "./HowLine";

afterEach(cleanup);

/** The owner's Personal line, as the engine builds it (S2-R1: every term it uses). */
const owner: How = {
  terms: [
    { label: "Wants", paise: 2_846_000 },
    { label: "Dates", paise: -1_600_000 },
    { label: "Want goals", paise: -506_400 },
    { label: "Wants paid as fixed payments", paise: -199_900 },
  ],
  result_paise: 539_700,
  result_label: "Personal",
};

describe("HowLine", () => {
  test("renders the terms as the engine's own sum", () => {
    const want =
      "₹28,460 Wants − ₹16,000 Dates − ₹5,064 Want goals − ₹1,999 Wants paid as fixed payments = ₹5,397 Personal";
    expect(howText(owner)).toBe(want);
    const { container } = render(<HowLine how={owner} />);
    expect(container.textContent).toBe(want);
  });

  test("a plus term and paise are written exactly", () => {
    const how: How = {
      terms: [
        { label: "Balance", paise: -5_000 },
        { label: "Refund", paise: 150 },
      ],
      result_paise: -4_850,
      result_label: "Free",
    };
    expect(howText(how)).toBe("-₹50 Balance + ₹1.50 Refund = -₹48.50 Free");
  });
});
