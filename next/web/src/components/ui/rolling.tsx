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
