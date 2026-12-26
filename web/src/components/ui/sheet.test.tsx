import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";

import { Sheet } from "@/components/ui/sheet";

afterEach(cleanup);

function Opener() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open it
      </button>
      {open && (
        <Sheet title="A sheet" onClose={() => setOpen(false)}>
          <input aria-label="First" />
          <button type="button">Last</button>
        </Sheet>
      )}
    </>
  );
}

describe("Sheet", () => {
  // M3: Tab stays inside the sheet, and closing it gives the focus back to what opened it.
  test("Tab wraps inside the sheet", () => {
    render(<Opener />);
    fireEvent.click(screen.getByRole("button", { name: "Open it" }));
    const close = screen.getByRole("button", { name: "Close" });
    const last = screen.getByRole("button", { name: "Last" });
    last.focus();
    fireEvent.keyDown(last, { key: "Tab" });
    expect(document.activeElement).toBe(close);
    close.focus();
    fireEvent.keyDown(close, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(last);
  });

  test("closing gives the focus back to the button that opened it", () => {
    render(<Opener />);
    const opener = screen.getByRole("button", { name: "Open it" });
    opener.focus();
    fireEvent.click(opener);
    expect(document.activeElement).not.toBe(opener);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
  });
});

test("a discard question keeps the draft mounted and protects Back, Escape and outside taps", () => {
  let left = "";
  render(<Sheet title="Write" dirty onBack={() => left = "back"} onClose={() => left = "close"}>
    <input defaultValue="In progress" />
  </Sheet>);
  const back = screen.getByRole("button", { name: "Back" });
  expect(back.className).toContain("h-11");
  for (const action of [
    () => fireEvent.keyDown(window, { key: "Escape" }),
    () => fireEvent.click(screen.getByRole("dialog").parentElement!),
    () => fireEvent.click(screen.getByRole("button", { name: "Back" })),
    () => fireEvent(window, new PopStateEvent("popstate")),
  ]) {
    action();
    expect(screen.getByText("Leave without saving?")).toBeTruthy();
    expect(left).toBe("");
    fireEvent.click(screen.getByText("Keep writing"));
    expect(screen.getByDisplayValue("In progress")).toBeTruthy();
  }
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  fireEvent.click(screen.getByText("Leave"));
  expect(left).toBe("back");
});

test("phone Back closes a clean sheet on the same page", () => {
  render(<Opener />);
  const address = window.location.href;
  fireEvent.click(screen.getByText("Open it"));
  fireEvent(window, new PopStateEvent("popstate"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(window.location.href).toBe(address);
});

test("a pull down on the top edge closes the sheet; a short one, or one over typed text, does not", () => {
  render(<Opener />);
  fireEvent.click(screen.getByText("Open it"));
  const pull = (to: number) => {
    const edge = screen.getByRole("heading").parentElement!;
    const touch = { pointerType: "touch", pointerId: 1, bubbles: true };
    for (const [type, y] of [["pointerdown", 100], ["pointermove", 100 + to], ["pointerup", 100 + to]] as const)
      fireEvent(edge, new PointerEvent(type, { ...touch, clientY: y }));
  };
  pull(40);
  expect(screen.getByRole("dialog", { name: "A sheet" })).toBeTruthy();
  fireEvent.change(screen.getByLabelText("First"), { target: { value: "Tea" } });
  pull(200);
  fireEvent.click(screen.getByText("Keep writing"));
  expect(screen.getByDisplayValue("Tea")).toBeTruthy();
  pull(200);
  fireEvent.click(screen.getByText("Leave"));
  expect(screen.queryByRole("dialog")).toBeNull();
});
