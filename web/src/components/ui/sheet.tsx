import { ArrowLeft, X } from "lucide-react";
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { isChoice } from "@/hooks/useTyped";
import { useSwipeDown } from "@/hooks/useSwipeDown";
import { Button } from "./button";

type Exit = "close" | "back";
type Props = { title: string; onClose: () => void; onBack?: () => void; dirty?: boolean; children: ReactNode };
const icon = "inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-pill border border-separator hover:bg-raised";

/** One portal, including the discard question. Hide the form while asking so its draft survives. */
export function Sheet({ title, onClose, onBack, dirty, children }: Props) {
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const changed = useRef(false);
  const active = useRef(false);
  const latestDirty = useRef(dirty);
  const [asking, setAsking] = useState<Exit | null>(null);
  const leave = (how: Exit) => {
    changed.current = false;
    setAsking(null);
    if (how === "back" && onBack) onBack();
    else onClose();
  };
  const request = (how: Exit) => {
    if (asking) setAsking(null);
    else if (dirty ?? changed.current) setAsking(how);
    else leave(how);
  };
  const close = useRef(() => request("close"));
  useLayoutEffect(() => {
    close.current = () => request("close");
    latestDirty.current = dirty;
  });
  // Push one same-URL entry while open. Keep the router state, and only pop our own entry
  // on cleanup (a link out of the sheet may already have replaced it).
  useLayoutEffect(() => {
    const root = document.getElementById("root");
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const history = window.history;
    const arm = () => history.pushState({ ...history.state, joySheet: id }, "");
    if (history.state?.joySheet !== id) arm();
    if (root) root.inert = true;
    const previous = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const escape = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape") close.current();
    };
    const pop = () => {
      if (box.current?.querySelector("[data-discard]") || (latestDirty.current ?? changed.current)) arm();
      close.current();
    };
    window.addEventListener("keydown", escape);
    window.addEventListener("popstate", pop);
    active.current = true;
    return () => {
      active.current = false;
      window.removeEventListener("keydown", escape);
      window.removeEventListener("popstate", pop);
      if (root) root.inert = false;
      document.body.style.overflow = previous;
      opener?.focus({ preventScroll: true });
      // StrictMode immediately mounts again, in which case the same entry is still needed.
      queueMicrotask(() => {
        if (!active.current && history.state?.joySheet === id) history.back();
      });
    };
  }, [id]);
  useLayoutEffect(() => {
    if (box.current) box.current.scrollTop = 0;
    box.current?.focus({ preventScroll: true });
  }, [title, asking]);

  const swipe = useSwipeDown(() => request("close"));

  const trap = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>('a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])')]
      .filter((x) => !x.matches(":disabled") && !x.closest("[hidden]"));
    const first = all[0];
    const last = all[all.length - 1];
    if (!first || !last) return;
    if (e.shiftKey && (document.activeElement === first || document.activeElement === box.current)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  };
  return createPortal(
    <div className="fixed inset-0 z-[60] flex items-end justify-center bg-foreground/30 animate-[vt-fade_180ms_ease-out] dark:bg-canvas/70 md:items-center md:p-6" onClick={(e) => e.target === e.currentTarget && request("close")}>
      <div ref={box} role="dialog" aria-modal="true" aria-labelledby={id} tabIndex={-1} onKeyDown={trap}
        className="surface-enter relative flex max-h-[90dvh] w-full min-w-0 flex-col gap-4 overflow-y-auto overscroll-contain rounded-t-card border border-separator bg-card p-4 pb-[max(1rem,env(safe-area-inset-bottom))] text-foreground outline-none md:max-w-lg md:rounded-card md:p-6 [&_button]:min-h-11 [&_select]:min-h-11">
        <div {...swipe} className="-m-4 flex touch-none items-center gap-3 p-4 pt-6 before:absolute before:left-1/2 before:top-2.5 before:h-1 before:w-9 before:-translate-x-1/2 before:rounded-pill before:bg-separator md:m-0 md:touch-auto md:p-0 md:before:hidden">
          {!asking && onBack && <button type="button" className={icon} aria-label="Back" onClick={() => request("back")}><ArrowLeft aria-hidden size={18} /></button>}
          <h2 id={id} className="m-0 min-w-0 flex-1 text-section-title">{asking ? "Leave without saving?" : title}</h2>
          {!asking && <button type="button" className={icon} aria-label="Close" onClick={() => request("close")}><X aria-hidden size={18} /></button>}
        </div>
        {asking && <div data-discard className="surface-enter flex flex-wrap gap-3">
          <Button onClick={() => setAsking(null)}>Keep writing</Button>
          <Button variant="outline" onClick={() => leave(asking)}>Leave</Button>
        </div>}
        <div hidden={!!asking} className="min-w-0 flex-none space-y-4" 
          onChangeCapture={() => { changed.current = true; }}
          onClickCapture={(e) => { if (isChoice(e)) changed.current = true; }}>{children}</div>
      </div>
    </div>,
    document.body,
  );
}
