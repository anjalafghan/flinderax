import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { renderPage } from "@/test/page";
import { fakeFetch } from "@/money/wants/testData";
import { AccountsSection } from "./AccountsSection";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const hdfc = { account_id: "hdfc", name: "HDFC", role: "spending", kind: "bank", balance_paise: 1_000_000, last_4_digits: "1111", text_names: null, default_category: null };
const rwallet = {
  account_id: "rw",
  name: "RWallet",
  role: "other",
  kind: "wallet",
  balance_paise: 22_188,
  last_4_digits: null,
  text_names: "RWallet, IRCTC eWallet",
  default_category: "office_travel",
};

function serve(accounts: unknown[] = [hdfc, rwallet]) {
  const f = fakeFetch({ "/api/accounts": accounts }, () => ({ status: true, account_id: "new" }));
  globalThis.fetch = f.fetch;
  return f.posts;
}

describe("AccountsSection", () => {
  test("a wallet is listed with the names its texts call it and its category", async () => {
    serve();
    renderPage(<AccountsSection />);
    const row = await screen.findByRole("listitem", { name: "RWallet" });
    expect(within(row).getByText("Wallet, texts call it RWallet, IRCTC eWallet, payments are Office travel")).toBeTruthy();
    expect(within(row).getByText("₹221.88")).toBeTruthy();
  });

  test("a new wallet is created with its text names and default category", async () => {
    const posts = serve([hdfc]);
    renderPage(<AccountsSection />);
    const form = await screen.findByRole("form", { name: "Add account" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "RWallet" } });
    fireEvent.change(within(form).getByLabelText("Kind"), { target: { value: "wallet" } });
    fireEvent.change(within(form).getByLabelText("Its texts call it"), { target: { value: "RWallet, IRCTC eWallet" } });
    fireEvent.change(within(form).getByLabelText("Its payments are"), { target: { value: "office_travel" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add account" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/account/create");
    expect(posts[0]!.key).toBeTruthy();
    expect(posts[0]!.body).toEqual({ name: "RWallet", kind: "wallet", role: "other", text_names: "RWallet, IRCTC eWallet", default_category: "office_travel" });
  });

  test("a bank account is created with its role and last digits", async () => {
    const posts = serve([]);
    renderPage(<AccountsSection />);
    const form = await screen.findByRole("form", { name: "Add account" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Kotak" } });
    fireEvent.change(within(form).getByLabelText("Used as"), { target: { value: "reserve" } });
    fireEvent.change(within(form).getByLabelText("Last digits"), { target: { value: "2222" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add account" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ name: "Kotak", kind: "bank", role: "reserve", last_4_digits: "2222" });
  });

  test("a new bank account is neither spending nor reserve until chosen", async () => {
    const posts = serve([hdfc]);
    renderPage(<AccountsSection />);
    const form = await screen.findByRole("form", { name: "Add account" });
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "SBI" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add account" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ name: "SBI", kind: "bank", role: "other" });
  });

  test("a wallet's names and category can be changed", async () => {
    const posts = serve();
    renderPage(<AccountsSection />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit RWallet" }));
    const form = screen.getByRole("form", { name: "Edit RWallet" });
    fireEvent.change(within(form).getByLabelText("Its texts call it"), { target: { value: "RWallet" } });
    fireEvent.change(within(form).getByLabelText("Its payments are"), { target: { value: "" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/account/update", body: { account_id: "rw", text_names: "RWallet", default_category: null } });
  });
});
