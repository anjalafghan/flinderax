import { X } from "lucide-react";
import { useEffect, useId, useRef, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";

const FOCUSABLE = 'a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])';

/**
 * A sheet over the page: from the bottom on a phone, a centred card on a wider screen. Escape, the
 * close button or a tap outside closes it. Tab stays inside it, and closing it gives the focus back
 * to what opened it. Drawn into the body, so no stacking context of the page
 * (the phone's bottom bar) can sit above it.
 */
export function Sheet({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  // The latest onClose, so a parent's re-render (a refetch) never re-runs the effect below and
  // takes the focus away from what is being typed.
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  useEffect(() => {
    // What opened it gets the focus back when it closes.
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    box.current?.focus();
    const esc = (e: globalThis.KeyboardEvent) => e.key === "Escape" && close.current();
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("keydown", esc);
      opener?.focus();
    };
  }, []);
  // Tab and Shift+Tab go round inside the sheet.
  const trap = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((x) => !x.hasAttribute("disabled"));
    const first = all[0];
    const last = all[all.length - 1];
    if (!first || !last) return;
    const at = document.activeElement;
    if (e.shiftKey && (at === first || at === box.current)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && at === last) {
      e.preventDefault();
      first.focus();
    }
  };
  return createPortal(
    <div className="fixed inset-0 z-[60] flex items-end justify-center bg-foreground/30 md:items-center md:p-6" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-labelledby={id}
        tabIndex={-1}
        onKeyDown={trap}
        className="surface-enter flex max-h-[90dvh] w-full flex-col gap-4 overflow-y-auto rounded-t-card border border-separator bg-card p-4 pb-[max(1rem,env(safe-area-inset-bottom))] outline-none md:max-w-lg md:rounded-card md:p-6"
      >
        <div className="flex items-start justify-between gap-3">
          <h2 id={id} className="m-0 text-section-title text-foreground">
            {title}
          </h2>
          <button type="button" aria-label="Close" onClick={onClose} className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-pill border border-separator text-foreground transition-colors duration-180 ease-state hover:bg-raised">
            <X className="h-4 w-4" aria-hidden />
          </button>
        </div>
        {children}
      </div>
    </div>,
    document.body,
  );
}
