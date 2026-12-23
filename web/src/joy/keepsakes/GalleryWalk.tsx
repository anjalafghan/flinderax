// "Walk the gallery": the museum as a room you walk through sideways. Each keepsake hangs in its own
// light; the ones either side turn away and dim. Oldest first, so the walk is the story in order.
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { X } from "lucide-react";

import type { KeptView } from "../kept/types";
import { printOf } from "../photo";
import { SceneArt, SceneButton, TuckedPrint, type SceneDef } from "./Scene";

export interface Hung {
  h: KeptView;
  scene: SceneDef;
}

const monthOf = (day: string) => new Date(`${day}T00:00`).toLocaleDateString("en-IN", { month: "long", year: "numeric" });
/** The light over each piece, in turn: the jar's own paper colours. */
const LIGHTS = ["255 212 121", "195 177 245", "255 169 143", "154 219 166", "147 197 253", "253 164 175"];

export function GalleryWalk({ pieces, waiting, left, onClose }: { pieces: Hung[]; /** A few shapes still in the jar, for the last room, and how many there are. */ waiting: SceneDef[]; left: number; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const hall = useRef<HTMLOListElement>(null);
  const [at, setAt] = useState(0);
  const total = pieces.length + (left > 0 ? 1 : 0);

  useEffect(() => {
    const d = dialog.current;
    if (d && !d.open) d.showModal?.();
    document.documentElement.style.overflow = "hidden";
    return () => {
      document.documentElement.style.overflow = "";
      if (d?.open) d.close();
    };
  }, []);

  // Each piece knows how far it is from the middle (-1 … 1); the turning, light and depth are CSS.
  useEffect(() => {
    const el = hall.current;
    if (!el) return;
    let raf = 0;
    const place = () => {
      raf = 0;
      const mid = el.scrollLeft + el.clientWidth / 2;
      let near = 0;
      let best = Infinity;
      [...el.children].forEach((c, i) => {
        const li = c as HTMLElement;
        const p = (li.offsetLeft + li.offsetWidth / 2 - mid) / li.offsetWidth;
        li.style.setProperty("--p", String(Math.max(-1.5, Math.min(1.5, p))));
        li.style.setProperty("--off", String(Math.min(1, Math.abs(p))));
        if (Math.abs(p) < best) {
          best = Math.abs(p);
          near = i;
        }
      });
      el.style.setProperty("--walk", `${el.scrollLeft}px`);
      setAt(near);
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(place);
    };
    // A mouse wheel walks too.
    const onWheel = (e: WheelEvent) => {
      if (Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      e.preventDefault();
      el.scrollBy({ left: e.deltaY * 1.4 });
    };
    place();
    el.addEventListener("scroll", onScroll, { passive: true });
    el.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("resize", onScroll);
    return () => {
      cancelAnimationFrame(raf);
      el.removeEventListener("scroll", onScroll);
      el.removeEventListener("wheel", onWheel);
      window.removeEventListener("resize", onScroll);
    };
  }, []);

  const go = (i: number) => {
    const li = hall.current?.children[Math.max(0, Math.min(total - 1, i))] as HTMLElement | undefined;
    if (li && hall.current) hall.current.scrollTo({ left: li.offsetLeft + li.offsetWidth / 2 - hall.current.clientWidth / 2, behavior: "smooth" });
  };

  return (
    <dialog
      ref={dialog}
      className="gw"
      aria-label="Walk the gallery"
      onClose={onClose}
      onKeyDown={(e) => {
        if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          e.preventDefault();
          go(at + (e.key === "ArrowRight" ? 1 : -1));
        }
      }}
    >
      <ol className="gw-hall" ref={hall} tabIndex={0} aria-label="Keepsakes, oldest first">
        {pieces.map(({ h, scene }, i) => {
          const month = monthOf(h.day);
          const first = i === 0 || monthOf(pieces[i - 1]!.h.day) !== month;
          return (
            <li key={h.id} className={`gw-bay${Math.abs(i - at) > 2 ? " is-far" : ""}`} style={{ "--light": LIGHTS[i % LIGHTS.length] } as CSSProperties} inert={Math.abs(i - at) > 1}>
              <div className="gw-room">
              {first && (
                <p className="gw-month" aria-hidden="true">
                  {month.split(" ")[0]}
                </p>
              )}
              <span className="gw-light" aria-hidden="true" />
              <div className="gw-piece">
                {h.photo_url && <TuckedPrint className="gw-print" src={printOf(h.photo_url)} alt={`Our photo from ${h.title}, ${h.day_label}`} />}
                <SceneButton className="gw-obj" scene={scene} what={`${h.title}, ${h.day_label}`} playing={i === at} swipes />
              </div>
              <span className="gw-floor" aria-hidden="true" />
              <div className="gw-placard">
                <p className="gw-title">{h.title}</p>
                <p className="gw-day">
                  {h.day_label}
                  {h.rating ? <span aria-label={`, ${h.rating} out of 5`}> {"♥".repeat(h.rating)}</span> : null}
                </p>
                {h.note && <p className="gw-note">“{h.note}”</p>}
              </div>
              </div>
            </li>
          );
        })}
        {left > 0 && (
          <li className="gw-bay gw-last" style={{ "--light": LIGHTS[pieces.length % LIGHTS.length] } as CSSProperties} inert={at < pieces.length - 1}>
            <div className="gw-room">
            <span className="gw-light" aria-hidden="true" />
            <div className="gw-shapes" aria-hidden="true">
              {waiting.map((s) => (
                <SceneArt key={s.id} scene={s} ghost />
              ))}
            </div>
            <div className="gw-placard">
              <p className="gw-title">{left === 1 ? "One more is" : `${left} more are`} still in the jar</p>
              <p className="gw-day">Go on one and its keepsake hangs here.</p>
            </div>
            </div>
          </li>
        )}
      </ol>
      <div className="gw-bar">
        <button type="button" onClick={() => go(at - 1)} disabled={at === 0}>
          Back
        </button>
        <p role="status">
          {at + 1} of {total}
        </p>
        <button type="button" onClick={() => go(at + 1)} disabled={at === total - 1}>
          Next
        </button>
      </div>
      <button type="button" className="gw-close" aria-label="Leave the gallery" onClick={() => dialog.current?.close()}>
        <X aria-hidden size={22} />
      </button>
    </dialog>
  );
}
