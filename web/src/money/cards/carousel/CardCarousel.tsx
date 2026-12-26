// The cards, held up in 3D (ruling 2026-12-24-card-carousel.md). They are finished pictures made in Blender: the
// carousel only moves them (transform and opacity), and nothing runs once it has settled. Touch the front card to pick
// it up; then a finger turns it round. Its turning frames are fetched only then.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";

import { useMade } from "@/joy/keepsakes/player";
import { pillClass } from "@/components/ui/panel";
import type { CardArt, CardListItem } from "@/services/generated";
import { cn } from "@/utils/cn";
import { held, indexOf, placeOf, rings, settleOn } from "./place";
import "./carousel.css";

/** A finger this far sideways is moving the cards, not touching one. */
const DRAG_PX = 6;
/** This much of a card's width moves the carousel by one card. */
const ONE_CARD = 0.62;
/** This much of a card's width is half a turn. */
const HALF_TURN = 0.8;

const hex = (n: number) => `#${n.toString(16).padStart(6, "0")}`;
const luminous = (n: number) => 0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255) > 150;

/** A card nobody has made pictures of: a plain face in its own colours. */
function PlainFace({ card }: { card: CardListItem }) {
  return (
    <span className={cn("cc-plain", luminous(card.card_primary_color) && "on-light")} style={{ "--c1": hex(card.card_primary_color), "--c2": hex(card.card_secondary_color) } as CSSProperties}>
      <span>{card.card_bank}</span>
      <i />
      <span className="font-mono">•••• {card.last_4_digits ?? "••••"}</span>
      {/* The far corner is the second colour, so its words answer to that one. */}
      <span className={luminous(card.card_secondary_color) ? "ink-dark" : "ink-light"}>{card.card_name}</span>
    </span>
  );
}

type Turner = ReturnType<typeof useMade>["player"];

function MadeFace({ art, open, turnerRef }: { art: CardArt; open: boolean; turnerRef: { current: Turner | null } }) {
  const { canvas, player, live, busy } = useMade(art, open, false);
  useEffect(() => {
    if (open) turnerRef.current = player;
  }, [open, player, turnerRef]);
  return (
    <span className={cn("cc-made", live && "is-live", busy && "is-busy")} style={{ aspectRatio: `${art.width} / ${art.height}` }}>
      <img src={art.still} alt="" width={art.width} height={art.height} decoding="async" draggable={false} />
      <canvas ref={canvas} width={1} height={1} aria-hidden="true" />
    </span>
  );
}

type Drag = { x: number; from: number; last: number; t: number; v: number; moved: boolean; turning: boolean };

