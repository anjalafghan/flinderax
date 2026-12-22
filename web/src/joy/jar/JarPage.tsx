/* eslint-disable react-hooks/refs, react-hooks/set-state-in-effect --
   an imperative page: the latest-value refs, the sim state and the one-time capability probes are deliberate. */
// The jar page: Joy's decide.html / pick_card.html / planned.html as React.
//
// This file owns the requests and the choreography; the pieces are elsewhere:
//   physics.ts / JarCanvas.tsx  the slip simulation and the glass
//   Sentence.tsx / form.ts      the filter sentence and the forms it becomes
//   PickCard.tsx / peeks.ts     the drawn slip, the stamp, the note, peek counting
//   swipe.ts / drag.ts          the swipe rules and the pointer plumbing
//   DayPlanView.tsx             the next date's plan
//   motion.ts / HeartLayer.tsx  Joy's spring presets and the hearts
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Link } from "react-router-dom";
import "./jar-scope.css";
import { jarApi, type DecideView, type PickCard } from "./api";
import { makeEarly, onJarPage } from "./early";
import { createChoreo } from "./choreo";
import DayPlanView from "./DayPlanView";
import { attachDrag, attachPress } from "./drag";
import { RegularCard } from "../regulars/RegularCard";
import { CloseOut } from "./CloseOut";
import {
  applyRelax,
  EMPTY_FILTERS,
  filtersToForm,
  putBackForm,
  stampDate,
  type Filters,
  type PickForm,
} from "./form";
import { burst } from "@/motion/fx";
import { unfold } from "@/motion/paperfold";
import { celebrate, erupt, openStage, type Stage } from "./stage";
import { Prize } from "./Prize";
import type { SceneDef } from "../keepsakes/scene-types";
import { sceneFor } from "../keepsakes/scene-find";
import HeartLayer, { type HeartHandle } from "./HeartLayer";
import JarCanvas, { type JarHandle } from "./JarCanvas";
import { buzz, finish, pose, reduced, set, springs, to } from "./motion";
import { NoteView, SlipView, type CardActions } from "./PickCard";
import { PlanDialog } from "../components/PlanDialog";
import Sentence from "./Sentence";
import { setJarHead } from "@/layout/jarHead";
import { magnitude, newShake, shakeStep } from "./shake";
import { dragPose, MOST, swipeOutcome } from "./swipe";

/** Opened on the jar: its data is asked for now, beside the couple check, not after it (item 8). */
const firstJar = makeEarly(jarApi.jar, onJarPage());

type View =
  | { kind: "none"; key: number }
  | { kind: "card" | "done" | "note"; key: number; card: PickCard };

const blankCard = (message: string): PickCard => ({
  activity: null,
  message,
  relax_label: "",
  relax: null,
  done: false,
  stamp_date: "",
  pairs: [],
  why: [],
  budget_note: "",
  paired: null,
  state: null,
  can_surprise: false,
  partner: "",
  surprise: false,
  history_ids: "",
  share_text: "",
  wa_url: "",
  middle: false,
  when: "",
  start: "",
  when_label: "",
  plan_line: "",
  route: [],
  route_note: "",
  plan: null,
});

/** The folded note in the air, by the slip's own kind: brighter than the paper it becomes. */
const FLY: Record<string, string> = { home: "#FFD479", apart: "#C3B1F5", local: "#FFA98F", day_trip: "#9ADBA6", travel: "#93C5FD" };

const TAUGHT = "joy.swipe-taught";
const taught = () => {
  try {
    return Number(localStorage.getItem(TAUGHT) || 0);
  } catch {
    return 2;
  }
};
const finished = (a: Animation) =>
  a.finished.then(
    () => undefined,
    () => undefined,
  );

/** iOS asks before motion events flow; other browsers have no `requestPermission`. */
type MotionWithPermission = typeof DeviceMotionEvent & {
  requestPermission?: () => Promise<string>;
};

