// Our year as a real scrapbook: a cloth cover that opens when you reach it, and flat pages you take by the edge
// and fold over, half way and back if you like. A phone shows one page, a wide screen an open book. The pages
// are ordinary React content; what turns is a copy of them (curl.ts).
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { ChevronLeft, ChevronRight } from "lucide-react";

import { cn } from "@/utils/cn";
import { printOf, thumbOf } from "../../photo";
import { pageTurned } from "../music/box";
import { useRest } from "../useRest";
import { warm } from "../warm";
import { OpenBook } from "./open";
import { Curl, copyOf, type Pt } from "./curl";

export interface PageDef {
  key: string;
  node: ReactNode;
  /** Its tab along the top, when it starts something. */
  tab?: { label: string; says: string };
  /** Under the book while it is open here. */
  foot?: ReactNode;
  /** Its photos, fetched while the page before it is being read. */
  photos?: string[];
}

const TURN_MS = 900;
const OPEN_MS = 1300;
/** The cover rests this long before it opens, so it is seen. */
const REST_MS = 650;
/** A press that moves less than this is a tap. */
const STILL = 8;
/** Let go with the edge past here (0 to 1) and the page goes on over; before it, it falls back. A flick always goes over. */
const OVER = 0.36;
const FLICK = 0.45;

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
const canMove = () => typeof IntersectionObserver === "function" && typeof Element !== "undefined" && typeof Element.prototype.animate === "function";

/** Books already opened this visit, and the page each was left at: the way back from a month's page lands where you were. */
const left = new Map<string, string>();
let shown = false;

const pagesIn = (body: HTMLElement) => [...body.querySelectorAll<HTMLElement>(":scope > .bk-page")];
const boxOf = (el: HTMLElement) => ({ left: el.offsetLeft, top: el.offsetTop, width: el.offsetWidth, height: el.offsetHeight });

/** A still copy laid over a live page until the turning sheet covers it. */
function hold(body: HTMLElement, copy: HTMLElement, over: HTMLElement): () => void {
  const el = document.createElement("div");
  el.className = "bk-held";
  el.setAttribute("aria-hidden", "true");
  el.inert = true;
  const b = boxOf(over);
  Object.assign(el.style, { left: `${b.left}px`, top: `${b.top}px`, width: `${b.width}px`, height: `${b.height}px` });
  el.append(copy);
  body.append(el);
  return () => el.remove();
}

/** A page in the air. */
interface Turning {
  curl: Curl;
  dir: 1 | -1;
  /** Where its edge rests before the turn, and after it. */
  start: Pt;
  end: Pt;
  /** Takes the sheet away, leaving the page turned to, or the one before if it fell back. */
  land: (back: boolean) => void;
}

