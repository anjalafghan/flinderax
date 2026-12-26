// A payee's name as people write it. The bank's own words stay what rows are matched and filed by;
// this only changes what is read.

/** Written as they are, whatever the length: names people know in capitals. */
const KEEP = new Set(["CRED", "IRCTC", "ATM", "EMI", "UPI", "SIP", "NACH", "LIC", "PVR", "INOX", "KFC", "IKEA"]);
const SMALL: Record<string, string> = { LTD: "Ltd", PVT: "Pvt", MR: "Mr", MRS: "Mrs", MS: "Ms", DR: "Dr", ST: "St" };

function word(w: string): string {
  const bare = w.replace(/[^A-Za-z]/g, "");
  if (SMALL[bare]) return w.replace(bare, SMALL[bare]);
  // "HDFC", "DTPL": no vowel, so initials.
  if (KEEP.has(bare) || (bare.length <= 5 && !/[AEIOUY]/.test(bare))) return w;
  return w.toLowerCase().replace(/[a-z]/, (c) => c.toUpperCase());
}

/**
 * "UPI/RAHUL DEVIDAS G/648616041441/PAID VIA CRED" is "Rahul Devidas G"; "ETERNAL LIMITED" is
 * "Eternal Limited". A name already in mixed case is left as it is.
 */
export function payeeName(raw: string): string {
  const text = raw.trim().replace(/\s+/g, " ");
  const upi = /^UPI[/-]([^/]+)\//i.exec(text)?.[1]?.trim();
  const name = upi || text;
  return /[a-z]/.test(name) || !/[A-Z]{2}/.test(name) ? name : name.split(" ").map(word).join(" ");
}
