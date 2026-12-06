/**
 * Smoke tests for every page that has no test of its own: each must render while its data is still
 * loading and must not crash when every request fails. A page that gets real tests of its own can
 * leave this list. Data-backed checks for the card pages are at the bottom.
 */
import { afterEach, describe, expect, test } from "bun:test";
import { act, cleanup, screen } from "@testing-library/react";
import type { ComponentType } from "react";

import { AuthProvider } from "@/context/AuthProvider";
import { mockApi, renderPage } from "@/test/page";

import AccountPage from "./AccountPage";
import AuthPage from "./AuthPage";
import CardsPage from "./CardsPage";
import CheckInPage from "./CheckInPage";
import CreateCardPage from "./CreateCardPage";
import DashboardPage from "./DashboardPage";
import PersonPage from "./PersonPage";
import SortPayeesPage from "./SortPayeesPage";
import SpendingPage from "./SpendingPage";
import WeddingPage from "./WeddingPage";
import WeekPage from "./WeekPage";
import WorkingPage from "./WorkingPage";
import MoneyYearPage from "./YearPage";
import EnvelopePage from "@/joy/pages/EnvelopePage";
import KeptPage from "@/joy/pages/KeptPage";
import MiddlePage from "@/joy/pages/MiddlePage";
import MonthPage from "@/joy/pages/MonthPage";
import MuseumPage from "@/joy/pages/MuseumPage";
import RegularPage from "@/joy/pages/RegularPage";
import RegularsPage from "@/joy/pages/RegularsPage";
import DatesSettings from "@/joy/pages/SettingsPage";
import SlipFormPage from "@/joy/pages/SlipFormPage";
import SlipsPage from "@/joy/pages/SlipsPage";
import DatesYearPage from "@/joy/pages/YearPage";

type Case = { name: string; Page: ComponentType; path?: string; route?: string };

/** Pages that read the signed-in user. */
const withAuth = (Page: ComponentType): ComponentType =>
  function Authed() {
    return (
      <AuthProvider>
        <Page />
      </AuthProvider>
    );
  };

const PAGES: Case[] = [
  { name: "Account", Page: withAuth(AccountPage) },
  { name: "Auth", Page: withAuth(AuthPage) },
  { name: "Cards", Page: CardsPage },
  { name: "Check-in", Page: CheckInPage },
  { name: "Create card", Page: CreateCardPage },
  { name: "Dashboard", Page: DashboardPage },
  { name: "Person", Page: PersonPage, path: "/people/p1", route: "/people/:id" },
  { name: "Sort payees", Page: SortPayeesPage },
  { name: "Spending", Page: SpendingPage },
  { name: "Wedding", Page: WeddingPage, path: "/wedding/g1", route: "/wedding/:goalId" },
  { name: "Week", Page: WeekPage },
  { name: "Working", Page: WorkingPage },
  { name: "Money year", Page: MoneyYearPage },
  { name: "Envelope", Page: EnvelopePage, path: "/joy/e/tok", route: "/joy/e/:token" },
  { name: "Kept", Page: KeptPage },
  { name: "Middle", Page: MiddlePage },
  { name: "Month", Page: MonthPage, path: "/joy/year/2026/11", route: "/joy/year/:y/:m" },
  { name: "Museum", Page: MuseumPage },
  { name: "Regular", Page: RegularPage, path: "/joy/regulars/1", route: "/joy/regulars/:id" },
  { name: "Regulars", Page: RegularsPage },
  { name: "Dates settings", Page: DatesSettings },
  { name: "Slip form (new)", Page: SlipFormPage, path: "/joy/slips/new", route: "/joy/slips/new" },
  { name: "Slip form (edit)", Page: SlipFormPage, path: "/joy/slips/3", route: "/joy/slips/:id" },
  { name: "Slips", Page: SlipsPage },
  { name: "Dates year", Page: DatesYearPage, path: "/joy/year/2026", route: "/joy/year/:y" },
];

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

/** Every request answers with `answer()`, whatever the path. */
function everyRequest(answer: () => Promise<Response>) {
  globalThis.fetch = (() => answer()) as unknown as typeof fetch;
}

/** Lets answers arrive and the page re-render, inside act so React applies the updates before we look. */
const settle = () => act(() => new Promise<void>((r) => setTimeout(r, 30)));

describe("every page without its own test", () => {
  for (const { name, Page, path, route } of PAGES) {
    test(`${name}: renders while loading`, async () => {
      everyRequest(() => new Promise<Response>(() => {}));
      const { container } = renderPage(<Page />, { path, route });
      await settle();
      expect(container.innerHTML.length).toBeGreaterThan(0);
    });

    test(`${name}: survives every request failing`, async () => {
      everyRequest(async () => new Response(JSON.stringify({ code: "internal", message: "Internal server error" }), { status: 500 }));
      const { container } = renderPage(<Page />, { path, route });
      await settle();
      expect(container.innerHTML.length).toBeGreaterThan(0);
    });
  }
});

const card = {
  card_id: "c1",
  card_name: "Everyday",
  card_bank: "HDFC",
  card_primary_color: 0x14285a,
  card_secondary_color: 0x3c5aa0,
  last_4_digits: "4321",
  last_total_due_paise: 1_250_050,
  last_delta_paise: 50_000,
};

describe("card totals are integer paise", () => {
  test("Cards sums the paise totals", async () => {
    mockApi({
      "/api/card/get_all_cards": {
        cards: [card, { ...card, card_id: "c2", last_total_due_paise: 49_950 }],
      },
    });
    renderPage(<CardsPage />);
    // ₹12,500.50 + ₹499.50 = ₹13,000.00
    expect(await screen.findByText("₹13,000.00")).toBeTruthy();
  });
});
