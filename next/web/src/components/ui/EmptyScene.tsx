import type { ReactNode } from "react";
import { Heart, Sprout, Wallet, type LucideIcon } from "lucide-react";

type Scene = "coins" | "heart" | "sprout";

const GLYPH: Record<Scene, LucideIcon> = { coins: Wallet, heart: Heart, sprout: Sprout };

/**
 * An empty state, the way iOS draws "content unavailable": a quiet glyph, what is missing, and
 * what to do about it. No box around it: the emptiness is the point.
 */
export function EmptyScene({
  scene = "coins",
  title,
  children,
}: {
  scene?: Scene;
  title: string;
  children?: ReactNode;
}) {
  const Glyph = GLYPH[scene];
  return (
    <div className="flex flex-col items-center gap-1.5 px-6 py-10 text-center">
      <Glyph className="mb-2 h-11 w-11 text-muted-foreground/60" strokeWidth={1.5} aria-hidden />
      <p className="title-2 m-0">{title}</p>
      {children && (
        <div className="max-w-[36ch] text-[15px] leading-5 text-muted-foreground">{children}</div>
      )}
    </div>
  );
}
