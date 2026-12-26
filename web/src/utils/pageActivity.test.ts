import { afterEach, expect, test } from "bun:test";

import { trackPageActivity } from "./pageActivity";

afterEach(() => {
  Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
  document.documentElement.removeAttribute("data-page-hidden");
});

const set = (state: "visible" | "hidden") => {
  Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
};

test("marks <html> while the page is hidden and clears it on return", () => {
  const stop = trackPageActivity();
  expect(document.documentElement.hasAttribute("data-page-hidden")).toBe(false);
  set("hidden");
  expect(document.documentElement.hasAttribute("data-page-hidden")).toBe(true);
  set("visible");
  expect(document.documentElement.hasAttribute("data-page-hidden")).toBe(false);
  stop();
  set("hidden");
  expect(document.documentElement.hasAttribute("data-page-hidden")).toBe(false);
});
