// Money on the wire is integer paise (`*_paise`). The web only shows it (`formatINR`): what the
// user types goes to the server as typed, and the server alone turns rupees into paise
// (`validate::paise_from_text`).

const fmt = (digits: number) =>
  new Intl.NumberFormat("en-IN", {
    style: "currency",
    currency: "INR",
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
const whole = fmt(0);
const rupeesFixed = new Intl.NumberFormat("en-IN", {
  style: "currency",
  currency: "INR",
});
const withPaise = fmt(2);

/** 1234500 -> "₹12,345", 150 -> "₹1.50" (paise shown only when non-zero). */
export function formatINR(paise: number): string {
  return (paise % 100 === 0 ? whole : withPaise).format(paise / 100);
}

/** Whole rupees: 150050 -> "₹1,501"; readings, not ledgers, so paise are dropped. */
export function formatWholeINR(paise: number): string {
  return formatINR(Math.round(paise / 100) * 100);
}

/** Paise with two decimals always (card balances): 123400 -> "₹1,234.00". */
export function formatPaiseFixed(paise: number): string {
  return rupeesFixed.format(paise / 100);
}

/** 123450 -> "1234.5", for pre-filling an input. */
export function paiseToInput(paise: number): string {
  const sign = paise < 0 ? "-" : "";
  const abs = Math.abs(paise);
  const rupeesPart = Math.floor(abs / 100);
  const frac = abs % 100;
  return frac === 0
    ? `${sign}${rupeesPart}`
    : `${sign}${rupeesPart}.${String(frac).padStart(2, "0").replace(/0$/, "")}`;
}

export interface CompactINROptions {
  /** The sign put before a negative amount: "-" by default; charts use "−" (U+2212). */
  minus?: string;
  /** Thousands as whole numbers ("₹12k", not "₹12.3k"). Lakhs and crores keep one decimal. */
  wholeThousands?: boolean;
}

/**
 * 4_520_000 -> "₹45.2k", 12_345_600 -> "₹1.2L", 150_000_000 -> "₹15L", for chart axes.
 * With `{ minus: "−", wholeThousands: true }`: 1_234_500 -> "₹12k", -1_234_500 -> "−₹12k".
 */
export function formatCompactINR(
  paise: number,
  { minus = "-", wholeThousands = false }: CompactINROptions = {},
): string {
  const sign = paise < 0 ? minus : "";
  const r = Math.abs(paise) / 100;
  const trim = (n: number) => String(Math.round(n * 10) / 10);
  if (r >= 10_000_000) return `${sign}₹${trim(r / 10_000_000)}Cr`;
  if (r >= 100_000) return `${sign}₹${trim(r / 100_000)}L`;
  if (r >= 1_000)
    return `${sign}₹${wholeThousands ? Math.round(r / 1_000) : trim(r / 1_000)}k`;
  return `${sign}₹${Math.round(r)}`;
}

/** 2500 -> "25%", 2250 -> "22.5%". */
export function formatPercent(bps: number): string {
  return `${bps / 100}%`;
}
