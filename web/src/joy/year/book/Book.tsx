// Our year as a real ring-bound scrapbook: a cloth cover that opens when you reach it, sheets that bend as
// they turn, and month spreads where the book lies back and the pages' pop-ups stand up.
// The pages are ordinary React content; what turns is a copy of them (turn.ts).
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { ChevronLeft, ChevronRight } from "lucide-react";

import { cn } from "@/utils/cn";
import { OpenPage } from "./open";
import { copyOf, turnSheet, type Dir } from "./turn";
import { useLook } from "./useLook";

export interface Spread {
  key: string;
  /** On its tab. */
  label: string;
  /** The tab for a screen reader. */
  says: string;
  /** Two pages in an open book, one on a flip pad. */
  pages: ReactNode[];
  /** The book lies back and its pop-ups stand up. */
  lies?: boolean;
  /** Under the book while it is open here. */
  foot?: ReactNode;
}

const TURN_MS = 1050;
const OPEN_MS = 1500;
const FOLD_MS = 280;
/** The cover rests this long before it opens, so it is seen. */
const REST_MS = 650;

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
const canMove = () => typeof IntersectionObserver === "function" && typeof Element !== "undefined" && typeof Element.prototype.animate === "function";

/** Books already opened this visit, and the spread each was left at: the way back from a month's page lands where you were. */
const left = new Map<string, string>();
let swung = false;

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

const Rings = ({ n }: { n: number }) => (
  <span className="bk-rings" aria-hidden="true">
    {Array.from({ length: n }, (_, i) => (
      <span key={i}>
        <i />
      </span>
    ))}
  </span>
);

