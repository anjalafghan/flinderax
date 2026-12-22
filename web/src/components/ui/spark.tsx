/**
 * A small line of figures over time, oldest first: the shape only, its first and last figures named in
 * words. Nothing under three readings: two dots are not a trend.
 */
export function Spark({ values, label }: { values: number[]; label: string }) {
  if (values.length < 3) return null;
  const [w, h, pad] = [320, 56, 4];
  const lo = Math.min(...values);
  const span = Math.max(...values) - lo || 1;
  const points = values.map((v, i) => `${(pad + (i / (values.length - 1)) * (w - 2 * pad)).toFixed(1)},${(h - pad - ((v - lo) / span) * (h - 2 * pad)).toFixed(1)}`);
  const [cx, cy] = points[points.length - 1]!.split(",");
  return (
    <svg role="img" aria-label={label} viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" className="h-14 w-full">
      <polyline points={points.join(" ")} fill="none" strokeWidth={2} strokeLinejoin="round" vectorEffect="non-scaling-stroke" className="stroke-accent-red" />
      <circle cx={cx} cy={cy} r={3} className="fill-accent-red" />
    </svg>
  );
}
