import { NumberTicker } from "@/components/magicui/number-ticker";
import { cn } from "@/utils/cn";

/**
 * A number that rolls up into place once (Magic UI's NumberTicker). Screen readers and tests read
 * `text`, the value formatted as everywhere else; the rolling copy is hidden from them. Zero and
 * negative values don't roll.
 */
export function RollingNumber({
  value,
  text,
  format,
  className,
}: {
  value: number;
  text: string;
  format: (n: number) => string;
  className?: string;
}) {
  if (value <= 0) return <span className={className}>{text}</span>;
  return (
    <span className={cn("inline-block", className)}>
      <span className="sr-only">{text}</span>
      <NumberTicker aria-hidden value={value} format={format} />
    </span>
  );
}

const inr = (digits: number) =>
  new Intl.NumberFormat("en-IN", {
    style: "currency",
    currency: "INR",
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });

/** Rupees from paise, rolling; reads like formatINR (paise only when the amount has them). */
export function RollingRupees({ paise, className, prefix = "" }: { paise: number; className?: string; prefix?: string }) {
  const digits = paise % 100 === 0 ? 0 : 2;
  const f = inr(digits);
  const rupees = paise / 100;
  return (
    <RollingNumber
      value={rupees}
      text={prefix + f.format(rupees)}
      format={(n) => prefix + f.format(digits ? n : Math.round(n))}
      className={className}
    />
  );
}
