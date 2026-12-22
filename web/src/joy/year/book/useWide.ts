import { useSyncExternalStore } from "react";

const QUERY = "(min-width: 1000px)";
const list = () => (typeof matchMedia === "function" ? matchMedia(QUERY) : null);
const subscribe = (run: () => void) => {
  const m = list();
  m?.addEventListener?.("change", run);
  return () => m?.removeEventListener?.("change", run);
};

/** True where the book lies open on two pages (the same width as year.css); a phone gets a flip pad, one page at a time. */
export const useWide = () => useSyncExternalStore(subscribe, () => list()?.matches ?? false, () => false);
