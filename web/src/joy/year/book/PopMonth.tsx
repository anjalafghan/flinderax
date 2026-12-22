// A month in the year book: its name in letter stickers, and every date standing up out of the paper,
// its photo behind and the thing we brought home in front. Tap one to pick it up.
import { useEffect, useRef } from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";

import { Keepsake } from "../../keepsakes/Keepsake";
import { SceneArt, SceneButton } from "../../keepsakes/Scene";
import { sceneFor } from "../../keepsakes/scene-find";
import { getMonth, yearKeys } from "../api";
import { MOST_ON_PAGE, NAMES, halves, stand, type MonthPops, type Pop } from "./spreads";

type Side = "one" | "left" | "right";

const Letters = ({ text, year = false }: { text: string; year?: boolean }) => (
  <p className={`m-stickers bp-letters${year ? " m-stickers-year" : ""}`} aria-hidden="true" style={{ "--n": text.length } as React.CSSProperties}>
    {[...text].map((c, i) => (
      <span key={i} style={{ "--i": i } as React.CSSProperties}>
        {c}
      </span>
    ))}
  </p>
);

/** The keepsake or ticket of a date, standing or in the hand. */
function Thing({ pop, no, now }: { pop: Pop; no: number; now: boolean }) {
  const scene = sceneFor(pop.d.slip_key, pop.d.visit);
  return scene ? <SceneArt scene={scene} eager={now} /> : <Keepsake d={pop.d} no={no} />;
}

/** One page of a month. An open book has the first half on the left, the rest on the right; a flip pad has them all. */
export function PopMonth({ m, year, side, onPick }: { m: MonthPops; year: number; side: Side; onPick: (p: Pop) => void }) {
  const name = NAMES[m.month - 1]!;
  const all = side === "one" ? m.pops : halves(m.pops)[side === "left" ? 0 : 1];
  const pops = all.slice(0, MOST_ON_PAGE);
  const spots = stand(pops.length);
  const more = all.length - pops.length;
  return (
    <article className={`y-page bk-month is-${side}`} aria-label={side === "right" ? `More from ${name}` : `${name} ${year}`}>
      <span className="bp-wrap" aria-hidden="true" />
      {side !== "right" && (
        <h2 className="visually-hidden">
          {name} {year}
        </h2>
      )}
      <div className="bp-title">
        {side !== "right" && <Letters text={name} />}
        {side === "right" && <Letters text={String(year)} year />}
      </div>
      <ol className="bp-list">
        {pops.map((p, i) => {
          const s = spots[i]!;
          const photo = p.photos[0];
          const scene = sceneFor(p.d.slip_key, p.d.visit);
          return (
            <li
              key={`${p.d.slip_key} ${p.d.day} ${i}`}
              className={`bp${photo ? " has-photo" : ""}${scene ? " has-scene" : ""}`}
              data-lean={i % 2 ? "" : undefined}
              style={{ "--x": s.x, "--y": s.y, "--s": s.size, "--i": i, "--arn": scene ? scene.vb[2] / scene.vb[3] : 1.6 } as React.CSSProperties}
            >
              <span className="bp-shadow" aria-hidden="true" />
              {photo && (
                <span className="bp-up bp-photo" aria-hidden="true">
                  <img src={photo.url} alt="" decoding="async" width={240} height={300} />
                </span>
              )}
              <span className="bp-up bp-thing" aria-hidden="true">
                {/* on a phone the drawings go on the page one at a time, so the turn stays smooth */}
                <Thing pop={p} no={i + 1} now={side !== "one"} />
              </span>
              <span className="bp-up bp-tag" aria-hidden="true">
                <span>{p.d.title}</span>
                <b>{p.d.day}</b>
              </span>
              <button type="button" className="bp-up bp-hit" aria-label={`${p.d.title}, ${p.d.day}. Pick it up`} onClick={() => onPick(p)} />
            </li>
          );
        })}
      </ol>
      {all.length === 0 && (
        <p className="bp-room" aria-hidden="true">
          room for more ♡
        </p>
      )}
      {more > 0 && (
        <p className="bp-more">
          and {more} more on {name}’s page
        </p>
      )}
    </article>
  );
}

/** A date picked up out of the book: its photo, its keepsake to play with, and what we wrote. */
export function Held({ pop, year, onPhotos, onClose }: { pop: Pop | null; year: number; onPhotos: (p: Pop) => void; onClose: () => void }) {
  const dlg = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = dlg.current;
    if (!d) return;
    if (pop && !d.open) {
      if (typeof d.showModal === "function") d.showModal();
      else d.setAttribute("open", "");
    } else if (!pop && d.open) d.close();
  }, [pop]);
  return (
    <dialog ref={dlg} className="bh" aria-label={pop ? `${pop.d.title}, ${pop.d.day}` : "A date"} onClose={onClose} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
      {pop && <InHand pop={pop} year={year} onPhotos={onPhotos} onClose={() => dlg.current?.close()} />}
    </dialog>
  );
}

function InHand({ pop, year, onPhotos, onClose }: { pop: Pop; year: number; onPhotos: (p: Pop) => void; onClose: () => void }) {
  const { d, photos } = pop;
  const month = d.href.slice(d.href.lastIndexOf("/") + 1);
  // The note is on the month's own page; the rest is already here.
  const q = useQuery({ queryKey: yearKeys.month(String(year), month), queryFn: () => getMonth(String(year), month), retry: false });
  const entry = q.data?.entries.find((e) => e.slip_key === d.slip_key && e.day === d.day && e.visit === d.visit);
  const scene = sceneFor(d.slip_key, d.visit);
  const cover = photos[0];
  return (
    <div className="bh-in">
      <button type="button" className="bh-close" aria-label="Put it back" onClick={onClose}>
        <X aria-hidden className="h-5 w-5" />
      </button>
      <div className={`bh-table${cover ? " has-photo" : ""}`}>
        {cover && (
          <button type="button" className="bh-photo" aria-label={photos.length > 1 ? `See all ${photos.length} photos from ${d.title}` : `Open the photo from ${d.title}`} onClick={() => onPhotos(pop)}>
            <span className="y-tape y-tape-dot" aria-hidden="true" />
            <img src={cover.url} alt={`Photo from ${d.title}, ${d.day}`} width={480} height={600} />
            {photos.length > 1 && <span className="bh-count">{photos.length} photos</span>}
          </button>
        )}
        <div className="bh-thing" style={{ "--arn": scene ? scene.vb[2] / scene.vb[3] : 1.6 } as React.CSSProperties}>
          {scene ? <SceneButton scene={scene} what={`${d.title}, ${d.day}`} /> : <Keepsake d={d} no={1} />}
        </div>
      </div>
      <div className="bh-words">
        <h2>{d.title}</h2>
        <p className="bh-when">
          {d.day} {year}
          {d.place && d.place !== d.title && `, ${d.place}`}
        </p>
        {d.rating > 0 && (
          <p className="bh-stars" role="img" aria-label={`${d.rating} out of 5 stars`}>
            {"★".repeat(d.rating)}
          </p>
        )}
        {entry?.note && <p className="bh-note">“{entry.note}”</p>}
        {scene && <p className="bh-hint">Tap the keepsake to play it</p>}
        <Link className="bh-link" to={d.href}>
          Everything from {NAMES[Number(month) - 1]}
        </Link>
      </div>
    </div>
  );
}
