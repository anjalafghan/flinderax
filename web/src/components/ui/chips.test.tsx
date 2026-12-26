import { describe, expect, it } from "bun:test";
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";

import { ChipGroup } from "@/components/ui/chips";

function Chips() {
  const [v, setV] = useState("bills");
  return (
    <ChipGroup
      label="Category"
      value={v}
      onChange={setV}
      options={[
        { value: "bills", label: "bills" },
        { value: "gym", label: "gym" },
        { value: "house", label: "house" },
      ]}
    />
  );
}

describe("ChipGroup", () => {
  it("marks one pill checked and changes on tap", () => {
    render(<Chips />);
    expect(
      screen.getByRole("radio", { name: "bills" }).getAttribute("aria-checked"),
    ).toBe("true");
    fireEvent.click(screen.getByRole("radio", { name: "gym" }));
    expect(
      screen.getByRole("radio", { name: "gym" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect(
      screen.getByRole("radio", { name: "bills" }).getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("moves with the arrow keys and wraps around", () => {
    render(<Chips />);
    fireEvent.keyDown(screen.getByRole("radio", { name: "bills" }), {
      key: "ArrowLeft",
    });
    expect(
      screen.getByRole("radio", { name: "house" }).getAttribute("aria-checked"),
    ).toBe("true");
  });
});
