import { useLayoutEffect, useRef, type ReactNode } from "react";

/** Writes smaller when there is more to say than the page has room for, the way a hand would. */
export function Fit({ children }: { children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const b = box.current;
    const t = text.current;
    if (!b || !t) return;
    const fit = () => {
      // Smaller writing also wraps less, so step down to the first size that fits rather than work it out.
      for (let k = 1; k >= 0.5; k -= 0.04) {
        t.style.width = `${(100 / k).toFixed(2)}%`;
        t.style.transform = `scale(${k.toFixed(2)})`;
        if (t.offsetHeight * k <= b.clientHeight + 1) break;
      }
    };
    fit();
    if (typeof ResizeObserver !== "function") return;
    const watch = new ResizeObserver(fit);
    watch.observe(b);
    void document.fonts?.ready.then(fit);
    return () => watch.disconnect();
  }, [children]);
  return (
    <div className="bk-fit" ref={box}>
      <div className="bk-fit-in" ref={text}>
        {children}
      </div>
    </div>
  );
}
