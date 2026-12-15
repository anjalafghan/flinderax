import { afterEach, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";

import { renderPage } from "@/test/page";
import { Bills } from "./Bills";

afterEach(cleanup);

test("bills show the engine's figures only: no total the server didn't give", () => {
  const { container } = renderPage(
    <Bills
      upcoming={[
        { date: "2027-01-01", label: "Rent", amount_paise: 2_200_000, kind: "monthly" },
        { date: "2027-01-12", label: "Insurance", amount_paise: 1_149_600, kind: "yearly" },
      ]}
    />,
  );
  expect(screen.getByText("₹22,000")).toBeTruthy();
  expect(container.textContent).not.toContain("₹33,496");
});
