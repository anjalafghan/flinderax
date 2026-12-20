import { inr } from "../format";

export function Progress({ name, amount, total, verb = "used" }: { name: string; amount: number; total: number; verb?: string }) {
  if (!Number.isSafeInteger(total) || !Number.isSafeInteger(amount) || total <= 0 || amount < 0) return null;
  const percent = (amount / total) * 100;
  const value = Math.min(amount, total);
  const text =
    percent > 0 && percent < 1
      ? "<1%"
      : percent > 100 && percent < 101
      ? ">100%"
      : percent < 100
      ? Math.min(99, Math.round(percent)) + "%"
      : Math.round(percent) + "%";
  return (
    <span className="pot-progress">
      <span
        role="progressbar"
        aria-label={name + " " + verb}
        aria-valuenow={value}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuetext={inr(amount) + " of " + inr(total) + " " + verb}
      >
        <span style={{ width: Math.min(percent, 100) + "%" }} />
      </span>
      <span>
        {inr(amount)} of {inr(total)} {verb} · {text}
      </span>
    </span>
  );
}
