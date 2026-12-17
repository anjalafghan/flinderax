import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import { failWith, mockApi, renderPage } from "@/test/page";
import { Account } from "./Account";

const realCreate = URL.createObjectURL;
const realRevoke = URL.revokeObjectURL;
afterEach(() => {
  cleanup();
  URL.createObjectURL = realCreate;
  URL.revokeObjectURL = realRevoke;
});

describe("Account", () => {
  test("says who is signed in", async () => {
    mockApi({ "/api/me": { user_id: "u1", user_name: "Asha", user_role: "user" } });
    renderPage(<Account />);
    expect(await screen.findByText("Signed in as Asha")).toBeTruthy();
  });

  test("Download my data fetches the export and saves it as a JSON file", async () => {
    mockApi({ "/api/me": { user_id: "u1", user_name: "Asha", user_role: "user" }, "/api/export": { version: 1, accounts: [] } });
    const blobs: Blob[] = [];
    URL.createObjectURL = ((b: Blob) => (blobs.push(b), "blob:x")) as typeof URL.createObjectURL;
    URL.revokeObjectURL = (() => {}) as typeof URL.revokeObjectURL;
    renderPage(<Account />);
    fireEvent.click(await screen.findByRole("button", { name: "Download my data" }));
    await waitFor(() => expect(blobs.length).toBe(1));
    expect(JSON.parse(await blobs[0]!.text())).toEqual({ version: 1, accounts: [] });
    expect(blobs[0]!.type).toBe("application/json");
  });

  test("a refused export shows why", async () => {
    mockApi({ "/api/export": failWith(500, { message: "Try again" }) });
    renderPage(<Account />);
    fireEvent.click(await screen.findByRole("button", { name: "Download my data" }));
    expect((await screen.findByRole("alert")).textContent).toBeTruthy();
  });
});
