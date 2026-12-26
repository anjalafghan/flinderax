import { useEffect, useState } from "react";

import { ScrollFade } from "@/components/ui/scroll-fade";
import { cn } from "@/utils/cn";

/**
 * A long page's parts as a row that stays under the top bar: a tap goes there, and the part on
 * screen is marked. The parts are elements with these ids and `scroll-mt-32`.
 */
export function PartsNav({ label, parts }: { label: string; parts: readonly (readonly [id: string, name: string])[] }) {
  const [here, setHere] = useState(parts[0]![0]);
  useEffect(() => {
    if (!window.IntersectionObserver) return;
    // The part crossing a line a third of the way down is the one being read.
    const seen = new IntersectionObserver(
      (entries) => {
        for (const e of entries) if (e.isIntersecting) setHere(e.target.id);
      },
      { rootMargin: "-33% 0px -66% 0px" },
    );
    for (const [id] of parts) {
      const el = document.getElementById(id);
      if (el) seen.observe(el);
    }
    return () => seen.disconnect();
  }, [parts]);
  return (
    <nav aria-label={label} className="sticky top-[calc(3.5rem+env(safe-area-inset-top))] z-20 -mx-4 border-b border-separator bg-canvas px-4 md:-mx-8 md:px-8 lg:top-20">
      <ScrollFade watch={here} className="-mx-4 scroll-px-4 gap-5 px-4 py-0 md:mx-0 md:px-0">
        {parts.map(([id, name]) => (
          <button
            key={id}
            type="button"
            aria-current={here === id ? "true" : undefined}
            onClick={() => document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" })}
            className={cn(
              "min-h-12 min-w-11 shrink-0 whitespace-nowrap border-b-2 text-label-md transition-colors duration-180 ease-state",
              here === id ? "border-foreground text-foreground" : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            {name}
          </button>
        ))}
      </ScrollFade>
    </nav>
  );
}