export function CardCarousel({ cards, front, onFront }: { cards: CardListItem[]; front: number; onFront: (index: number) => void }) {
  const n = cards.length;
  const stage = useRef<HTMLDivElement>(null);
  const items = useRef<(HTMLButtonElement | null)[]>([]);
  const pos = useRef(front);
  const goal = useRef(front);
  const raf = useRef(0);
  const drag = useRef<Drag | null>(null);
  const dragged = useRef(false);
  const turnerRef = useRef<Turner | null>(null);
  const [up, setUp] = useState(false);

  const place = useCallback(() => {
    items.current.forEach((el, i) => {
      if (!el || i >= n) return;
      const p = placeOf(i, pos.current, n);
      el.style.transform = p.transform;
      el.style.opacity = String(p.opacity);
      el.style.zIndex = String(p.layer);
      el.style.visibility = p.opacity < 0.01 ? "hidden" : "visible";
      el.style.setProperty("--glint", `${p.glint * 100}%`);
    });
  }, [n]);

  /** Springs to `goal` and stops: no frame is asked for once it is there. */
  const settle = useCallback(
    (speed = 0) => {
      cancelAnimationFrame(raf.current);
      let v = speed;
      let last = performance.now();
      const tick = (now: number) => {
        const dt = Math.min(0.032, Math.max(0, (now - last) / 1000));
        last = now;
        v += (170 * (goal.current - pos.current) - 23 * v) * dt;
        pos.current += v * dt;
        const there = Math.abs(goal.current - pos.current) < 0.001 && Math.abs(v) < 0.01;
        // Home again, counted from the start of the ring.
        if (there) pos.current = goal.current = indexOf(goal.current, n);
        place();
        if (!there) raf.current = requestAnimationFrame(tick);
      };
      raf.current = requestAnimationFrame(tick);
    },
    [n, place],
  );

  useLayoutEffect(place, [place, cards]);
  useEffect(() => () => cancelAnimationFrame(raf.current), []);

  const go = (to: number, speed = 0) => {
    goal.current = rings(n) ? to : Math.max(0, Math.min(n - 1, to));
    setUp(false);
    onFront(indexOf(goal.current, n));
    settle(speed);
  };
  const width = () => items.current[front]?.offsetWidth || 1;

  const down = (e: PointerEvent) => {
    dragged.current = false;
    if (e.button !== 0) return;
    const player = up ? turnerRef.current?.current : null;
    drag.current = { x: e.clientX, from: player ? player.turn : pos.current, last: e.clientX, t: e.timeStamp, v: 0, moved: false, turning: !!player };
  };
  const move = (e: PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    if (!d.moved) {
      if (Math.abs(e.clientX - d.x) < DRAG_PX) return;
      d.moved = dragged.current = true;
      stage.current?.setPointerCapture(e.pointerId);
      cancelAnimationFrame(raf.current);
      if (d.turning) turnerRef.current?.current?.hold();
    }
    const art = cards[front]?.art;
    const per = d.turning && art ? art.turn / 2 / (width() * HALF_TURN) : -1 / (width() * ONE_CARD);
    const dt = (e.timeStamp - d.t) / 1000;
    if (dt > 0) d.v = 0.6 * d.v + 0.4 * (((e.clientX - d.last) * per) / dt);
    [d.last, d.t] = [e.clientX, e.timeStamp];
    const at = d.from + (e.clientX - d.x) * per;
    if (d.turning) turnerRef.current?.current?.turnTo(at);
    else {
      pos.current = held(at, n);
      place();
    }
  };
  const let_go = (e: PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    if (!d?.moved) return;
    // A drag that ends off the card brings no click to swallow.
    setTimeout(() => (dragged.current = false));
    const speed = e.timeStamp - d.t < 80 ? d.v : 0;
    if (d.turning) turnerRef.current?.current?.rest(speed, 2);
    else go(settleOn(pos.current, speed, goal.current, n), Math.max(-6, Math.min(6, speed)));
  };

  const touch = (i: number) => {
    if (dragged.current) return void (dragged.current = false);
    if (i !== front) {
      const at = goal.current;
      const step = [1, -1].find((s) => indexOf(at + s, n) === i);
      return go(rings(n) && step ? at + step : i);
    }
    if (cards[i]?.art) setUp((u) => !u);
  };

  const keys = (e: KeyboardEvent) => {
    if (e.key === "Escape" && up) return setUp(false);
    const way = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!way) return;
    e.preventDefault();
    const player = up ? turnerRef.current?.current : null;
    if (player) {
      player.hold();
      player.turnTo(player.turn + way * 2);
    } else if (n > 1) go(goal.current + way);
  };

  const card = cards[front];
  if (!card) return null;
  const arrow = cn(pillClass, "min-h-11 min-w-11 justify-center px-0");
  return (
    <section aria-roledescription="carousel" aria-label="Your cards" className="flex flex-col items-center gap-2" onKeyDown={keys}>
      <div ref={stage} className={cn("cc-stage", up && "is-up")} onPointerDown={down} onPointerMove={move} onPointerUp={let_go} onPointerCancel={let_go}>
        {cards.map((c, i) => (
          <button
            key={c.card_id}
            ref={(el) => {
              items.current[i] = el;
            }}
            type="button"
            className="cc-card"
            tabIndex={i === front ? 0 : -1}
            aria-pressed={i === front && c.art ? up : undefined}
            aria-label={i !== front ? `Show ${c.card_name}` : c.art ? `${c.card_name}. ${up ? "Put it back. Left and right arrows turn it" : "Pick it up"}` : c.card_name}
            onClick={() => touch(i)}
          >
            {c.art ? <MadeFace art={c.art} open={up && i === front} turnerRef={turnerRef} /> : <PlainFace card={c} />}
            <span className={cn("cc-light", c.art && "on-made")} aria-hidden="true">
              <i />
            </span>
          </button>
        ))}
      </div>
      <div className="flex items-center gap-3">
        {n > 1 && (
          <button type="button" className={arrow} aria-label="Previous card" disabled={!rings(n) && front === 0} onClick={() => go(goal.current - 1)}>
            <ChevronLeft className="size-5" aria-hidden="true" />
          </button>
        )}
        <p className="m-0 min-w-36 text-center text-body-sm text-muted-foreground" aria-live="polite">
          {up ? "Drag to turn it" : card.card_name}
        </p>
        {n > 1 && (
          <button type="button" className={arrow} aria-label="Next card" disabled={!rings(n) && front === n - 1} onClick={() => go(goal.current + 1)}>
            <ChevronRight className="size-5" aria-hidden="true" />
          </button>
        )}
      </div>
    </section>
  );
}
