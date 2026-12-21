// The Dates code, loaded once: by the route when it is opened, or ahead of time when the app is
// idle after its first paint or a finger or pointer reaches Us (item 8).
export const loadDates = () => import("./DatesApp");

let started = false;
export function preloadDates(): void {
  if (started) return;
  started = true;
  void loadDates().catch(() => {
    started = false;
  });
}
