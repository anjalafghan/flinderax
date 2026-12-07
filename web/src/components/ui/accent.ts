// The pillar and status colours of docs/design.md, shared by the bento pieces.

/** The pillar and status colours, as Tailwind background classes for dots and bars. */
export const ACCENT = {
  red: "bg-accent-red",
  blue: "bg-accent-blue",
  emerald: "bg-accent-emerald",
  amber: "bg-accent-amber",
  ink: "bg-foreground",
  muted: "bg-muted-foreground",
  /** The mockups' "lavender": a light grey in dark mode, a dark grey in light mode. */
  shade: "bg-shade-3",
  /** The hairline colour, for the quietest slice of a chart. */
  line: "bg-separator",
} as const;
export type Accent = keyof typeof ACCENT;

/** The same colours as CSS values, for SVG strokes and fills. */
export const ACCENT_VAR: Record<Accent, string> = {
  red: "hsl(var(--accent-red))",
  blue: "hsl(var(--accent-blue))",
  emerald: "hsl(var(--accent-emerald))",
  amber: "hsl(var(--accent-amber))",
  ink: "hsl(var(--foreground))",
  muted: "hsl(var(--muted-foreground))",
  shade: "hsl(var(--shade-3))",
  line: "hsl(var(--separator))",
};
