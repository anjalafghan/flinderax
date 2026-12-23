// A page of the scrapbook: a month's name on a torn scrap, and dates stuck down with tape, clips and glue,
// each with its photos, the thing we brought home, what we wrote, what it cost and the day stamped beside it.
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";

import { Keepsake } from "../../keepsakes/Keepsake";
import { SceneArt } from "../../keepsakes/Scene";
import { keepsakeOf } from "../../keepsakes/made";
import { whenSmooth } from "../../keepsakes/smooth";
import { getMonth, yearKeys, type Entry } from "../api";
import { under } from "../warm";
import { Clip, DayStamp, Stuck } from "./Bits";
import { useBook } from "./open";
import { printOf, thumbOf } from "../../photo";
import { BITS, MOST_PRINTS, NAMES, albumOf, hasMany, layoutOf, seedOf, steps, torn, type Kept, type MonthKept, type Piece, type Spot } from "./scrap";

const SCRAPS = ["wrap", "graph", "card", "old", "kraft"] as const;
const INKS = ["#a8321f", "#1d4f91", "#1f4b57"];
const TAPES = ["stripe", "dot", "grid", "plain"] as const;
/** A keepsake waits this long after the page lies still, and the next one after it. */
const FIRST_MS = 450;
const NEXT_MS = 1100;

const place = ([x, y, w, turn]: Spot) => ({ "--x": x, "--y": y, "--w": w, "--turn": turn }) as CSSProperties;

function Stick({ as, spot, className = "", children, style }: { as: Piece | "small"; spot: Spot | undefined; className?: string; children: ReactNode; style?: CSSProperties }) {
  if (!spot) return null;
  return (
    <span className={`sc-p sc-${as} ${className}`} style={{ ...place(spot), ...style }}>
      {children}
    </span>
  );
}

/** A photo on its paper: an instant print under tape, one held by black corners, or one torn out and clipped on. */
function Print({ url, how, tape, more = 0 }: { url: string; how: number; tape: string; more?: number }) {
  return (
    <span className={`sc-print is-${["instant", "corners", "torn", "small"][how]}`}>
      <img src={url} alt="" decoding="async" width={240} height={300} style={under(url)} />
      {(how === 0 || how === 3) && <span className={`sc-tape is-${tape}`} />}
      {how === 1 && [0, 1, 2, 3].map((k) => <i key={k} className="sc-corner" data-k={k} />)}
      {how === 2 && <Clip />}
      {more > 0 && <b className="sc-over">+{more}</b>}
    </span>
  );
}

/** One date, stuck down in its half of the page (or all of what the month's name leaves). */
function Stuckdown({ k, entry, no, flip, underName, playing, onPick }: { k: Kept; entry: Entry | undefined; no: number; flip: boolean; underName: boolean; playing: boolean; onPick: (k: Kept) => void }) {
  const { d, photos } = k;
  const seed = seedOf(`${d.slip_key} ${d.day}`);
  const album = hasMany(k) ? albumOf(photos.length, underName) : null;
  const at = album ? { photo: album.big[0], second: album.big[1], ...album.rest } : layoutOf(k);
  const scene = keepsakeOf(d.made, d.slip_key, d.visit);
  const tape = TAPES[seed % 4]!;
  const how = (seed >>> 3) % 3;
  return (
    <section className={`sc-date${album ? " is-album" : ""} is-${photos.length > 1 ? "photos" : photos.length ? "photo" : "bare"}`} aria-label={`${d.title}, ${d.day}`} style={{ "--m": flip ? -1 : 1 } as CSSProperties}>
      <span className={`sc-scrap is-${SCRAPS[(seed >>> 5) % 5]}`} aria-hidden="true" style={{ "--turn": ((seed >>> 7) % 5) - 2 } as CSSProperties}>
        <i style={{ clipPath: torn(seed, 3) }}>
          <i style={{ clipPath: torn(seed + 1, 2.4) }} />
        </i>
      </span>
      {photos[1] && (
        <Stick as="second" spot={at.second}>
          <Print url={printOf(photos[1].url)} how={(how + 1) % 3} tape={TAPES[(seed + 1) % 4]!} />
        </Stick>
      )}
      {photos[0] && (
        <Stick as="photo" spot={at.photo}>
          <Print url={printOf(photos[0].url)} how={how} tape={tape} />
        </Stick>
      )}
      {album?.small.map((spot, i) => {
        const p = photos[i + 2]!;
        const more = i === MOST_PRINTS - 3 ? photos.length - MOST_PRINTS : 0;
        return (
          <Stick key={p.id} as="small" spot={spot}>
            <Print url={thumbOf(p.url)} how={3} tape={TAPES[(seed + i) % 4]!} more={more} />
          </Stick>
        );
      })}
      <Stick as="thing" spot={at.thing} className={scene ? "" : "is-ticket"} style={scene ? ({ "--arn": scene.vb[2] / scene.vb[3] } as CSSProperties) : undefined}>
        {scene ? <SceneArt scene={scene} open={playing} /> : <Keepsake d={d} no={no} />}
      </Stick>
      {entry?.actual && (
        <Stick as="receipt" spot={at.receipt}>
          <span className="sc-till" style={{ clipPath: torn(seed + 2, 3, "tb") }}>
            <b>{entry.place || d.title}</b>
            <span>Total</span>
            <strong>{entry.actual}</strong>
          </span>
        </Stick>
      )}
      <Stick as="stamp" spot={at.stamp}>
        <DayStamp day={d.day} ink={INKS[seed % 3]!} />
      </Stick>
      <Stick as="title" spot={at.title}>
        <span className={`sc-label${d.title.length > 24 ? " is-long" : ""}`} style={{ clipPath: torn(seed + 3, 4, "rl") }}>
          {d.title}
        </span>
        {d.rating > 0 && <span className="sc-hearts">{"♥".repeat(d.rating)}</span>}
      </Stick>
      {entry?.note && (
        <Stick as="note" spot={at.note} className={`is-${["sticky", "scrap", "tag"][(seed >>> 9) % 3]}`}>
          <span className="sc-says">{entry.note}</span>
        </Stick>
      )}
      <button type="button" className="sc-hit" aria-label={`${d.title}, ${d.day}. Pick it up`} onClick={() => onPick(k)} />
    </section>
  );
}

