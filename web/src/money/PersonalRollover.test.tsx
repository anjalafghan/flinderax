import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderPage } from "@/test/page";
import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { PersonalRollover } from "./PersonalRollover";

afterEach(() => {
  cleanup();
  restoreFetch();
});

const path = "/api/money/rollover";
const offer = { month: "2027-02", prior_left_paise: 400001, backed_paise: 300001, kept_paise: null, saved_paise: null };

test("Myself submits a reviewed split with a key and leaves paise rounding to Rust", async () => {
  const posts = fakeApi({ [path]: offer });
  renderPage(<PersonalRollover />);
  fireEvent.click(await screen.findByRole("button", { name: "Split equally" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]!.body).toEqual({ expected: offer, keep: "half" });
  expect(posts[0]!.key).toBeTruthy();
});

test("unbacked leftovers have no spending or saving buttons", async () => {
  fakeApi({ [path]: { ...offer, backed_paise: 0 } });
  renderPage(<PersonalRollover />);
  expect(await screen.findByText(/Review pending transactions/)).toBeTruthy();
  expect(screen.queryByRole("button")).toBeNull();
});