export function Book({ name, spreads, wide, cover }: { name: string; spreads: Spread[]; wide: boolean; cover: ReactNode }) {
  const [key, setKey] = useState(() => left.get(name) ?? spreads[0]!.key);
  const [state, setState] = useState<"shut" | "opening" | "open">(() => (left.has(name) || !canMove() ? "open" : "shut"));
  const [up, setUp] = useState(state === "open");
  const stage = useRef<HTMLDivElement>(null);
  const world = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const busy = useRef(false);
  /** The page tapped while a sheet was still in the air: the book turns there when it lands. */
  const wish = useRef<string | null>(null);
  const [landed, setLanded] = useState(0);

  // A phone turned on its side changes what the spreads are; the same place may have another name.
  const at = Math.max(0, spreads.findIndex((s) => s.key === key));
  const spread = spreads[at]!;
  const lies = !!spread.lies && state === "open";

  /** The first pop-up spread of a visit is swung once, to show that it can be. */
  const swing = useRef<(x: number, y: number) => void>(() => {});
  const showOff = useCallback(() => {
    if (swung) return;
    swung = true;
    for (const [ms, y] of [[700, 20], [1500, -16], [2300, 0]] as const) setTimeout(() => swing.current(0, y), ms);
  }, []);

  const openCover = useCallback(async () => {
    const b = body.current;
    const c = b?.querySelector<HTMLElement>(":scope > .bk-cover");
    if (!b || !c || busy.current) return;
    busy.current = true;
    const front = copyOf(c);
    const pages = pagesIn(b);
    const box = boxOf(pages[pages.length - 1]!);
    const back = wide ? copyOf(pages[0]!) : null;
    flushSync(() => setState("opening"));
    await turnSheet({ body: b, bind: wide ? "side" : "top", dir: "next", front, back, box, ms: OPEN_MS });
    setState("open");
    setUp(true);
    busy.current = false;
    setLanded((n) => n + 1);
  }, [wide]);

  const go = useCallback(
    async (to: number) => {
      const b = body.current;
      if (!b || !spreads[to]) return;
      if (busy.current) {
        wish.current = spreads[to].key;
        return;
      }
      // A tab tapped on a shut book opens it there.
      if (state === "shut") {
        flushSync(() => setKey(spreads[to]!.key));
        stage.current?.scrollIntoView({ block: "start", behavior: "smooth" });
        return void openCover();
      }
      if (to === at) return;
      busy.current = true;
      const next = spreads[to];
      try {
        if (!canMove()) {
          setKey(next.key);
          setUp(true);
          return;
        }
        if (spread.lies) {
          setUp(false);
          await wait(FOLD_MS);
        }
        const dir: Dir = to > at ? "next" : "prev";
        const old = pagesIn(b);
        const copies = old.map(copyOf);
        flushSync(() => {
          setUp(false);
          setKey(next.key);
        });
        stage.current?.scrollIntoView({ block: "start", behavior: "smooth" });
        const now = pagesIn(b);
        const last = now.length - 1;
        // The sheet between the two places: its face lies on the last page, its back on the first.
        const front = dir === "next" ? copies[copies.length - 1]! : copyOf(now[last]!);
        const back = !wide ? null : dir === "next" ? copyOf(now[0]!) : copies[0]!;
        // The page the sheet will land on keeps its old face until it does.
        const landing = dir === "prev" ? last : wide ? 0 : -1;
        const release = landing >= 0 ? hold(b, copies[Math.min(landing, copies.length - 1)]!, now[landing]!) : () => {};
        await turnSheet({ body: b, bind: wide ? "side" : "top", dir, front, back, box: boxOf(now[last]!), ms: TURN_MS });
        release();
        setUp(true);
        if (next.lies) showOff();
      } finally {
        busy.current = false;
        setLanded((n) => n + 1);
      }
    },
    [at, openCover, showOff, spread.lies, spreads, state, wide],
  );

  useEffect(() => {
    const k = wish.current;
    wish.current = null;
    if (k) void go(spreads.findIndex((s) => s.key === k));
    // Only when a sheet lands: `go` changes with every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [landed]);

  // The open page's tab is kept in sight on a phone, without moving the page itself.
  const tabs = useRef<HTMLOListElement>(null);
  useEffect(() => {
    const row = tabs.current;
    const tab = row?.children[at] as HTMLElement | undefined;
    if (row && tab) row.scrollTo?.({ left: tab.offsetLeft - row.offsetLeft - (row.clientWidth - tab.offsetWidth) / 2, behavior: "smooth" });
  }, [at]);

  // Where the book is open, for the way back.
  useEffect(() => {
    if (state === "open") left.set(name, spread.key);
  }, [name, spread.key, state]);

  const { look, hands } = useLook(world, { lies, onFlick: (by) => void go(at + by) });
  useEffect(() => {
    swing.current = look;
  }, [look]);

  const openPage = useCallback((k: string) => void go(spreads.findIndex((s) => s.key === k)), [go, spreads]);

  useEffect(() => {
    const el = stage.current;
    if (state !== "shut" || !el) return;
    let t: ReturnType<typeof setTimeout> | undefined;
    const io = new IntersectionObserver(
      (seen) => {
        clearTimeout(t);
        if (seen.some((s) => s.isIntersecting)) t = setTimeout(() => void openCover(), REST_MS);
      },
      // Counted from a third of the way up the screen: the book is taller than a phone.
      { rootMargin: "0px 0px -34% 0px" },
    );
    io.observe(el);
    return () => {
      clearTimeout(t);
      io.disconnect();
    };
  }, [openCover, state]);

  return (
    <div className={cn("bk", wide ? "is-wide" : "is-pad", `is-${state}`, lies && "is-lying", up && lies && "is-up")}>
      <nav className="bk-tabs" aria-label="Pages of the book">
        <button type="button" className="bk-step" aria-label="Page before" disabled={at === 0} onClick={() => void go(at - 1)}>
          <ChevronLeft aria-hidden className="h-5 w-5" />
        </button>
        <ol ref={tabs}>
          {spreads.map((s, i) => (
            <li key={s.key}>
              <button type="button" className="bk-tab" aria-label={s.says} aria-current={i === at ? "page" : undefined} onClick={() => void go(i)}>
                {s.label}
              </button>
            </li>
          ))}
        </ol>
        <button type="button" className="bk-step" aria-label="Page after" disabled={at === spreads.length - 1} onClick={() => void go(at + 1)}>
          <ChevronRight aria-hidden className="h-5 w-5" />
        </button>
      </nav>
      <div className="bk-stage" ref={stage} {...hands}>
        <div className="bk-tilt">
          <div className="bk-look" ref={world}>
            <div className="bk-body" ref={body}>
              <span className="bk-board" aria-hidden="true" />
              {[1, 2, 3, 4].map((z) => (
                <span key={z} className="bk-under" style={{ "--z": z } as React.CSSProperties} aria-hidden="true" />
              ))}
              {spread.pages.map((p, i) => (
                <div key={`${spread.key} ${i}`} className="bk-page" data-side={wide ? (i ? "right" : "left") : "one"}>
                  <OpenPage value={openPage}>{p}</OpenPage>
                </div>
              ))}
              <Rings n={wide ? 22 : 11} />
              {state === "shut" && (
                <button type="button" className="bk-cover" onClick={() => void openCover()}>
                  {cover}
                </button>
              )}
            </div>
          </div>
        </div>
      </div>

      {spread.foot && <div className="bk-foot">{spread.foot}</div>}
    </div>
  );
}