export function ScrapPage({ m, dates, first, page, year, onPick }: { m: MonthKept; dates: Kept[]; first: boolean; page: number; year: number; onPick: (k: Kept) => void }) {
  const name = NAMES[m.month - 1]!;
  const month = String(m.month);
  // What we wrote and what it cost are on the month's own page; the rest is already here.
  const q = useQuery({ queryKey: yearKeys.month(String(year), month), queryFn: () => getMonth(String(year), month), retry: false });
  const { lies } = useBook();
  /** How many of the page's keepsakes have played their moment since it was opened. */
  const [played, setPlayed] = useState(0);
  useEffect(() => {
    if (!lies) return;
    // Each waits for its turn and then for steady frames, so nothing plays while a phone is still busy with the page.
    const cancels: (() => void)[] = [];
    const all = dates.map((_, i) => setTimeout(() => cancels.push(whenSmooth(() => setPlayed((n) => Math.max(n, i + 1)))), FIRST_MS + i * NEXT_MS));
    return () => {
      all.forEach(clearTimeout);
      cancels.forEach((stop) => stop());
    };
  }, [dates, lies]);
  const seed = seedOf(`${year} ${month} ${page}`);
  const next = steps(seed);
  const bits = [0, 1, 2].map((i) => BITS[(seed + i * 4) % BITS.length]!);
  const many = dates.length > 1;
  return (
    <article className={`y-page sc${first ? " is-first" : ""}${many ? " is-two" : ""}`} data-month={m.month} aria-label={first ? `${name} ${year}` : `More from ${name}`}>
      <Stuck bit={bits[0]!} x={first ? 86 : 91} y={first ? 13 : 5 + next() * 3} w={first ? 19 : 14} turn={next() * 30 - 10} />
      <Stuck bit={bits[1]!} x={many ? 50 + next() * 30 : 12} y={many ? 50 : 94} w={17} turn={next() * 24 - 12} />
      <Stuck bit={bits[2]!} x={10 + next() * 8} y={96} w={14} turn={next() * 30 - 15} />
      {first && (
        <header className="sc-name">
          <h2 className="visually-hidden">
            {name} {year}
          </h2>
          <span className="sc-patch" aria-hidden="true" style={{ clipPath: torn(seed, 7) }}>
            <span className="m-stickers" style={{ "--n": name.length } as CSSProperties}>
              {[...name].map((c, i) => (
                <span key={i}>{c}</span>
              ))}
            </span>
            <span className="m-stickers m-stickers-year" style={{ "--n": 9 } as CSSProperties}>
              {[...String(year)].map((c, i) => (
                <span key={i}>{c}</span>
              ))}
            </span>
          </span>
        </header>
      )}
      <div className="sc-dates">
        {dates.map((k, i) => (
          <Stuckdown
            key={`${k.d.slip_key} ${k.d.day} ${i}`}
            k={k}
            entry={q.data?.entries?.find((e) => e.slip_key === k.d.slip_key && e.day === k.d.day && e.visit === k.d.visit)}
            no={page + i}
            flip={(page + i) % 2 === 1}
            underName={first}
            playing={played > i}
            onPick={onPick}
          />
        ))}
      </div>
    </article>
  );
}

/** The page after the last one: there is always room for the next date. */
export const NextPage = () => (
  <article className="y-page sc sc-next" aria-label="The next page">
    <Stuck bit="sprig" x={80} y={24} w={22} turn={12} />
    <Stuck bit="stars" x={20} y={20} w={22} turn={-8} />
    <Stuck bit="washi" x={50} y={36} w={34} turn={-4} />
    <div className="sc-empty">
      <p>this page is for</p>
      <p>the next one</p>
      <Link to="/joy">Draw a slip</Link>
    </div>
    <Stuck bit="loop" x={30} y={76} w={26} turn={-8} />
  </article>
);

/** The inside of the back cover. */
export const BackCover = () => (
  <article className="y-page sc sc-next" aria-label="Inside the back cover">
    <Stuck bit="ring" x={70} y={28} w={30} turn={0} />
    <Stuck bit="stitch" x={50} y={70} w={60} turn={-2} />
    <div className="sc-empty">
      <p>to be continued</p>
    </div>
  </article>
);
