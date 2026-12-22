import { useLayoutEffect, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { Router, UNSAFE_createBrowserHistory as createBrowserHistory, type NavigateOptions, type To } from "react-router-dom";

import { moveBetween } from "./move";

/** Resolves once the next page has its `main` (its code may still be arriving), or after `ms`. */
async function pageReady(ms: number) {
  const until = performance.now() + ms;
  while (!document.getElementById("main") && performance.now() < until) await new Promise((r) => setTimeout(r, 16));
}

/**
 * The browser router, plus connected pages: a `<Link viewTransition>` moves through the browser's own
 * View Transitions, so things named the same on both pages (a card and its page) grow into each other.
 * React Router only does this for its data routers. A browser without them just changes the page.
 */
export function AppRouter({ children }: { children: ReactNode }) {
  const [history] = useState(() => createBrowserHistory({ window, v5Compat: true }));
  const [state, setState] = useState({ action: history.action, location: history.location });
  useLayoutEffect(() => history.listen(setState), [history]);
  const [navigator] = useState(() => {
    const move = (how: "push" | "replace") => (to: To, data?: unknown, o?: NavigateOptions) => {
      const go = () => history[how](to, data);
      if (!o?.viewTransition || typeof document.startViewTransition !== "function") return go();
      const path = typeof to === "string" ? new URL(to, window.location.href).pathname : (to.pathname ?? history.location.pathname);
      const root = document.documentElement;
      root.dataset.move = moveBetween(history.location.pathname, path);
      const shown = document.startViewTransition(async () => {
        flushSync(go);
        await pageReady(350);
      });
      // A second tap skips the first move: that is not an error.
      shown.ready.catch(() => {});
      shown.finished.catch(() => {}).finally(() => delete root.dataset.move);
    };
    return { createHref: history.createHref, encodeLocation: history.encodeLocation, go: history.go, push: move("push"), replace: move("replace") };
  });
  return (
    <Router location={state.location} navigationType={state.action} navigator={navigator}>
      {children}
    </Router>
  );
}
