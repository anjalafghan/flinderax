import { JarLoading } from "../components/JarLoading";
import { useCallback, useEffect, useRef, useState } from "react";
import { StarterPacks } from "../components/StarterPacks";
import { Link, useLocation } from "react-router-dom";
import { ScrollFade } from "@/components/ui/scroll-fade";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  archiveSlip,
  deleteSlip,
  getSlips,
  keys,
  restoreAllSlips,
  restoreSlip,
  type ActivityView,
} from "../api";
import { ANY, type Narrow, filterGroups, moods, narrows, slipsWord } from "../slips";
import { createUndoTimer } from "../undo";
import { ErrorState } from "../components/ErrorState";
import { errText, useBusy } from "../components/useBusy";
import { PlanDialog } from "../components/PlanDialog";
import { SceneArt } from "../keepsakes/Scene";
import { sceneFor } from "../keepsakes/scene-find";
import { prefersReducedMotion } from "@/utils/motion";

/** Slips are drawn this many at a time: there are hundreds. */
const BATCH = 24;
const reduced = () => prefersReducedMotion();
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

interface ToastState {
  id: number;
  msg: string;
  undo?: () => void;
}

const PenIcon = () => (
  <svg
    className="ink-ico"
    width="20"
    height="20"
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <path d="M4.6 19.6c1.7-.3 3-.9 4.1-1.9l9.6-9.9c.9-.9.9-2.2.1-3s-2.1-.8-3 .1L5.8 14.6c-.9 1.1-1.5 2.6-1.8 4.3" />
    <path d="M13.6 6.7l3.4 3.3" />
  </svg>
);

