import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import type { HeldPart } from "@/services/generated";
import { HeldSheet } from "./HeldSheet";
import { plan } from "./pots/testData";

afterEach(cleanup);

const open = (kind: HeldPart["kind"]) =>
  render(
    <MemoryRouter>
      <HeldSheet plan={plan} part={{ kind, paise: 100_000, ref_id: null } as HeldPart} onClose={() => {}} />
    </MemoryRouter>,
  );

describe("HeldSheet links (Minor 7)", () => {
  test.each([
    ["allowance", "See Myself on Today", "/"],
    ["goals", "Open Goals", "/money/goals"],
    ["savings", "Open the savings account", "/money#account-kotak"],
    ["tapped", "Open the savings account", "/money#account-kotak"],
    ["cards", "Open Cards", "/money/cards"],
  ] as const)("%s links to its details", (kind, label, href) => {
    open(kind);
    expect(screen.getByRole("link", { name: label }).getAttribute("href")).toBe(href);
  });
});
