import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderPage } from "@/test/page";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { SharedFunding } from "./SharedFunding";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const path = "/api/money/funding";
const waiting = { state: "waiting", month: "2027-02", amount_paise: 300000, available_paise: 590000, can_front: true };

test("a shared advance requires a second tap and sends the exact reviewed amount", async () => {
  const posts = fakeApi({ [path]: waiting });
  renderPage(<SharedFunding />);
  fireEvent.click(await screen.findByRole("button", { name: "Use my budget" }));
  expect(posts.length).toBe(0);
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(posts.length).toBe(0);
  fireEvent.click(screen.getByRole("button", { name: "Use my budget" }));
  fireEvent.click(screen.getByRole("button", { name: "Confirm using ₹3,000" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.body).toEqual({ expected: waiting, decision: "fronted" });
  expect(posts[0]!.key).toBeTruthy();
});

test("an unfunded advance cannot be selected", async () => {
  fakeApi({ [path]: { ...waiting, can_front: false } });
  renderPage(<SharedFunding />);
  expect(await screen.findByText(/You need ₹3,000/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Use my budget" })).toBeNull();
});

test("the received amount is quiet until Change, and a correction only updates the budget", async () => {
  const received = { ...waiting, state: "received", can_front: false };
  const posts = fakeApi({ [path]: received });
  renderPage(<SharedFunding />);
  expect(await screen.findByText("Dates · February 2027")).toBeTruthy();
  fireEvent.click(screen.getByText("Change"));
  expect(posts).toEqual([]);
  fireEvent.click(screen.getByText("Mark as waiting"));
  await waitFor(() => expect(posts[0]?.body).toEqual({ expected: received, decision: "waiting" }));
});