export default function SlipsPage() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: keys.slips, queryFn: getSlips });
  const { busy, run } = useBusy();
  const [query, setQueryText] = useState("");
  const [by, setNarrow] = useState<Narrow>(ANY);
  const [limit, setLimit] = useState(BATCH);
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [jump, setJump] = useState("");
  const { hash } = useLocation();
  const more = useRef<HTMLButtonElement>(null);
  const cameTo = useRef("");
  // A new search or filter starts again from the top of its list.
  const setQuery = (v: string) => {
    setQueryText(v);
    setLimit(BATCH);
  };
  const setBy = (v: Narrow) => {
    setNarrow(v);
    setLimit(BATCH);
  };
  const [leaving, setLeaving] = useState<number | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [error, setError] = useState("");
  const [planFor, setPlanFor] = useState<ActivityView | null>(null);
  const [fab, setFab] = useState(false);
  const toastEl = useRef<HTMLDivElement>(null);
  const searchEl = useRef<HTMLInputElement>(null);
  const writeBtn = useRef<HTMLAnchorElement>(null);
  const focusAfter = useRef<{ id: number; kind: "slip" } | null>(null);
  const planOpener = useRef<HTMLElement | null>(null);
  const toastId = useRef(0);

  const refresh = useCallback(
    () => qc.invalidateQueries({ queryKey: keys.slips }),
    [qc],
  );

  const show = useCallback((msg: string, undo?: () => void) => {
    toastId.current += 1;
    setToast({ id: toastId.current, msg, undo });
  }, []);

  // The toast lasts 6.5 s; hover or focus on it pauses the clock.
  useEffect(() => {
    if (!toast) return;
    const t = createUndoTimer({
      onExpire: () =>
        setToast((cur) => (cur && cur.id === toast.id ? null : cur)),
      isHeld: () => {
        const el = toastEl.current;
        return (
          !!el && (el.contains(document.activeElement) || el.matches(":hover"))
        );
      },
    });
    t.start();
    return () => t.cancel();
  }, [toast]);

  // The toast is a polite live region: it is announced, never focused. Undo stays a normal
  // tab stop, and the clock above pauses while focus is inside it.

  const filtered = q.data ? filterGroups(q.data.groups, query, by) : null;
  const order = filtered?.shown.flatMap((g) => g.items.map((a) => a.id)) ?? [];
  const hasMore = order.length > limit;

  /** How many slips must be drawn for `g-<group>` or `slip-<id>` to be on the page; 0 when it names neither. */
  const need = (target: string) => {
    if (!filtered) return 0;
    if (target.startsWith("slip-")) return order.indexOf(Number(target.slice(5))) + 1;
    let before = 0;
    for (const { group, items } of filtered.shown) {
      if (target === `g-${group.key}`) return before + Math.min(items.length, BATCH);
      before += items.length;
    }
    return 0;
  };
  const goTo = (target: string) => {
    const n = need(target);
    if (n === 0) return;
    setLimit((l) => Math.max(l, n));
    setJump(target);
  };

  // An address that names a group or a slip further down draws as far as it, once.
  useEffect(() => {
    if (!q.data || !hash || cameTo.current === hash) return;
    cameTo.current = hash;
    goTo(hash.slice(1));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- reads this render's list; runs only when these change
  }, [hash, q.data]);

  useEffect(() => {
    if (!jump) return;
    const el = document.getElementById(jump);
    if (!el) return;
    // Groups far off screen are only sized by a guess until they come near, so aim again as they settle.
    let tries = 12;
    let frame = 0;
    const aim = () => {
      const before = el.getBoundingClientRect().top;
      el.scrollIntoView({ block: "start" });
      if (--tries > 0 && (tries > 9 || Math.abs(el.getBoundingClientRect().top - before) > 2)) frame = requestAnimationFrame(aim);
    };
    aim();
    el.querySelector<HTMLElement>(".slip-link")?.focus({ preventScroll: true });
    if (jump.startsWith("g-")) {
      el.tabIndex = -1;
      el.focus({ preventScroll: true });
    }
    // Cleared only once aimed, so the next jump to the same place counts again.
    const done = setTimeout(() => setJump(""), 400);
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(done);
    };
  }, [jump, limit]);

  // The next batch comes before the end is reached; the button is there when that can't be watched.
  useEffect(() => {
    if (!more.current || typeof IntersectionObserver === "undefined") return;
    const io = new IntersectionObserver(
      ([e]) => e?.isIntersecting && setLimit(limit + BATCH),
      { rootMargin: "600px" },
    );
    io.observe(more.current);
    return () => io.disconnect();
  }, [limit, hasMore]);

  // After a list change, put focus back on the slip that returned.
  useEffect(() => {
    const f = focusAfter.current;
    if (!f || !q.data) return;
    const el = document.querySelector<HTMLElement>(
      `.slip[data-id="${f.id}"] .slip-link`,
    );
    const n = el ? 0 : need(`slip-${f.id}`);
    if (n > limit) setLimit(n);
    if (el) {
      focusAfter.current = null;
      el.focus({ preventScroll: true });
      el.scrollIntoView({
        block: "center",
        behavior: reduced() ? "auto" : "smooth",
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- reads this render's list; runs only when these change
  }, [q.data, limit]);

  // "/" jumps to the search box unless focus is already in a field.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (
        e.key !== "/" ||
        e.metaKey ||
        e.ctrlKey ||
        e.altKey ||
        e.shiftKey ||
        e.isComposing
      )
        return;
      const t = e.target;
      if (
        t instanceof HTMLElement &&
        (t.matches("input, textarea, select") || t.isContentEditable)
      )
        return;
      if (!searchEl.current) return;
      e.preventDefault();
      searchEl.current.focus({ preventScroll: true });
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);

  // The floating "Write a slip" once the header button has scrolled away.
  const hasList = !!q.data && q.data.total > 0;
  useEffect(() => {
    const el = writeBtn.current;
    if (!el || typeof IntersectionObserver === "undefined") return;
    const io = new IntersectionObserver(([e]) =>
      setFab(!e.isIntersecting && e.boundingClientRect.bottom < 0),
    );
    io.observe(el);
    return () => io.disconnect();
  }, [hasList]);

  const restore = (a: ActivityView, say = true) =>
    run(async () => {
      setError("");
      try {
        await restoreSlip(a.id);
        focusAfter.current = { id: a.id, kind: "slip" };
        await refresh();
        if (say) show(`“${a.title}” is back in the jar.`);
      } catch (e) {
        setError(errText(e));
      }
    });

  const takeOut = (a: ActivityView) =>
    run(async () => {
      setError("");
      try {
        if (!reduced()) setLeaving(a.id);
        await Promise.all([archiveSlip(a.id), wait(reduced() ? 0 : 220)]);
        await refresh();
        show(
          `Took out “${a.title}”. It’s in the drawer.`,
          () => void restore(a),
        );
      } catch (e) {
        setError(errText(e));
      } finally {
        setLeaving(null);
      }
    });

  const putAllBack = () =>
    run(async () => {
      setError("");
      try {
        await restoreAllSlips();
        await refresh();
        show("Everything in the drawer is back in the jar.");
      } catch (e) {
        setError(errText(e));
      }
    });

  const simple = (fn: () => Promise<unknown>) =>
    run(async () => {
      setError("");
      try {
        await fn();
        await refresh();
      } catch (e) {
        setError(errText(e));
      }
    });

  if (q.isPending)
    return (
      <JarLoading>Opening the slips…</JarLoading>
    );
  if (q.isError) {
    return (
      <div className="slips-page">
        <ErrorState
          message={errText(q.error)}
          onRetry={() => void q.refetch()}
        />
      </div>
    );
  }

  const { groups, archived, total } = q.data;
  const lengths = [...new Set(groups.flatMap((g) => g.items.map((a) => a.duration)))].filter(Boolean);
  const searching = query.trim() !== "" || narrows(by);
  const { shown, total: matched } = filtered!;
  // One limit over the whole list: each group draws what is left of it after the groups above.
  const drawn = shown.flatMap(({ group, items }, i) => {
    const room = limit - shown.slice(0, i).reduce((n, g) => n + g.items.length, 0);
    return room > 0 ? [{ group, items, page: items.slice(0, room) }] : [];
  });
  const set = [by.upTo !== null, by.length !== "", by.within !== null, by.mood !== "", by.cheapest].filter(Boolean).length;
  const status = !searching
    ? ""
    : matched === 0
      ? query.trim()
        ? `Nothing in the jar matches “${query.trim()}”.`
        : "Nothing in the jar fits that."
      : matched === 1
        ? "1 slip matches"
        : `${matched} slips match`;

  return (
    <div className={`can-plan${toast ? " has-toast" : ""}`}>
      <div
        className={`slips-page${searching ? " searching" : ""}`}
        data-total={total}
      >
        <header className="slips-head">
          <div className="slips-title">
            <h1>Slips</h1>
            {total > 0 && (
              <p className="slips-count">
                <span className="hand-note" aria-hidden="true">
                  {total} in the jar
                </span>
                <span className="visually-hidden">
                  {total} slips in the jar
                </span>
              </p>
            )}
          </div>
          {total > 0 && (
            <Link
              ref={writeBtn}
              className="btn btn-stamp write-btn"
              to="/joy/slips/new"
            >
              <PenIcon />
              Write a slip
            </Link>
          )}
        </header>

        {error && (
          <p className="kind-error" role="alert">
            {error}
          </p>
        )}

        {total === 0 ? (
          <section className="empty-jar" aria-labelledby="empty-h">
            <svg
              className="empty-jar-art"
              viewBox="0 0 200 220"
              aria-hidden="true"
            >
              <path
                className="lid"
                d="M62 30.5c24-2.2 52-2 76 .4 2.2.3 3.4 1.6 3.4 3.8v10.2c0 2-1.3 3.2-3.4 3.3-25 1.4-51 1.5-76-.2-2.1-.1-3.4-1.4-3.4-3.4V34.2c0-2.1 1.3-3.4 3.4-3.7z"
              />
              <path
                className="glass"
                d="M66 50c-3 8-11 12-19 19-9 8-12 19-12 33v72c0 17 10 27 27 28 26 1.6 50 1.7 76 .2 17-1 27-11 27-28v-72c0-14-3-25-12-33-8-7-16-11-19-19"
              />
              <path className="shine" d="M52 104c0-10 3-17 9-22M50 122v30" />
              <path className="floor" d="M48 186c30 3.2 74 3.4 104 .3" />
              <path
                className="lone-slip"
                d="M118 170.5l22-6.2 3.4 11.6-22 6.4z"
              />
            </svg>
            <h2 id="empty-h">The jar is empty.</h2>
            <p className="soft">
              Every date starts as a little idea. Write one down and drop it in.
              {archived.length > 0 && " Or put one back from the drawer below."}
            </p>
            <Link className="btn btn-stamp" to="/joy/slips/new">
              Write the first slip
            </Link>
          </section>
        ) : null}
        {total < 5 && <StarterPacks />}
        {total === 0 ? null : (
          <>
            <nav className="group-index" aria-label="Jump to a group">
              <ScrollFade className="group-row py-0">
              <ul>
                {shown.map(({ group, items }) => (
                  <li key={group.key}>
                    <a
                      href={`#g-${group.key}`}
                      className={`tint-${group.key}`}
                      onClick={(e) => {
                        if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || !need(`g-${group.key}`)) return;
                        e.preventDefault();
                        window.history.replaceState(window.history.state, "", `#g-${group.key}`);
                        goTo(`g-${group.key}`);
                      }}
                    >
                      <span className="dot" aria-hidden="true"></span>
                      {group.label}{" "}
                      <span className="n">
                        {searching
                          ? `${items.length} of ${group.items.length}`
                          : group.items.length}
                      </span>
                    </a>
                  </li>
                ))}
              </ul>
              </ScrollFade>
            </nav>

            <div className="slip-search" role="search">
              <label htmlFor="slip-q" className="visually-hidden">
                Search slips
              </label>
              <div className="search-row">
              <svg
                className="search-ico"
                width="18"
                height="18"
                viewBox="0 0 24 24"
                aria-hidden="true"
              >
                <circle cx="10.6" cy="10.4" r="6.4" />
                <path d="M15.4 15.3l4.8 4.9" />
              </svg>
              <input
                ref={searchEl}
                id="slip-q"
                className="search-input"
                type="search"
                placeholder={window.matchMedia?.("(max-width: 767px)").matches ? "Search slips…" : "Search slips, places, tags…"}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                enterKeyHint="search"
                aria-describedby="search-status"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape" && query) {
                    e.preventDefault();
                    setQuery("");
                  }
                }}
              />
              <button
                type="button"
                className="btn filter-btn"
                aria-expanded={filtersOpen}
                aria-controls="slip-filters"
                onClick={() => setFiltersOpen(!filtersOpen)}
              >
                Filter{set > 0 ? ` (${set})` : ""}
              </button>
              {set > 0 && (
                <button type="button" className="filter-clear" onClick={() => setBy(ANY)}>
                  Clear
                </button>
              )}
              </div>
              <p
                className="search-status soft"
                id="search-status"
                aria-live="polite"
              >
                {status}
              </p>
            </div>
            <div id="slip-filters" className={`slip-filters${filtersOpen ? " open" : ""}`} role="group" aria-label="Narrow the slips">
              <select aria-label="Cost" value={by.upTo ?? ""} onChange={(e) => setBy({ ...by, upTo: e.target.value === "" ? null : Number(e.target.value) })}>
                <option value="">Any cost</option>
                <option value="0">Free</option>
                <option value="500">Up to ₹500</option>
                <option value="1500">Up to ₹1,500</option>
                <option value="3000">Up to ₹3,000</option>
              </select>
              <select aria-label="Length" value={by.length} onChange={(e) => setBy({ ...by, length: e.target.value })}>
                <option value="">Any length</option>
                {lengths.map((l) => (
                  <option key={l} value={l}>
                    {l}
                  </option>
                ))}
              </select>
              <select aria-label="Distance" value={by.within ?? ""} onChange={(e) => setBy({ ...by, within: e.target.value === "" ? null : Number(e.target.value) })}>
                <option value="">Any distance</option>
                <option value="5">Within 5 km</option>
                <option value="15">Within 15 km</option>
                <option value="40">Within 40 km</option>
              </select>
              <select aria-label="Mood" value={by.mood} onChange={(e) => setBy({ ...by, mood: e.target.value })}>
                <option value="">Any mood</option>
                {moods(groups).map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </select>
              <select aria-label="Order" value={by.cheapest ? "cheapest" : ""} onChange={(e) => setBy({ ...by, cheapest: e.target.value !== "" })}>
                <option value="">Jar order</option>
                <option value="cheapest">Cheapest first</option>
              </select>
            </div>

            {!searching && (
              <p className="slips-hint soft">
                Tap a slip to change it.{" "}
                <span className="nowrap">“Plan it”</span> puts it on a day,{" "}
                <span className="nowrap">“Take out”</span> sets one aside in the
                drawer below.
              </p>
            )}

            {drawn.map(({ group, items, page }) => (
              <section
                key={group.key}
                className={`group tint-${group.key}`}
                id={`g-${group.key}`}
                aria-labelledby={`h-${group.key}`}
              >
                <h2 className="group-h" id={`h-${group.key}`}>
                  <span className="group-label">{group.label}</span>{" "}
                  <span className="group-n">
                    {searching
                      ? `${items.length} of ${group.items.length} ${slipsWord(group.items.length)}`
                      : `${group.items.length} ${slipsWord(group.items.length)}`}
                  </span>
                </h2>
                <ul
                  className="stack"
                  role="list"
                  style={{
                    containIntrinsicSize: `auto ${page.length * (group.key === "home" || group.key === "apart" ? 104 : 138) + 32}px`,
                  }}
                >
                  {page.map((a, i) => (
                    <li
                      key={a.id}
                      id={`slip-${a.id}`}
                      className={`slip grain${leaving === a.id ? " leaving" : ""}`}
                      style={{ "--i": i } as React.CSSProperties}
                      data-id={a.id}
                    >
                      <span className="fold" aria-hidden="true"></span>
                      <SlipKeepsake title={a.title} done={a.times_done} />
                      <Link className="slip-link" to={`/joy/slips/${a.id}`}>
                        <span className="slip-title">{a.title}</span>
                      </Link>
                      <p className="slip-meta">
                        <span>{a.cost}</span>
                        <span className="sep" aria-hidden="true">
                          {" "}
                          ·{" "}
                        </span>
                        <span>{a.duration}</span>
                        {a.times_done > 0 && (
                          <span className="done">
                            <svg
                              width="12"
                              height="12"
                              viewBox="0 0 24 24"
                              aria-hidden="true"
                            >
                              <path d="M12 20.3c-4.6-3.2-8.3-6.4-8.3-10.4 0-2.6 2-4.6 4.4-4.6 1.6 0 3 .9 3.9 2.2.9-1.3 2.3-2.2 3.9-2.2 2.4 0 4.4 2 4.4 4.6 0 4-3.7 7.2-8.3 10.4z" />
                            </svg>
                            {a.times_done === 1
                              ? "done once"
                              : `done ${a.times_done}×`}
                          </span>
                        )}
                      </p>
                      {a.closed_label && (
                        <p className="slip-closed">{a.closed_label}</p>
                      )}
                      {(a.url || a.checked) && (
                        <p className="slip-closed">
                          {a.url && (
                            <a
                              href={a.url}
                              target="_blank"
                              rel="noopener noreferrer"
                            >
                              Open link
                              <span className="visually-hidden">
                                : {a.title}
                              </span>
                            </a>
                          )}
                          {a.url && a.checked && " · "}
                          {a.checked}
                        </p>
                      )}
                      {(a.generated || a.pairs.length > 0) && (
                        <p className="slip-extra">
                          {a.generated && (
                            <span className="gen-tag">
                              <svg viewBox="0 0 16 16" aria-hidden="true">
                                <path d="M8 1.2l1.5 4.3 4.3 1.5-4.3 1.5L8 12.8 6.5 8.5 2.2 7l4.3-1.5z" />
                              </svg>
                              generated for you
                            </span>
                          )}
                          {a.pairs.length > 0 && (
                            <span className="slip-pairs">
                              pairs with {a.pairs.join(", ")}
                            </span>
                          )}
                        </p>
                      )}
                      {a.distances.length > 0 && (
                        <p className="slip-far">
                          <svg
                            width="12"
                            height="12"
                            viewBox="0 0 24 24"
                            aria-hidden="true"
                          >
                            <path d="M12 21.2c-3.6-4.3-6.4-7.9-6.4-11.4a6.4 6.4 0 0 1 12.8 0c0 3.5-2.8 7.1-6.4 11.4z" />
                            <circle cx="12" cy="9.8" r="2.2" />
                          </svg>
                          {a.distances.join(" · ")}
                        </p>
                      )}
                      <div className="slip-acts">
                        <button
                          type="button"
                          className="plan-btn"
                          aria-label={`Plan “${a.title}” for a day`}
                          onClick={(e) => {
                            planOpener.current = e.currentTarget;
                            setPlanFor(a);
                          }}
                        >
                          Plan it
                        </button>
                        <button
                          type="button"
                          className="takeout-btn"
                          disabled={busy}
                          aria-label={`Take out “${a.title}”`}
                          onClick={() => void takeOut(a)}
                        >
                          Take out
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
            {hasMore && (
              <p className="slips-more">
                <button ref={more} type="button" className="btn" onClick={() => setLimit(limit + BATCH)}>
                  Show more
                </button>
              </p>
            )}
          </>
        )}

        {archived.length > 0 && (
          <section className="drawer" id="drawer" aria-labelledby="drawer-title">
            <h2 id="drawer-title">
              <svg
                className="drawer-ico"
                width="22"
                height="22"
                viewBox="0 0 24 24"
                aria-hidden="true"
              >
                <path d="M3.6 9.4h16.8l-1.2 10.1c-.1.7-.7 1.2-1.4 1.2H6.2c-.7 0-1.3-.5-1.4-1.2z" />
                <path d="M5 9.2 6.8 4.4c.2-.5.7-.8 1.2-.8h8c.5 0 1 .3 1.2.8L19 9.2" />
                <path d="M9.4 13.3c1.7.8 3.5.8 5.2 0" />
              </svg>
              <span>The drawer</span>{" "}
              <span className="drawer-n">{archived.length} taken out</span>
            </h2>
            <p className="drawer-note soft">
              Slips set aside. They won’t be drawn until you put them back.
            </p>
            <p>
              <button
                type="button"
                className="btn"
                disabled={busy}
                onClick={() => void putAllBack()}
              >
                Reset: put them all back
              </button>
            </p>
            <ul className="drawer-list" role="list">
              {archived.map((a) => (
                <DrawerSlip
                  key={a.id}
                  a={a}
                  busy={busy}
                  onRestore={() => void restore(a)}
                  onDelete={() => void simple(() => deleteSlip(a.id))}
                />
              ))}
            </ul>
          </section>
        )}
      </div>

      {total > 0 && (
        <Link
          className={`btn btn-stamp fab${fab ? " show" : ""}`}
          to="/joy/slips/new"
          tabIndex={-1}
          aria-hidden="true"
        >
          <PenIcon />
          Write a slip
        </Link>
      )}

      <div className="toast-region" role="status" aria-live="polite" id="toast">
        {toast && (
          <div className="toast" ref={toastEl} key={toast.id}>
            <span className="toast-msg">{toast.msg}</span>
            {toast.undo && (
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  const u = toast.undo;
                  setToast(null);
                  u?.();
                }}
              >
                Undo
              </button>
            )}
          </div>
        )}
      </div>

      <PlanDialog
        slip={planFor}
        onClose={(planned) => {
          setPlanFor(null);
          if (planned) void refresh();
          planOpener.current?.focus({ preventScroll: true });
        }}
      />
    </div>
  );
}

function DrawerSlip({
  a,
  busy,
  onRestore,
  onDelete,
}: {
  a: ActivityView;
  busy: boolean;
  onRestore: () => void;
  onDelete: () => void;
}) {
  const [confirming, setConfirming] = useState(false);
  return (
    <li className={`drawer-slip tint-${a.setting_key}`} data-id={a.id}>
      <span className="drawer-tab" aria-hidden="true"></span>
      <span className="drawer-title">{a.title}</span>
      <div className="drawer-actions">
        <button
          type="button"
          className="btn btn-small"
          disabled={busy}
          aria-label={`Put “${a.title}” back in the jar`}
          onClick={onRestore}
        >
          Put back
        </button>
        <details
          className="del"
          open={confirming}
          onToggle={(e) => setConfirming(e.currentTarget.open)}
        >
          <summary className="del-sum">
            <span className="when-closed">
              Delete…<span className="visually-hidden"> “{a.title}”</span>
            </span>
            <span className="when-open">Keep it</span>
          </summary>
          <div className="del-form">
            <span>Gone for good?</span>
            <button
              type="button"
              className="del-yes"
              disabled={busy}
              onClick={onDelete}
            >
              Delete forever
            </button>
          </div>
        </details>
      </div>
    </li>
  );
}

/** The keepsake this slip brings home, in its corner: in colour once kept, its grey shape until then. */
function SlipKeepsake({ title, done }: { title: string; done: number }) {
  const scene = sceneFor(title, Math.max(1, done));
  return scene ? (
    <SceneArt className="slip-ks" scene={scene} ghost={done === 0} />
  ) : null;
}