export function Book({ name, pages, wide, cover }: { name: string; pages: PageDef[]; wide: boolean; cover: ReactNode }) {
  const [key, setKey] = useState(() => left.get(name) ?? pages[0]!.key);
  const [state, setState] = useState<"shut" | "opening" | "open">(() => (left.has(name) || !canMove() ? "open" : "shut"));
  const [lies, setLies] = useState(state === "open");
  const air = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  // Its little doodles beat and sway: one heart alone keeps a phone drawing the page over and over.
  useRest(root);
  const look = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const busy = useRef(false);
  /** The page tapped while a sheet was still in the air: the book turns there when it lands. */
  const wish = useRef<string | null>(null);
  const [landed, setLanded] = useState(0);

  // A page may not be there on another screen (a phone turned on its side): the book falls open at the front.
  const per = wide ? 2 : 1;
  const at = Math.max(0, pages.findIndex((p) => p.key === key));
  const start = at - (at % per);
  const open = pages.slice(start, start + per);

  /** Puts the page at `to` in the book and the sheet between in the air, held at `y` of its edge. Nothing is painted in between. */
  const lift = useCallback(
    (to: number, y = 0.93): Turning => {
      const b = body.current!;
      const dir = to > start ? 1 : -1;
      const was = key;
      const copies = pagesIn(b).map(copyOf);
      flushSync(() => {
        setLies(false);
        setKey(pages[to]!.key);
      });
      const now = pagesIn(b);
      const last = now.length - 1;
      // The sheet's face lies on the last page, its back on the first.
      const front = dir > 0 ? copies[copies.length - 1]! : copyOf(now[last]!);
      const back = !wide ? null : dir > 0 ? copyOf(now[0]!) : copies[0]!;
      // The page the sheet will land on keeps its old face until it does.
      const landing = dir < 0 ? last : wide ? 0 : -1;
      const release = landing >= 0 ? hold(b, copies[Math.min(landing, copies.length - 1)]!, now[landing]!) : () => {};
      const { width: w, height: h } = boxOf(now[last]!);
      const lying = { x: w, y: h * y };
      const over = { x: -w, y: h * y };
      const [from, end] = dir > 0 ? [lying, over] : [over, lying];
      const curl = new Curl({ host: air.current!, w, h, front, back }, lying, from);
      return {
        curl,
        dir,
        start: from,
        end,
        land: (fell) => {
          if (fell) flushSync(() => setKey(was));
          curl.clear();
          release();
        },
      };
    },
    [key, pages, start, wide],
  );

  /** Lets a page go: on over, or back to where it was. */
  const settle = useCallback(async (t: Turning, how: "turn" | "over" | "back") => {
    const to = how === "back" ? t.start : t.end;
    if (how !== "back") pageTurned();
    const left = Math.abs(to.x - t.curl.at.x) / Math.abs(t.end.x - t.start.x);
    if (how === "turn") await t.curl.carry(to, TURN_MS, "turn", t.start.y * 0.2);
    else await t.curl.carry(to, 220 + 480 * left);
    t.land(how === "back");
    setLies(true);
    busy.current = false;
    setLanded((n) => n + 1);
  }, []);

  const lid = useRef<HTMLDivElement>(null);
  const openCover = useCallback(async () => {
    const l = lid.current;
    const b = body.current;
    if (!l || !b || busy.current) return;
    busy.current = true;
    // Inside the cover of an open book is our first page.
    if (wide) l.querySelector(".bk-lid-back")?.append(copyOf(pagesIn(b)[0]!));
    pageTurned();
    flushSync(() => setState("opening"));
    const run = l.animate([{ transform: "rotateY(0deg)" }, { transform: "rotateY(-180deg)" }], { duration: OPEN_MS, easing: "cubic-bezier(.55,.05,.25,1)", fill: "both" });
    if (!wide) l.animate([{ opacity: 1 }, { opacity: 1, offset: 0.45 }, { opacity: 0, offset: 0.7 }, { opacity: 0 }], { duration: OPEN_MS, fill: "both" });
    await Promise.race([run.finished.catch(() => {}), wait(OPEN_MS + 400)]);
    setState("open");
    setLies(true);
    busy.current = false;
    setLanded((n) => n + 1);
  }, [wide]);

  const go = useCallback(
    (to: number) => {
      const next = pages[to];
      if (!body.current || !next) return;
      if (busy.current) {
        wish.current = next.key;
        return;
      }
      // The whole page in sight, clear of the bars above and below it.
      const seen = root.current?.getBoundingClientRect();
      const foot = body.current.getBoundingClientRect().bottom;
      if (seen && (seen.top < 64 || foot > window.innerHeight - (wide ? 0 : 60))) root.current?.scrollIntoView?.({ block: "start", behavior: "smooth" });
      // A tab tapped on a shut book opens it there.
      if (state === "shut") {
        flushSync(() => setKey(next.key));
        return void openCover();
      }
      // The other page of the same opening: nothing to turn.
      if (!canMove() || to - (to % per) === start) return setKey(next.key);
      busy.current = true;
      void settle(lift(to), "turn");
    },
    [lift, openCover, pages, per, settle, start, state, wide],
  );

  useEffect(() => {
    const k = wish.current;
    wish.current = null;
    if (k) go(pages.findIndex((p) => p.key === k));
    // Only when a sheet lands: `go` changes with every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [landed]);

  // On a phone the browser's bars slide away as you scroll, and some browsers count that as a new screen height: the book
  // keeps the height it opened with, or the page in the air and the ones under it would come apart. Turned round, it is measured again.
  useLayoutEffect(() => {
    const el = root.current;
    if (!el || wide) return;
    let across = 0;
    const measure = () => {
      if (window.innerWidth === across) return;
      across = window.innerWidth;
      el.style.removeProperty("--ph");
      const tall = body.current?.offsetHeight ?? 0;
      if (tall > 0) el.style.setProperty("--ph", `${tall}px`);
    };
    measure();
    window.addEventListener("resize", measure);
    return () => {
      window.removeEventListener("resize", measure);
      el.style.removeProperty("--ph");
    };
  }, [wide]);

  // The pages either side get their photos now, so they are there when the paper lifts.
  useEffect(() => {
    const near = [start, start + 1, start + per, start + per + 1, start - 1, start - per].flatMap((i) => pages[i]?.photos ?? []);
    warm([...near.map(thumbOf), ...near.map(printOf)]);
  }, [pages, per, start]);

  // Where the book is open, for the way back.
  useEffect(() => {
    if (state === "open") left.set(name, key);
  }, [name, key, state]);

  // The open page's tab is kept in sight on a phone, without moving the page itself.
  const tabs = useRef<HTMLOListElement>(null);
  const tabbed = pages.map((p, i) => ({ p, i })).filter(({ p }) => p.tab);
  const here = Math.max(0, tabbed.filter(({ i }) => i <= at).length - 1);
  useEffect(() => {
    const row = tabs.current;
    const tab = row?.children[here] as HTMLElement | undefined;
    if (row && tab) row.scrollTo?.({ left: tab.offsetLeft - row.offsetLeft - (row.clientWidth - tab.offsetWidth) / 2, behavior: "smooth" });
  }, [here]);

  useEffect(() => {
    const el = root.current;
    if (state !== "shut" || !el) return;
    let t: ReturnType<typeof setTimeout> | undefined;
    const io = new IntersectionObserver(
      (seen) => {
        clearTimeout(t);
        if (seen.some((s) => s.isIntersecting)) t = setTimeout(() => void openCover(), REST_MS);
      },
      // Counted from a third of the way up the screen: the book is nearly as tall as a phone.
      { rootMargin: "0px 0px -34% 0px" },
    );
    io.observe(el);
    return () => {
      clearTimeout(t);
      io.disconnect();
    };
  }, [openCover, state]);

  // Once a visit, the corner lifts by itself, to show that the page can be taken by it.
  useEffect(() => {
    if (shown || state !== "open" || !lies || start + per >= pages.length || !canMove()) return;
    const t = setTimeout(() => {
      if (busy.current) return;
      shown = true;
      busy.current = true;
      const up = lift(start + per);
      const { x, y } = up.start;
      void up.curl.carry({ x: x - 74, y: y - 58 }, 620, "turn").then(() => settle(up, "back"));
    }, 1500);
    return () => clearTimeout(t);
  }, [lies, lift, pages.length, per, settle, start, state]);

  // A page taken by hand: it follows the finger, and goes over or falls back when let go.
  const drag = useRef<{ id: number; x: number; y: number; was: number; t: number; speed: number; up: Turning | null } | null>(null);
  /** The tap that ends a drag must not open what is under the finger. */
  const dragged = useRef(false);
  const hands = {
    onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
      if (e.button !== 0 || drag.current?.up) return;
      dragged.current = false;
      drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, was: e.clientX, t: e.timeStamp, speed: 0, up: null };
    },
    onPointerMove: (e: React.PointerEvent<HTMLElement>) => {
      const d = drag.current;
      if (!d || d.id !== e.pointerId) {
        const el = look.current;
        if (!el || e.pointerType !== "mouse" || busy.current) return;
        const r = e.currentTarget.getBoundingClientRect();
        el.style.transform = `rotateX(${(((e.clientY - r.top) / r.height - 0.5) * -3).toFixed(2)}deg) rotateY(${(((e.clientX - r.left) / r.width - 0.5) * 5).toFixed(2)}deg)`;
        return;
      }
      const dx = e.clientX - d.x;
      const dy = e.clientY - d.y;
      if (!d.up) {
        if (Math.abs(dx) < STILL || Math.abs(dx) < Math.abs(dy) || busy.current || state !== "open" || !canMove()) return;
        const to = start + (dx < 0 ? per : -per);
        if (!pages[to]) return;
        busy.current = true;
        dragged.current = true;
        e.currentTarget.setPointerCapture?.(e.pointerId);
        const r = pagesIn(body.current!)[0]!.getBoundingClientRect();
        d.up = lift(to, Math.max(0.04, Math.min(0.96, (d.y - r.top) / r.height)));
      }
      const { curl, start: from, end, dir } = d.up;
      // One page fills a phone, so its edge has further to go than a thumb: it runs a little ahead.
      const span = Math.abs(end.x - from.x);
      const far = Math.max(0, Math.min(1, (-dir * dx * (wide ? 1.15 : 1.75)) / span));
      // Taken low, the corner comes up as it comes over, and taken high it comes down: that is what slants the fold.
      const lean = (from.y - curl.height / 2) * 0.42 * Math.sin(Math.PI * far);
      curl.hold({ x: from.x - dir * far * span, y: from.y + dy - lean });
      const ms = e.timeStamp - d.t;
      if (ms > 0) d.speed = 0.6 * d.speed + 0.4 * ((-(e.clientX - d.was) * dir) / ms);
      d.was = e.clientX;
      d.t = e.timeStamp;
    },
    onPointerUp: (e: React.PointerEvent<HTMLElement>) => drop(e),
    onPointerCancel: (e: React.PointerEvent<HTMLElement>) => drop(e),
    onPointerLeave: () => {
      if (look.current) look.current.style.transform = "";
    },
    onClickCapture: (e: React.MouseEvent) => {
      if (!dragged.current) return;
      dragged.current = false;
      e.preventDefault();
      e.stopPropagation();
    },
    // Photos and links would otherwise be picked up as files to drag.
    onDragStart: (e: React.DragEvent) => e.preventDefault(),
  };
  const drop = (e: React.PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    drag.current = null;
    // The click a drag ends with comes straight after it; a later one is a real tap.
    setTimeout(() => (dragged.current = false), 0);
    if (!d.up) return;
    const { curl, start: from, end } = d.up;
    const far = Math.abs(curl.at.x - from.x) / Math.abs(end.x - from.x);
    void settle(d.up, e.type !== "pointercancel" && (d.speed > FLICK || (far > OVER && d.speed > -FLICK)) ? "over" : "back");
  };

  const openPage = useCallback((k: string) => go(pages.findIndex((p) => p.key === k)), [go, pages]);
  const now = useMemo(() => ({ open: openPage, lies }), [openPage, lies]);
  const foot = open.map((p) => p.foot).find(Boolean);

  return (
    <div className={cn("bk", wide ? "is-wide" : "is-one", `is-${state}`, lies && "is-still")} ref={root}>
      <nav className="bk-tabs" aria-label="Pages of the book">
        <button type="button" className="bk-step" aria-label="Page before" disabled={start === 0} onClick={() => go(start - per)}>
          <ChevronLeft aria-hidden className="h-5 w-5" />
        </button>
        <ol ref={tabs}>
          {tabbed.map(({ p, i }, n) => (
            <li key={p.key}>
              <button type="button" className="bk-tab" aria-label={p.tab!.says} aria-current={n === here ? "page" : undefined} onClick={() => go(i)}>
                {p.tab!.label}
              </button>
            </li>
          ))}
        </ol>
        <button type="button" className="bk-step" aria-label="Page after" disabled={start + per >= pages.length} onClick={() => go(start + per)}>
          <ChevronRight aria-hidden className="h-5 w-5" />
        </button>
      </nav>
      <div className="bk-stage" {...hands}>
        <div className="bk-look" ref={look}>
          <div className="bk-body" ref={body}>
            <span className="bk-board" aria-hidden="true" />
            {[1, 2, 3, 4].map((z) => (
              <span key={z} className="bk-under" style={{ "--z": z } as React.CSSProperties} aria-hidden="true" />
            ))}
            <OpenBook value={now}>
              {open.map((p, i) => (
                <div key={p.key} className="bk-page" data-side={wide ? (i ? "right" : "left") : "one"}>
                  {p.node}
                  <span className="bk-no" aria-hidden="true">
                    {start + i + 1} of {pages.length}
                  </span>
                </div>
              ))}
            </OpenBook>
            <div className="bk-air" ref={air} />
            {state !== "open" && (
              <div className="bk-lid" ref={lid}>
                <button type="button" className="bk-cover" disabled={state !== "shut"} onClick={() => void openCover()}>
                  {cover}
                </button>
                <div className="bk-lid-back" aria-hidden="true" inert />
              </div>
            )}
          </div>
        </div>
      </div>
      <div className="bk-foot">{foot}</div>
    </div>
  );
}
