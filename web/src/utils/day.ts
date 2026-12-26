// Today as "YYYY-MM-DD", the shape every date field and route takes.

/** Today in India: the server's day (it runs at +05:30), whatever this device's clock says. */
export const todayIst = (): string => new Date(Date.now() + 5.5 * 3600_000).toISOString().slice(0, 10);

/** The day on this device's own clock (a reading typed in now, a date input's upper bound). */
export function localDay(d: Date = new Date()): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
