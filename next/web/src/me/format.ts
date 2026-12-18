// Words for when something happened on Me ("last used 2 h ago").

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

/** "just now", "5 min ago", "3 h ago", "yesterday", "4 days ago", then "1 Nov" (or "1 Nov 2025"). */
export function ago(iso: string, now: number): string {
  const at = Date.parse(iso);
  const gap = Math.max(0, now - at);
  if (gap < MIN) return "just now";
  if (gap < HOUR) return `${Math.floor(gap / MIN)} min ago`;
  if (gap < DAY) return `${Math.floor(gap / HOUR)} h ago`;
  if (gap < 2 * DAY) return "yesterday";
  if (gap < 7 * DAY) return `${Math.floor(gap / DAY)} days ago`;
  const d = new Date(at);
  const day = `${d.getDate()} ${MONTHS[d.getMonth()]}`;
  return d.getFullYear() === new Date(now).getFullYear() ? day : `${day} ${d.getFullYear()}`;
}

/** "2026-12-13" as "13 Dec 2026". */
export function longDay(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return `${d} ${MONTHS[(m ?? 1) - 1]} ${y}`;
}
