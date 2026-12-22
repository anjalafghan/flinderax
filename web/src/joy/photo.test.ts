import { describe, expect, test } from "bun:test";
import { printOf, thumbOf } from "./photo";

describe("thumbOf", () => {
  test("asks for the small copy of a signed date photo", () => {
    expect(thumbOf("/api/public/dates/history/3/photos/9?exp=1&sig=ab")).toBe(
      "/api/public/dates/history/3/photos/9?exp=1&sig=ab&thumb=1",
    );
  });
  test("a small copy's small copy is itself", () => {
    const small = thumbOf("/api/public/dates/history/3/photos/9?exp=1&sig=ab");
    expect(thumbOf(small)).toBe(small);
    // One size becomes the other, never both at once.
    expect(printOf(small)).toBe("/api/public/dates/history/3/photos/9?exp=1&sig=ab&thumb=2");
    expect(thumbOf(printOf(small))).toBe(small);
  });
  test("leaves other pictures alone", () => {
    expect(thumbOf("/api/public/dates/regulars/photo/4?exp=1&sig=ab")).toBe(
      "/api/public/dates/regulars/photo/4?exp=1&sig=ab",
    );
    expect(thumbOf("")).toBe("");
    expect(printOf("/api/public/dates/regulars/photo/4?exp=1")).toBe("/api/public/dates/regulars/photo/4?exp=1");
  });
});
