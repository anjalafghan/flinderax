import { describe, expect, spyOn, test } from "bun:test";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import { useLocation } from "react-router-dom";

import { failWith, mockApi, renderPage } from "@/test/page";
import KeptPage from "./KeptPage";

const view = {
  currency: "₹",
  kept: 0,
  months: [],
  skipped: [{ title: "Slip A", day_label: "4 Nov" }],
  budget: { budget: "" },
};

function Where() {
  return <output data-testid="hash">{useLocation().hash}</output>;
}

const open = (path = "/joy/kept") => renderPage(<><KeptPage /><Where /></>, { path });

describe("KeptPage", () => {
  test("landing on #add clears the hash, so the same link works again", async () => {
    mockApi({ "/api/dates/kept": view, "/api/dates/custom": [] });
    open("/joy/kept#add");
    await waitFor(() => expect(screen.getByTestId("hash").textContent).toBe(""));
  });

  test("clearing the put-back list asks first and says when it fails", async () => {
    const api = mockApi({ "/api/dates/kept": view, "/api/dates/custom": [], "/api/dates/putbacks/clear": failWith(500, { message: "No luck" }) });
    const confirm = spyOn(window, "confirm").mockImplementation(() => false);
    open();
    const button = await screen.findByRole("button", { name: "Reset: clear this list" });
    fireEvent.click(button);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).toBeNull();
    confirm.mockImplementation(() => true);
    fireEvent.click(button);
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(api.requested.some((p) => p.includes("putbacks") || p.includes("clear"))).toBe(true);
    confirm.mockRestore();
  });
});
