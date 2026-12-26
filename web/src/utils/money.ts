// Money on the wire is integer paise (`*_paise`). The web only shows it (`inr` in `money/format.ts`): what the
// user types goes to the server as typed, and the server alone turns rupees into paise
// (`validate::paise_from_text`).

const rupeesFixed = new Intl.NumberFormat("en-IN", {
  style: "currency",
  currency: "INR",
});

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

/** 2500 -> "25%", 2250 -> "22.5%". */
export function formatPercent(bps: number): string {
  return `${bps / 100}%`;
}