export default function JarPage() {
  const [data, setData] = useState<DecideView | null>(null);
  const [error, setError] = useState(false);
  const [filters, setFilters] = useState<Filters>(EMPTY_FILTERS);
  const [matchIds, setMatchIds] = useState<number[] | null>(null);
  const [counter, setCounter] = useState<{
    count: number;
    total: number;
  } | null>(null);
  const [view, setView] = useState<View>({ kind: "none", key: 0 });
  const [busy, setBusy] = useState(false);
  const [arriving, setArriving] = useState(false);
  /** The keepsake a date just kept will bring home, shown off once over the stamp. */
  const [prize, setPrize] = useState<SceneDef | null>(null);
  const [shakeOn, setShakeOn] = useState(false);
  const [shakeLabel, setShakeLabel] = useState("or shake your phone");
  const [shakeAvailable, setShakeAvailable] = useState(false);
  const [planning, setPlanning] = useState(false);
  /** The day picked for the stamped card, keyed to that card so a new card starts unplanned. */
  const [planned, setPlanned] = useState<{ key: number; label: string } | null>(
    null,
  );

  const rootRef = useRef<HTMLDivElement>(null);
  const pickRef = useRef<HTMLDivElement>(null);
  const jarEl = useRef<HTMLDivElement>(null);
  const jar = useRef<JarHandle>(null);
  const hearts = useRef<HeartHandle>(null);
  const ghosts = useRef<HTMLDivElement>(null);
  const tagRef = useRef<HTMLParagraphElement>(null);
  const tagN = useRef<HTMLSpanElement>(null);

  const choreo = useMemo(() => createChoreo(), []);
  const stage = useRef<Stage | null>(null);
  const shows = useRef(0);
  const lock = useRef(false); // set synchronously: state is too late for a double tap
  const keyRef = useRef(0);
  const viewRef = useRef(view);
  viewRef.current = view;
  const filtersRef = useRef(filters);
  filtersRef.current = filters;
  const touched = useRef(false);
  const matchDelay = useRef(60);
  const seq = useRef(0);
  const timers = useRef<ReturnType<typeof setTimeout>[]>([]);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    const pending = timers.current;
    return () => {
      alive.current = false;
      stage.current?.off();
      choreo.dispose();
      pending.forEach(clearTimeout);
    };
  }, [choreo]);

  /* ── load the jar ──────────────────────────────────────── */
  const load = useCallback(() => {
    setError(false);
    // The first load takes the answer asked for when this code loaded; later ones ask afresh.
    firstJar()
      .then((d) => {
        if (!alive.current) return;
        setData(d);
        setFilters((f) =>
          f === EMPTY_FILTERS
            ? {
                ...EMPTY_FILTERS,
                when:
                  d.whens.find((w) => w.selected)?.value ??
                  d.whens[0]?.value ??
                  "",
              }
            : f,
        );
      })
      .catch(() => alive.current && setError(true));
  }, []);
  useEffect(load, [load]);

  /** After a Plan B swap: fetch the plan again, but keep the pile in the jar as it is. */
  const reload = useCallback(() => {
    jarApi
      .jar()
      .then((fresh) => {
        if (!alive.current) return;
        setData((prev) => (prev ? { ...fresh, slips: prev.slips } : fresh));
        setView((v) => {
          if (v.kind !== "done" || !fresh.next_plan) return v;
          const mine = v.card.history_ids
            .split(",")
            .includes(String(fresh.next_plan.history_id));
          return mine
            ? { ...v, card: { ...v.card, plan: fresh.next_plan } }
            : v;
        });
      })
      .catch(() => undefined);
  }, []);

  /* ── the live "N slips could happen" counter ───────────── */
  useEffect(() => {
    if (!data || !touched.current) return;
    const t = setTimeout(async () => {
      const mine = ++seq.current;
      try {
        const j = await jarApi.match(filtersToForm(filters, false));
        if (mine !== seq.current || !alive.current) return; // a newer answer is on its way
        setMatchIds(j.ids);
        setCounter({ count: j.count, total: j.total });
      } catch {
        /* session expired or offline: the jar just stays as it is */
      }
    }, matchDelay.current);
    return () => clearTimeout(t);
  }, [filters, data]);

  const shownCount = counter ? counter.count : (data?.count ?? 0);
  const prevCount = useRef(shownCount);
  useEffect(() => {
    if (prevCount.current === shownCount) return;
    prevCount.current = shownCount;
    if (reduced()) return;
    tagRef.current?.animate(
      [
        { transform: "rotate(4deg)" },
        { transform: "rotate(10deg)" },
        { transform: "rotate(1deg)" },
        { transform: "rotate(5deg)" },
        { transform: "rotate(4deg)" },
      ],
      { duration: 700, easing: "ease-out" },
    );
    tagN.current?.animate(
      [
        { transform: "translateY(-6px)", opacity: 0 },
        { transform: "none", opacity: 1 },
      ],
      { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" },
    );
  }, [shownCount]);

  // The chrome around the jar (title, sidebar count, whose turn) reads these while the jar is open.
  useEffect(() => {
    if (!data) return;
    setJarHead({
      couple: data.couple,
      slips: data.count,
      turn: data.turn_name ? (data.my_turn ? `Your turn, ${data.me_name}` : `${data.turn_name}'s turn`) : null,
    });
  }, [data]);
  useEffect(() => () => setJarHead(null), []);

  const change = useCallback((patch: Partial<Filters>, slow = false) => {
    touched.current = true;
    matchDelay.current = slow ? 200 : 60;
    setFilters((f) => ({ ...f, ...patch }));
  }, []);

  /* ── choreography ──────────────────────────────────────── */
  const pickEl = () => pickRef.current;
  const hold = () => {
    const p = pickEl();
    if (!p) return;
    p.style.setProperty("--hold", `${p.offsetHeight}px`);
    p.classList.add("is-holding");
  };
  const release = () => {
    const p = pickEl();
    if (!p) return;
    p.classList.remove("is-holding");
    p.style.removeProperty("--hold");
  };
  const unlock = () => {
    stage.current?.off();
    stage.current = null;
    release();
    lock.current = false;
    setArriving(false);
    setBusy(false);
  };
  const focusTitle = () =>
    pickEl()
      ?.querySelector<HTMLElement>(".j-slip-title")
      ?.focus({ preventScroll: true });

  /** The slip folds and drops back into the jar. */
  const foldAway = (old: HTMLElement): Promise<void> => {
    const host = ghosts.current;
    const h = jar.current;
    const id = Number(old.dataset.id) || 0;
    if (!host || !h) return Promise.resolve();
    const r = old.getBoundingClientRect();
    const g = old.cloneNode(true) as HTMLElement;
    g.querySelectorAll("[id]").forEach((n) => n.removeAttribute("id"));
    g.removeAttribute("aria-labelledby");
    g.classList.add("ghost");
    g.setAttribute("aria-hidden", "true");
    g.inert = true;
    Object.assign(g.style, {
      left: `${r.left}px`,
      top: `${r.top}px`,
      width: `${r.width}px`,
      height: `${r.height}px`,
    });
    host.appendChild(g);
    old.classList.add("is-leaving");
    old.inert = true;
    const done = () => {
      g.remove();
      if (id) h.dropIn(id);
    };
    if (reduced())
      return finished(
        choreo.track(
          g.animate([{ opacity: 1 }, { opacity: 0 }], {
            duration: 150,
            fill: "forwards",
          }),
        ),
      ).then(done);
    const cover = document.createElement("div");
    cover.className = "slip-cover";
    g.appendChild(cover);
    const m = h.mouth();
    if (!m) {
      done();
      return Promise.resolve();
    }
    const dx = m.x - (r.left + r.width / 2);
    const dy = m.y - r.top;
    const base = getComputedStyle(old).transform;
    const start = base && base !== "none" ? base : "none";
    choreo.track(
      cover.animate(
        [{ opacity: 0 }, { opacity: 1, offset: 0.35 }, { opacity: 1 }],
        { duration: 480, fill: "forwards" },
      ),
    );
    const a = choreo.track(
      g.animate(
        [
          { transform: start, opacity: 1 },
          {
            transform: "translateY(-6px) scale(1, .07) rotate(-1.5deg)",
            offset: 0.38,
            opacity: 1,
          },
          {
            transform: `translate(${dx}px, ${dy - 46}px) scale(${34 / r.width}, ${14 / r.height}) rotate(10deg)`,
            offset: 0.78,
            opacity: 1,
          },
          {
            transform: `translate(${dx}px, ${dy + 14}px) scale(${30 / r.width}, ${12 / r.height}) rotate(24deg)`,
            opacity: 0,
          },
        ],
        { duration: 480, easing: "cubic-bezier(.45,0,.3,1)", fill: "forwards" },
      ),
    );
    choreo.later(() => h.jostle(0.35), 420);
    return finished(a).then(done);
  };

  /** Once a slip has arrived: let go of the lock, move focus to the title, teach the swipe. */
  const ready = (el: HTMLElement, teach: boolean) => {
    jar.current?.openLid(false);
    unlock();
    focusTitle();
    if (!teach || reduced() || taught() >= 2 || el.dataset.kind !== "card")
      return;
    try {
      localStorage.setItem(TAUGHT, String(taught() + 1));
    } catch {
      /* fine */
    }
    const canBack = !!el.querySelector(".slip-actions .btn-ink");
    timers.current.push(
      setTimeout(async () => {
        if (
          !el.isConnected ||
          rootRef.current?.classList.contains("m-dragging") ||
          lock.current
        )
          return;
        await to(el, { x: 20, r: 0.5, config: { tension: 200, friction: 16 } });
        await to(el, {
          x: canBack ? -16 : 0,
          r: canBack ? -0.4 : 0,
          config: { tension: 200, friction: 16 },
        });
        to(el, { x: 0, r: 0, config: springs.snap });
      }, 650),
    );
  };

  /** One slip rises out of the mouth and unfolds into the card. */
  const arrive = (el: HTMLElement, card: PickCard) => {
    const h = jar.current;
    const p = pickEl();
    const cover = el.querySelector<HTMLElement>(".slip-cover");
    if (!h || !p) return ready(el, true);
    const id = card.activity?.id ?? 0;
    const setting = card.activity?.setting_key ?? "local";
    const from = h.takeOut(id, setting) ?? { x: 120, y: 80, a: 0, setting };
    if (reduced()) {
      release();
      if (cover)
        choreo.track(
          cover.animate([{ opacity: 1 }, { opacity: 0 }], {
            duration: 150,
            fill: "forwards",
          }),
        );
      void finished(
        choreo.track(
          el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150 }),
        ),
      ).then(() => ready(el, true));
      return;
    }
    const big = shows.current === 0;
    shows.current += 1;
    // The first draw of a visit is the whole show; the next ones are quicker.
    const speed = big ? 1 : 0.62;
    const p0 = h.at(from.x, from.y);
    const pm = h.mouth();
    const held = p.classList.contains("is-holding")
      ? parseFloat(p.style.getPropertyValue("--hold")) || 0
      : 0;
    release();
    const overlap = -parseFloat(getComputedStyle(p).marginTop) || 0;
    const startH = held || Math.max(0, overlap - 14);
    const endH = p.offsetHeight;
    const flight = 760 * speed;
    const fly = document.createElement("div");
    if (p0 && pm) {
      stage.current?.beam(pm.x, pm.y);
      erupt(pm.x, pm.y, big);
      buzz(big ? [14, 40, 22] : 12);
      fly.className = "note-fly";
      fly.style.setProperty("--fly", FLY[from.setting] ?? FLY.local!);
      const note = document.createElement("i");
      fly.appendChild(note);
      ghosts.current?.appendChild(fly);
      const r = el.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = Math.min(r.top + 60, innerHeight * 0.62);
      const at = (x: number, y: number, k: number) => `translate(${x}px, ${y}px) scale(${k})`;
      const peak = Math.max(90, pm.y - 130);
      choreo.track(
        fly.animate(
          [
            { transform: at(p0.x, p0.y, 0.4) },
            { transform: at(pm.x, pm.y, 0.55), offset: 0.2, easing: "cubic-bezier(.1,.7,.3,1)" },
            { transform: at((pm.x + cx) / 2, peak, 1.25), offset: 0.58, easing: "cubic-bezier(.6,0,.7,.6)" },
            { transform: at(cx, cy, 1.9), opacity: 1, offset: 0.97 },
            { transform: at(cx, cy, 2), opacity: 0 },
          ],
          { duration: flight, fill: "forwards" },
        ),
      );
      choreo.track(
        note.animate(
          [{ transform: "rotate3d(1,.4,.2,0deg)" }, { transform: "rotate3d(1,.4,.2,720deg)" }],
          { duration: flight, easing: "cubic-bezier(.2,.6,.4,1)", fill: "forwards" },
        ),
      );
    }
    choreo.track(
      p.animate(
        [
          { height: `${startH}px` },
          { height: `${startH}px`, offset: 0.55, easing: "cubic-bezier(.3,.7,.2,1)" },
          { height: `${endH}px` },
        ],
        { duration: flight + 520 * speed },
      ),
    );
    if (cover) cover.style.visibility = "hidden"; // React owns it: hidden, never removed
    // Beside the real card, so its copies take the same paper and colours.
    const folded = unfold(el, p.closest<HTMLElement>(".jar-page") ?? p, { delay: flight * 0.9, speed, tint: FLY[from.setting] ?? FLY.local! });
    folded?.animations.forEach((a) => choreo.track(a));
    void (folded ? folded.done : choreo.wait(flight)).then(() => {
      fly.remove();
      if (!alive.current) return;
      if (big) {
        const r = el.getBoundingClientRect();
        burst({ x: r.left + r.width / 2, y: r.top + 20, n: 22, colors: ["#FFF1C9", "#FFFFFF"], kinds: ["spark"], power: 420, spread: 85, size: 7, gravity: 300, life: 0.6 });
      }
      ready(el, true);
    });
  };

  const noteArrives = (el: HTMLElement) => {
    jar.current?.openLid(false);
    release();
    if (reduced())
      return void finished(
        choreo.track(
          el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150 }),
        ),
      ).then(unlock);
    void finished(
      choreo.track(
        el.animate(
          [
            { transform: "translateY(-14px) rotate(-2deg)", opacity: 0 },
            { transform: "rotate(1.2deg)", opacity: 1 },
          ],
          { duration: 420, easing: "cubic-bezier(.34,1.56,.64,1)" },
        ),
      ),
    ).then(unlock);
  };

  /** The vermilion stamp thumps on, the phone buzzes, a few hearts fly. */
  const stampIt = (el: HTMLElement) => {
    const stamp = el.querySelector<HTMLElement>(".stamp");
    const end = () => {
      unlock();
      focusTitle();
    };
    if (!stamp) return end();
    const land = () => {
      buzz(12);
      const sr = stamp.getBoundingClientRect();
      hearts.current?.burst(sr.left + sr.width / 2, sr.top + sr.height / 2);
      if (ghosts.current) celebrate(ghosts.current, sr.left + sr.width / 2, sr.top + sr.height / 2);
      if (!reduced())
        rootRef.current?.querySelector(".jar-main")?.animate(
          [{ transform: "none" }, { transform: "translate(-7px, 5px)" }, { transform: "translate(6px, -4px)" }, { transform: "translate(-3px, 2px)" }, { transform: "none" }],
          { duration: 260 },
        );
      if (!reduced()) {
        set(el, { y: 4 });
        choreo.trackSpring(to(el, { y: 0, config: springs.boing }), () =>
          finish(el),
        );
      }
    };
    if (reduced()) {
      land();
      void finished(
        choreo.track(
          stamp.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150 }),
        ),
      ).then(end);
      return;
    }
    // The button is at the foot of a long card: bring the stamp's place into view before it lands.
    const box = stamp.getBoundingClientRect();
    if (box.top < 90 || box.bottom > innerHeight - 120) {
      const y = scrollY + box.top - innerHeight * 0.3;
      window.scrollTo({ top: Math.max(0, y), behavior: "instant" });
    }
    set(stamp, { x: 24, y: -150, s: 4.2, r: -26, o: 0 });
    const thump = to(stamp, {
      x: 0,
      y: 0,
      s: 1,
      r: 0,
      o: 1,
      config: { tension: 420, friction: 21 },
    });
    choreo.trackSpring(thump, () => finish(stamp));
    choreo.later(land, 170);
    // The boing rings for a while: don't hold the buttons for all of it.
    void Promise.race([thump, choreo.wait(700)])
      .then(() => choreo.wait(300))
      .then(end);
  };

  useLayoutEffect(() => {
    const v = viewRef.current;
    if (v.kind === "none") return;
    const el = pickEl()?.firstElementChild as HTMLElement | null;
    if (!el) return unlock();
    if (v.kind === "card") arrive(el, v.card);
    else if (v.kind === "done") stampIt(el);
    else noteArrives(el);
  }, [view.key]); // eslint-disable-line react-hooks/exhaustive-deps

  /* ── requests ──────────────────────────────────────────── */
  const show = (kind: "card" | "done" | "note", card: PickCard) => {
    setArriving(true);
    setView({ kind, key: ++keyRef.current, card });
  };

  /** Draw, put back, or relax: all post a form to /pick and bring the answer out of the jar. */
  const draw = async (
    form: PickForm,
    _how: "draw" | "putback" | "relax",
    relaxTo?: Filters,
  ) => {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    const h = jar.current;
    if (relaxTo) {
      touched.current = true;
      matchDelay.current = 0;
      setFilters(relaxTo);
    }
    const glass = jarEl.current;
    if (glass) {
      const top = glass.getBoundingClientRect().top;
      if (top < 40 || top > innerHeight * 0.5)
        glass.scrollIntoView({
          block: "start",
          behavior: reduced() ? "auto" : "smooth",
        });
    }
    const old = pickEl()?.firstElementChild as HTMLElement | null;
    if (old) {
      hold();
      void foldAway(old);
    }
    if (!reduced() && ghosts.current) stage.current = openStage(ghosts.current);
    h?.openLid(true);
    h?.shake();
    if (shows.current === 0 && !reduced()) {
      buzz([8, 60, 8, 60, 14]);
      choreo.later(() => h?.shake(), 330);
      choreo.later(() => h?.jostle(1), 330);
    }
    try {
      const [card] = await Promise.all([
        jarApi.pick(form),
        choreo.wait(reduced() ? 0 : shows.current === 0 ? 680 : 340),
      ]);
      if (!alive.current) return;
      if (card.activity) {
        show("card", card);
      } else show("note", card);
    } catch {
      if (!alive.current) return;
      show("note", blankCard("The lid stuck for a second. Try that again?"));
    }
  };

  const accept = async (o: { with?: string; surprise?: boolean }) => {
    const v = viewRef.current;
    if (lock.current || v.kind !== "card" || !v.card.activity) return;
    lock.current = true;
    setBusy(true);
    try {
      const card = await jarApi.accept(v.card.activity.id, {
        ...o,
        when: v.card.when,
        start: v.card.start,
      });
      if (!alive.current) return;
      show("done", { ...card, stamp_date: stampDate(card.stamp_date) });
      buzz([10, 60, 16]);
      // Never for a surprise: the shape alone could give it away.
      const kept = v.card.activity;
      if (!reduced() && !card.surprise && !o.surprise) setPrize(sceneFor(kept.title, (kept.times_done ?? 0) + 1));
    } catch {
      if (!alive.current) return;
      show("note", blankCard("The stamp stuck for a second. Try that again?"));
    }
  };

  const backToJar = () => {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    const old = pickEl()?.firstElementChild as HTMLElement | null;
    hold();
    jar.current?.openLid(true);
    void (old ? foldAway(old) : Promise.resolve()).then(() => {
      if (!alive.current) return;
      jar.current?.openLid(false);
      setView({ kind: "none", key: ++keyRef.current });
      unlock();
      rootRef.current
        ?.querySelector<HTMLElement>("#draw")
        ?.focus({ preventScroll: true });
    });
  };

  const drawNow = (middle = false) =>
    draw(filtersToForm(filtersRef.current, middle), "draw");

  const actions: CardActions = {
    accept,
    putBack: (reason) => {
      const v = viewRef.current;
      if (v.kind === "card" && v.card.state)
        void draw(putBackForm(v.card.state, reason), "putback");
    },
    relax: () => {
      const v = viewRef.current;
      if (v.kind === "note" && v.card.relax)
        void draw(
          v.card.relax,
          "relax",
          applyRelax(filtersRef.current, v.card.relax),
        );
    },
    back: backToJar,
    planSwapped: reload,
    pickDay: () => setPlanning(true),
  };
  const actionsRef = useRef(actions);
  actionsRef.current = actions;
  const drawRef = useRef(drawNow);
  drawRef.current = drawNow;

  /* ── pointer plumbing: press squash, swipe, shake the jar, tap to skip ── */
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const offs: (() => void)[] = [];

    offs.push(
      attachPress(
        root,
        ".btn, .j-chip, .share",
        (el, down) =>
          void to(
            el,
            down
              ? { s: 0.93, config: springs.press }
              : { s: 1, config: springs.boing },
          ),
      ),
    );

    // The drawn slip: swipe right for "It's a date", left to put it back.
    offs.push(
      attachDrag(root, {
        sel: '#pick > .j-slip[data-kind="card"]',
        ok: (el) => !lock.current && !el.classList.contains("is-arriving"),
        start: (d) => pose(d.el).stop(),
        move: (d) => {
          const v = viewRef.current;
          const can = v.kind === "card" && true;
          const p = dragPose(d.dx, can);
          set(d.el, p);
        },
        end: (d, cancelled) => {
          const v = viewRef.current;
          if (v.kind !== "card")
            return void to(d.el, {
              x: 0,
              y: 0,
              r: 0,
              s: 1,
              config: springs.snap,
            });
          const out = swipeOutcome({
            dx: d.dx,
            vx: d.vx,
            canYes: true,
            canBack: true,
            cancelled,
          });
          if (out === "yes") {
            void to(d.el, { x: 0, y: 0, r: 0, s: 1, config: springs.snap });
            void actionsRef.current.accept({});
          } else if (out === "back") {
            void to(d.el, {
              x: -MOST,
              r: -0.6,
              s: 0.94,
              config: springs.quick,
            });
            actionsRef.current.putBack();
          } else
            void to(d.el, { x: 0, y: 0, r: 0, s: 1, config: springs.snap });
        },
      }),
    );

    // Grab the jar and shake it side to side: three quick back-and-forths and it gives up a slip.
    let flips = 0;
    let dir = 0;
    let last = 0;
    offs.push(
      attachDrag(root, {
        sel: "#jar",
        ok: () => !lock.current,
        start: () => {
          flips = 0;
          dir = 0;
          last = performance.now();
        },
        move: (d) => {
          const el = jarEl.current;
          if (!el) return;
          const x = Math.max(-38, Math.min(38, d.dx * 0.45));
          set(el, { x, r: x / 3 });
          const now = performance.now();
          const s = Math.sign(d.vx);
          if (Math.abs(d.vx) > 0.35 && s !== 0 && s !== dir) {
            if (dir !== 0) {
              flips = now - last < 600 ? flips + 1 : 1;
              last = now;
              jar.current?.jostle(0.8);
              buzz(6);
            }
            dir = s;
          }
        },
        end: () => {
          const el = jarEl.current;
          if (el) void to(el, { x: 0, r: 0, config: springs.boing });
          if (flips >= 3 && !lock.current) void drawRef.current(false);
        },
      }),
    );

    // A tap or a key skips any hero animation to its end state; the click after it is swallowed.
    let swallowUntil = 0;
    const down = () => {
      if (lock.current && choreo.animating()) {
        choreo.skip();
        swallowUntil = performance.now() + 700;
      }
    };
    const click = (e: MouseEvent) => {
      if (performance.now() < swallowUntil) {
        e.preventDefault();
        e.stopPropagation();
        swallowUntil = 0;
      }
    };
    const key = (e: KeyboardEvent) => {
      if (lock.current && choreo.animating() && !e.metaKey && !e.ctrlKey) {
        choreo.skip();
        if (e.key === "Enter" || e.key === " ") e.preventDefault();
      }
    };
    root.addEventListener("pointerdown", down, true);
    root.addEventListener("click", click, true);
    root.addEventListener("keydown", key, true);
    return () => {
      offs.forEach((f) => f());
      root.removeEventListener("pointerdown", down, true);
      root.removeEventListener("click", click, true);
      root.removeEventListener("keydown", key, true);
    };
  }, [choreo]);

  /* ── shake your phone to draw (progressive extra) ──────── */
  useEffect(() => {
    const coarse =
      typeof matchMedia === "function" &&
      matchMedia("(pointer: coarse)").matches;
    // iOS only delivers motion events on secure origins (https or localhost).
    if (!coarse || !window.isSecureContext || !("DeviceMotionEvent" in window))
      return;
    setShakeAvailable(true);
    let saved = false;
    try {
      saved = localStorage.getItem("joy.shake") === "1";
    } catch {
      /* private mode */
    }
    const needsPermission =
      typeof (DeviceMotionEvent as MotionWithPermission).requestPermission === "function";
    if (saved && !needsPermission) setShakeOn(true);
  }, []);

  useEffect(() => {
    if (!shakeOn) {
      setShakeLabel((l) =>
        l === "shake to draw is on" ? "or shake your phone" : l,
      );
      return;
    }
    setShakeLabel("shake to draw is on");
    let s = newShake();
    const onMotion = (ev: DeviceMotionEvent) => {
      const r = shakeStep(s, magnitude(ev), performance.now(), lock.current);
      s = r.state;
      if (r.jiggle) jar.current?.jostle(r.jiggle);
      if (r.draw) void drawRef.current(false);
    };
    addEventListener("devicemotion", onMotion);
    return () => removeEventListener("devicemotion", onMotion);
  }, [shakeOn]);

  const toggleShake = async () => {
    if (shakeOn) {
      setShakeOn(false);
      try {
        localStorage.removeItem("joy.shake");
      } catch {
        /* fine */
      }
      return;
    }
    try {
      const req = (DeviceMotionEvent as MotionWithPermission).requestPermission;
      if (typeof req === "function" && (await req()) !== "granted")
        return void setShakeLabel("motion is off, tap Draw instead");
      setShakeOn(true);
      try {
        localStorage.setItem("joy.shake", "1");
      } catch {
        /* fine */
      }
    } catch {
      setShakeAvailable(false);
    }
  };

  /* ── render ────────────────────────────────────────────── */
  const rootProps = {
    ref: rootRef,
    className: "m-on",
    style: { overflowX: "clip" as const },
  };

  if (!data) {
    return (
      <div {...rootProps}>
        <div className="jar-main">
          {error ? (
            <div className="note" role="alert">
              <p className="note-text">The jar wouldn't open.</p>
              <button className="btn btn-stamp" type="button" onClick={load}>
                Try again
              </button>
            </div>
          ) : (
            <div className="jar-loading" role="status">
              <svg viewBox="0 0 60 76" aria-hidden="true" focusable="false">
                <rect x="14" y="3" width="32" height="9" rx="3" />
                <path d="M18 12v6c-7 3-11 9-11 17v28c0 6 5 10 11 10h24c6 0 11-4 11-10V35c0-8-4-14-11-17v-6" />
              </svg>
              <p>Opening the jar…</p>
            </div>
          )}
        </div>
      </div>
    );
  }

  const v = data;
  const empty = v.count === 0;
  const plan = v.next_plan;
  let cardNode: ReactNode = null;
  if (view.kind === "note") {
    cardNode = <NoteView card={view.card} busy={busy} actions={actions} />;
  } else if (view.kind !== "none" && view.card.activity) {
    cardNode = (
      <SlipView
        key={view.key}
        card={view.card}
        busy={busy}
        actions={actions}
        arriving={arriving}
        planned={planned?.key === view.key ? planned.label : undefined}
      />
    );
  }

  return (
    <div {...rootProps}>
      <div className="jar-main">
        <div className={`jar-page${empty ? " is-empty" : ""}`}>
          <section className="stage" aria-labelledby="jar-h">
            <h1 id="jar-h" className="visually-hidden">
              {v.couple}: the date jar
            </h1>
            <JarCanvas
              slips={v.slips}
              matchIds={matchIds}
              rainy={v.rain != null}
              couple={v.couple}
              busy={busy}
              elRef={jarEl}
              handle={jar}
            />
            <svg
              className="twine"
              viewBox="0 0 100 40"
              preserveAspectRatio="none"
              aria-hidden="true"
              focusable="false"
            >
              <path d="M2 2C26 30 62 42 99 38" />
            </svg>
            <p
              className="tag"
              id="tag"
              role="status"
              aria-live="polite"
              ref={tagRef}
            >
              <span className="tag-n" id="tag-n" ref={tagN}>
                {shownCount}
              </span>{" "}
              <span className="tag-unit" id="tag-unit">
                {shownCount === 1 ? "slip" : "slips"}
              </span>
              <span className="j-tag-text" id="tag-text">
                {shownCount === 0
                  ? empty
                    ? "in the jar so far"
                    : "fit tonight, yet"
                  : "could happen tonight"}
              </span>
            </p>
          </section>

          {empty && (
            <div className="empty-note grain">
              <p className="empty-hand">The jar is empty.</p>
              <p>
                Every date starts as a slip of paper. Write the first one and it
                goes straight in.
              </p>
              <Link className="btn btn-stamp" to="/joy/slips/new">
                Write the first slip
              </Link>
              <p>
                Just met? <Link to="/joy/kept#add">Mark today</Link> and start
                the keepsake box.
              </p>
            </div>
          )}

          {/* #pick stays empty until a slip is drawn: Joy's CSS keys off :empty and sits .tonight right after it. */}
          <div id="pick" ref={pickRef} aria-live="polite" aria-busy={busy}>
            {cardNode}
          </div>

          {!empty && plan && (
            <div className="next-plan">
              <p className="next-plan-k">
                {plan.my_open_tasks > 0
                  ? `Your next date · ${plan.my_open_tasks} thing${plan.my_open_tasks > 1 ? "s" : ""} for you to do`
                  : "Your next date"}
              </p>
              <DayPlanView plan={plan} onSwapped={reload} />
            </div>
          )}

          {!empty && (
            <Sentence
              view={v}
              filters={filters}
              onChange={change}
              busy={busy}
              onDraw={() => void drawNow(false)}
              onDrawMiddle={() => void drawNow(true)}
              shake={{
                available: shakeAvailable,
                on: shakeOn,
                label: shakeLabel,
                toggle: () => void toggleShake(),
              }}
            />
          )}

          <aside className="shelf-notes" aria-label="Notes from the shelf">
            <RegularCard card={v.regulars} onChange={reload} />
            {v.to_close && <CloseOut item={v.to_close} onDone={reload} />}
            {v.memory && (
              <div className="keepsake grain">
                <span className="keepsake-k">This week, a year ago</span>
                <span className="keepsake-t">{v.memory.title}</span>
                <span className="keepsake-d">{v.memory.when}</span>
              </div>
            )}
            <Link className="keepsake grain" to="/joy/kept#add">
              <span className="keepsake-k">Today, or any day before</span>
              <span className="keepsake-t">Mark a day to remember</span>
              <span className="keepsake-d">
                The day you met, a first date, a night that wasn’t a slip.
              </span>
            </Link>
            {!v.budget.budget ? (
              <div className="budget-line">
                <p>
                  <strong>{v.budget.spent}</strong> on dates this month
                </p>
              </div>
            ) : (
              <div className={`budget-line${v.budget.over ? " is-over" : ""}`}>
                <p>
                  <strong>{v.budget.spent}</strong> of{" "}
                  <span className="budget-of">{v.budget.budget}</span> on dates
                  this month
                  {v.budget.over && (
                    <span className="visually-hidden">, over budget</span>
                  )}
                </p>
                {v.budget.left && !v.budget.over && (
                  <span className="budget-left">{v.budget.left} left</span>
                )}
                <span
                  className="budget-bar"
                  style={{ "--pct": v.budget.pct } as React.CSSProperties}
                  aria-hidden="true"
                />
              </div>
            )}
          </aside>
        </div>
      </div>
      <PlanDialog
        slip={planning && view.kind === "done" ? view.card.activity : null}
        kept={
          view.kind === "done"
            ? {
                ids: view.card.history_ids,
                partner: view.card.partner,
                wa_url: view.card.wa_url,
                share_text: view.card.share_text,
              }
            : undefined
        }
        onPlanned={(r) => {
          setPlanned({ key: view.key, label: r.label });
          reload();
        }}
        onClose={() => {
          setPlanning(false);
          rootRef.current
            ?.querySelector<HTMLElement>(".j-slip-title")
            ?.focus({ preventScroll: true });
        }}
      />
      {/* Things that fly or fold live inside the page, never on <body>, so they keep the .joy tokens. */}
      <div ref={ghosts} aria-hidden="true" />
      {prize && <Prize scene={prize} onDone={() => setPrize(null)} />}
      <HeartLayer handle={hearts} />
    </div>
  );
}
