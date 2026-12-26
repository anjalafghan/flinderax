// "Play our year": the Year page as a story you scroll through, one full screen of colour at a time.
// Every figure and photo is the page's own data (YearView); scrolling drives the motion through --t,
// each chapter's progress from 0 to 1.
import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { X } from "lucide-react";

import { burst, PAPERS } from "@/motion/fx";
import { SceneArt } from "../keepsakes/Scene";
import { keepsakeOf } from "../keepsakes/made";
import { printOf, thumbOf } from "../photo";
import type { YearView } from "./api";
import { under, warm } from "./warm";

const MOST_PHOTOS = 9;
const MOST_SLIPS = 48;

/** A chapter: `screens` tall, with its picture held still while you scroll through it. */
function Chapter({ name, screens = 1, children, style }: { name: string; screens?: number; children: ReactNode; style?: CSSProperties }) {
  return (
    <section className={`ys-ch ys-${name}`} style={{ "--screens": screens, ...style } as CSSProperties}>
      <div className="ys-still">{children}</div>
    </section>
  );
}

export function YearStory({ v, onClose }: { v: YearView; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const film = useRef<HTMLDivElement>(null);
  const count = useRef<HTMLSpanElement>(null);
  const cheered = useRef(false);
  const [run, setRun] = useState(0);
  /** The keepsake in the middle of the shelf plays its moment; -1 before the shelf. */
  const [held, setHeld] = useState(-1);

  // The story's photos before any others, while the first chapters play.
  useEffect(() => {
    const shown = v.photos.slice(0, MOST_PHOTOS).map((p) => p.url);
    warm([...shown.map(thumbOf), ...shown.map(printOf), ...(v.best?.photo ? [v.best.photo] : [])]);
  }, [v]);

  useEffect(() => {
    const d = dialog.current;
    if (d && !d.open) d.showModal?.();
    document.documentElement.style.overflow = "hidden";
    return () => {
      document.documentElement.style.overflow = "";
      if (d?.open) d.close();
    };
  }, []);

  useEffect(() => {
    const el = film.current;
    if (!el) return;
    let raf = 0;
    const place = () => {
      raf = 0;
      const h = el.clientHeight;
      for (const c of el.querySelectorAll<HTMLElement>(".ys-ch")) {
        // 0 as the chapter reaches the top, 1 as it starts to leave; one-screen chapters run while they arrive.
        const long = c.offsetHeight - h;
        const past = el.scrollTop - c.offsetTop;
        const t = long > 8 ? past / long : (past + h) / h;
        const now = Math.max(0, Math.min(1, t));
        c.style.setProperty("--t", now.toFixed(4));
        c.toggleAttribute("data-on", past > -h * 0.55 && past < c.offsetHeight - h * 0.4);
        if (c.classList.contains("ys-count") && count.current) count.current.textContent = String(Math.round(v.dates * Math.min(1, now * 1.35)));
        if (c.classList.contains("ys-keeps")) setHeld(past < -h * 0.3 ? -1 : Math.round(now * (Number(c.style.getPropertyValue("--n")) - 1)));
        if (c.classList.contains("ys-end") && now > 0.9 && !cheered.current) {
          cheered.current = true;
          const host = dialog.current ?? undefined;
          burst({ x: 0, y: innerHeight * 0.8, n: 70, colors: PAPERS, power: 1150, angle: -62, spread: 22, life: 2.6, host });
          burst({ x: innerWidth, y: innerHeight * 0.8, n: 70, colors: PAPERS, power: 1150, angle: -118, spread: 22, life: 2.6, host });
          burst({ x: innerWidth / 2, y: innerHeight * 0.55, n: 40, colors: ["#FF6B81", "#FFFFFF"], kinds: ["heart"], power: 700, spread: 180, size: 18, gravity: 420, life: 2.2, host });
        }
      }
    };
    const on = () => {
      if (!raf) raf = requestAnimationFrame(place);
    };
    place();
    el.addEventListener("scroll", on, { passive: true });
    window.addEventListener("resize", on);
    return () => {
      cancelAnimationFrame(raf);
      el.removeEventListener("scroll", on);
      window.removeEventListener("resize", on);
    };
  }, [v.dates, run]);

  const photos = v.photos.slice(0, MOST_PHOTOS);
  const scenes = useMemo(
    () => v.keepsakes.flatMap((k) => {
      const scene = keepsakeOf(k.made, k.slip_key || k.title, k.visit);
      return scene ? [{ k, scene }] : [];
    }).slice(-8),
    [v.keepsakes],
  );
  const top = Math.max(1, ...v.months.map((m) => m.n));
  const digits = String(v.year);

  return (
    <dialog ref={dialog} className="ys" aria-label={`Our ${v.year}, the story`} onClose={onClose}>
      <div className="ys-film" ref={film} tabIndex={0} key={run}>
        <Chapter name="cover">
          <h2 className="ys-year" aria-label={`Our ${v.year}`}>
            {[...digits].map((d, i) => {
              const p = photos[i % Math.max(1, photos.length)];
              return (
                <span key={i} aria-hidden="true" style={{ "--i": i, backgroundImage: p ? `url("${thumbOf(p.url)}")` : undefined } as CSSProperties} className={p ? "has-photo" : undefined}>
                  {d}
                </span>
              );
            })}
          </h2>
          <p className="ys-go">Scroll through our year</p>
        </Chapter>

        <Chapter name="count" screens={2.2}>
          <div className="ys-fall" aria-hidden="true">
            {Array.from({ length: Math.min(MOST_SLIPS, Math.max(14, v.dates * 3)) }, (_, i) => (
              <i key={i} style={{ "--x": (i * 61) % 100, "--d": ((i * 37) % 50) / 100, "--r": (i * 83) % 360, "--c": PAPERS[i % PAPERS.length] } as CSSProperties} />
            ))}
          </div>
          <p className="ys-big">
            <span className="visually-hidden">{v.dates}</span>
            <span ref={count} aria-hidden="true">
              0
            </span>
          </p>
          <p className="ys-line">{v.dates === 1 ? "date" : "dates"} we kept in {v.year}</p>
        </Chapter>

        <Chapter name="months" screens={2}>
          <h3 className="ys-h">{v.busiest ? `Our ${v.busiest}` : "Month by month"}</h3>
          <ol className="ys-bars">
            {v.months.map((m, i) => (
              <li key={m.name} aria-label={`${m.name}: ${m.n}`} style={{ "--h": m.n / top, "--i": i } as CSSProperties} className={m.n === top ? "is-top" : undefined}>
                <b aria-hidden="true">{m.n > 0 ? m.n : ""}</b>
                <i aria-hidden="true" />
                <span aria-hidden="true">{m.letter}</span>
              </li>
            ))}
          </ol>
        </Chapter>

        {v.kinds.length > 0 && (
          <Chapter name="kinds" screens={2}>
            <h3 className="ys-h">{v.vibe_label ? `Mostly ${v.vibe_label.toLowerCase()}` : "Our kind of night"}</h3>
            <ul className="ys-strips">
              {v.kinds.slice(0, 5).map((k, i) => (
                <li key={k.key} style={{ "--i": i, "--side": i % 2 ? 1 : -1, "--w": Math.max(38, k.pct), "--c": PAPERS[(i + 3) % PAPERS.length] } as CSSProperties}>
                  <span>{k.label}</span> <b>{k.n}</b>
                </li>
              ))}
            </ul>
          </Chapter>
        )}

        {photos.length > 1 && (
          <Chapter name="photos" screens={1 + photos.length * 0.7} style={{ "--n": photos.length } as CSSProperties}>
            <ul className="ys-fly">
              {photos.map((p, i) => (
                <li key={p.id} style={{ "--i": i, "--side": i % 2 ? 1 : -1 } as CSSProperties}>
                  <img src={printOf(p.url)} alt={`${p.title}, ${p.when}`} decoding="async" style={under(p.url)} />
                  <span aria-hidden="true">{p.title}</span>
                </li>
              ))}
            </ul>
          </Chapter>
        )}

        {v.best && (
          <Chapter name="best" screens={1.6}>
            {v.best.photo && <img className="ys-best-img" src={v.best.photo} alt="" decoding="async" style={under(v.best.photo)} />}
            <div className="ys-best-words">
              <p className="ys-line">The one we loved most</p>
              <h3 className="ys-h">{v.best.title}</h3>
              <p className="ys-hearts" aria-label={`${v.best.rating} out of 5`}>
                {Array.from({ length: v.best.rating }, (_, i) => (
                  <i key={i} aria-hidden="true" style={{ "--i": i } as CSSProperties}>
                    ♥
                  </i>
                ))}
              </p>
              {v.best.note && <p className="ys-note">“{v.best.note}”</p>}
            </div>
          </Chapter>
        )}

        {scenes.length > 1 && (
          <Chapter name="keeps" screens={1 + scenes.length * 0.45} style={{ "--n": scenes.length } as CSSProperties}>
            <h3 className="ys-h">What we brought home</h3>
            <ul className="ys-shelf">
              {scenes.map(({ k, scene }, i) => (
                <li key={`${k.day}${i}`} style={{ "--i": i } as CSSProperties}>
                  <SceneArt scene={scene} eager open={i === held} turning={i === held} />
                  <span>{k.title}</span>
                </li>
              ))}
            </ul>
          </Chapter>
        )}

        <Chapter name="end">
          <h3 className="ys-h">Here’s to the next one</h3>
          {v.to_come > 0 && <p className="ys-line">{v.to_come === 1 ? "One more date is" : `${v.to_come} more dates are`} already on the calendar.</p>}
          <div className="ys-acts">
            <button
              type="button"
              onClick={() => {
                cheered.current = false;
                setRun((r) => r + 1);
              }}
            >
              Play it again
            </button>
            <button type="button" onClick={() => dialog.current?.close()}>
              Done
            </button>
          </div>
        </Chapter>
      </div>
      <button type="button" className="ys-close" aria-label="Close the story" onClick={() => dialog.current?.close()}>
        <X aria-hidden size={22} />
      </button>
    </dialog>
  );
}
