import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { fakeApi, restoreFetch } from "@/test/fakeApi";
import { renderPage } from "@/test/page";
import { UnreadAsk } from "./UnreadTexts";

afterEach(() => {
  cleanup();
  restoreFetch();
});

test("a text joy couldn't read, with its day; Dismiss posts it once with a key", async () => {
  const posts = fakeApi({});
  renderPage(<UnreadAsk item={{ alert_id: "a2", text: "Payment of INR 99 to NETFLIX", source: "email", received_at: "2026-12-10T06:00:00Z" }} />);
  expect(screen.getByText("Joy couldn't read this text from 10 Dec")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Dismiss: Payment of INR 99 to NETFLIX" }));
  await waitFor(() => expect(posts.length).toBe(1));
  expect(posts[0]).toMatchObject({ url: "/api/ingest/unrecognized/dismiss", body: { alert_id: "a2" } });
  expect(posts[0]!.key).toBeTruthy();
});
