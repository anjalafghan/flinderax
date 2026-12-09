/**
 * A number shown as it is formatted everywhere else. (It used to roll into place; the design system
 * has no number animation, so `value` and `format` are kept only so callers need not change.)
 */
export function RollingNumber({
  text,
  className,
}: {
  value: number;
  text: string;
  format?: (n: number) => string;
  className?: string;
}) {
  return <span className={className}>{text}</span>;
}

const inr = (digits: number) =>
  new Intl.NumberFormat("en-IN", {
    style: "currency",
    currency: "INR",
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });

/** Rupees from paise; reads like formatINR (paise only when the amount has them). */
export function RollingRupees({ paise, className, prefix = "" }: { paise: number; className?: string; prefix?: string }) {
  const digits = paise % 100 === 0 ? 0 : 2;
  return <span className={className}>{prefix + inr(digits).format(paise / 100)}</span>;
}
