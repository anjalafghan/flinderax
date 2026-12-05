import { Children, isValidElement, useState, type ReactElement, type ReactNode } from "react";

import { BlurFade } from "@/components/ui/blur-fade";

/** One section arriving. Once it has, the leftover blur(0px) is cleared: a filter would trap the
 *  modals and confetti inside the section (fixed positioning then follows the section, not the screen). */
function Reveal({ i, children }: { i: number; children: ReactNode }) {
  const [arrived, setArrived] = useState(false);
  return (
    <BlurFade
      inView
      inViewMargin="-40px"
      delay={Math.min(i, 5) * 0.06}
      duration={0.45}
      offset={10}
      blur="8px"
      className={arrived ? "filter-none!" : undefined}
      onAnimationComplete={(def) => def === "visible" && setArrived(true)}
    >
      {children}
    </BlurFade>
  );
}

/** A sticky bar has to stay a direct child of the page, or it would only stick inside its wrapper. */
function isSticky(child: ReactNode): boolean {
  return (
    isValidElement(child) &&
    /\bsticky\b/.test(String((child as ReactElement<{ className?: string }>).props.className ?? ""))
  );
}

/**
 * A page's <main>, where every section arrives with Magic UI's Blur Fade: the first few one after
 * another as the page opens, the rest as they scroll into view.
 */
export function PageMain({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <main className={className}>
      {Children.toArray(children).map((child, i) =>
        isSticky(child) ? (
          child
        ) : (
          <Reveal key={isValidElement(child) && child.key != null ? child.key : i} i={i}>
            {child}
          </Reveal>
        ),
      )}
    </main>
  );
}
