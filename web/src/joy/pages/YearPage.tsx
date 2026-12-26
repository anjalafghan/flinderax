import { JarLoading } from "../components/JarLoading";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link, Navigate, useLocation, useNavigate, useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { getYear, getYearGo, yearKeys, type YearView } from "../year/api";
import { Defs } from "../year/Decor";
import { Lights } from "../year/Lights";
import { YearJar } from "../year/jar/YearJar";
import { MusicButton } from "../year/music/MusicButton";
import { jarShaken } from "../year/music/box";
import { YearStory } from "../year/YearStory";
import { BestNight, Cost, Doodles, KindsSec, Rhythm } from "../year/Album";
import { Book, type PageDef } from "../year/book/Book";
import { CoverArt } from "../year/book/CoverArt";
import { Stuck } from "../year/book/Bits";
import { Fit } from "../year/book/Fit";
import { Held } from "../year/book/Held";
import { BackCover, NextPage, ScrapPage } from "../year/book/ScrapPage";
import { NAMES, hasMany, hasMoney, monthsOf, pagesOf, type Kept } from "../year/book/scrap";
import { printOf, thumbOf } from "../photo";
import { under, warm } from "../year/warm";
import { useEye } from "../year/book/useEye";
import { useWide } from "../year/book/useWide";
import { PhotoViewer } from "../components/PhotoViewer";
import { SharePanel } from "../year/SharePanel";
import { MAX_PHOTOS } from "../year/layout";
import { burst } from "@/motion/fx";
import { dealIn, stirLights } from "../year/motion";
import { ApiError } from "../api";
import { mapGoTo } from "../paths";
import { errText } from "../components/useBusy";
import { Keepsake, KeepsakeDefs } from "../keepsakes/Keepsake";
import { SceneArt } from "../keepsakes/Scene";
import { keepsakeOf } from "../keepsakes/made";

const plural = (n: number, one: string, many: string) => (n === 1 ? one : many);

/** /joy/year goes to the right year (last year in January); /joy/year/:y is the page. */
export default function YearPage() {
  const { y } = useParams();
  if (!y) return <ToCurrentYear />;
  return <YearBody key={y} y={y} />;
}

function ToCurrentYear() {
  const navigate = useNavigate();
  const q = useQuery({
    queryKey: yearKeys.current,
    queryFn: getYearGo,
    staleTime: 0,
    gcTime: 0,
    retry: false,
  });
  useEffect(() => {
    if (q.data) navigate(mapGoTo(q.data.to), { replace: true });
  }, [q.data, navigate]);
  if (q.isError)
    return (
      <p className="kind-error" role="alert">
        {errText(q.error)}
      </p>
    );
  return (
    <JarLoading>Turning to this year…</JarLoading>
  );
}

function YearBody({ y }: { y: string }) {
  const q = useQuery({
    queryKey: yearKeys.year(y),
    queryFn: () => getYear(y),
    retry: false,
  });
  if (q.isPending)
    return (
      <JarLoading>Opening our year…</JarLoading>
    );
  if (q.isError) {
    if (q.error instanceof ApiError && q.error.status === 404)
      return <Navigate to="/joy/year" replace />;
    return (
      <div>
        <p className="kind-error" role="alert">
          {errText(q.error)}
        </p>
        <button type="button" className="btn" onClick={() => void q.refetch()}>
          Try again
        </button>
      </div>
    );
  }
  return <Year v={q.data} />;
}

/** The pages before the months: a page for each part of our year. */
function frontPages(v: YearView, onOpen: (list: YearView["photos"]) => void): PageDef[] {
  const page = (key: string, label: string, says: string, body: React.ReactNode): PageDef => ({
    key,
    photos: key === "best" && v.best?.photo ? [v.best.photo] : undefined,
    tab: { label, says },
    node: (
      <article className="y-page bk-front">
        <Fit>{body}</Fit>
        {key === "kinds" && (
          <>
            <Stuck bit="sprig" x={68} y={74} w={26} turn={16} />
            <Stuck bit="ring" x={26} y={80} w={24} turn={0} />
            <Stuck bit="loop" x={42} y={62} w={20} turn={12} />
          </>
        )}
        <Doodles heart={key === "year"} />
      </article>
    ),
  });
  return [
    page("year", "Our year", "Our year, month by month", <Rhythm v={v} />),
    ...(v.kinds.length > 0 ? [page("kinds", "Mostly", "What kind of nights", <KindsSec v={v} />)] : []),
    ...(hasMoney(v) ? [page("cost", "Cost", "What it cost us", <Cost v={v} />)] : []),
    ...(v.best ? [page("best", "Best", "Our best night", <BestNight v={v} onOpen={onOpen} />)] : []),
  ];
}

/** The whole book: our year, every month with dates, and a page for the next one. An open book has an even number of pages. */
function bookPages(v: YearView, wide: boolean, onOpen: (list: YearView["photos"]) => void, onPick: (k: Kept) => void): PageDef[] {
  const out = frontPages(v, onOpen);
  for (const m of monthsOf(v.keepsakes, v.photos)) {
    const name = NAMES[m.month - 1]!;
    const foot = (
      <Link to={m.href}>
        Everything from {name} <span aria-hidden="true">→</span>
      </Link>
    );
    pagesOf(m.dates, hasMany).forEach((dates, i) =>
      out.push({
        key: i ? `m${m.month}-${i}` : `m${m.month}`,
        tab: i ? undefined : { label: name.slice(0, 3), says: `${name}: ${m.dates.length} ${plural(m.dates.length, "date", "dates")}` },
        node: <ScrapPage m={m} dates={dates} first={i === 0} page={out.length} year={v.year} onPick={onPick} />,
        foot,
        // The small prints use the small copies, which come first anyway.
        photos: dates.flatMap((k) => k.photos.slice(0, 2).map((p) => p.url)),
      }),
    );
  }
  out.push({ key: "next", node: <NextPage /> });
  if (wide && out.length % 2) out.push({ key: "back", node: <BackCover /> });
  return out;
}

function Year({ v }: { v: YearView }) {
  const { year, dates, to_come: toCome } = v;
  const stage = useRef<HTMLDivElement>(null);
  const [ticked, setTicked] = useState<number[]>([]);
  const [cap, setCap] = useState("");
  const [playing, setPlaying] = useState(false);
  const wide = useWide();
  const [held, setHeld] = useState<Kept | null>(null);
  const [viewing, setViewing] = useState<{
    list: YearView["photos"];
    at: number;
  } | null>(null);

  useEye(stage);
  // Every small copy, once the page itself is up: after that no photo in the book or the story is ever a blank.
  useEffect(() => {
    const t = setTimeout(() => warm(v.photos.map((p) => thumbOf(p.url))), 900);
    return () => clearTimeout(t);
  }, [v.photos]);
  // Coming back from a month's page (#book), or from Kept to the photos (#wall), opens the page there.
  const { hash } = useLocation();
  useEffect(() => {
    if (hash === "#book" || hash === "#wall") document.getElementById(hash.slice(1))?.scrollIntoView?.({ block: "start" });
  }, [hash]);
  useEffect(() => {
    if (!stage.current) return;
    dealIn(stage.current, year);
  }, [year]);

  const shareIds = new Set(v.share.photos.map((p) => p.id));
  const wall = v.photos.filter((p) => shareIds.has(p.id));
  const tick = (id: number, on: boolean) => {
    if (!on) {
      setCap("");
      setTicked((t) => t.filter((x) => x !== id));
    } else if (ticked.length >= MAX_PHOTOS) {
      setCap(`Up to ${MAX_PHOTOS} photos fit in the picture.`);
    } else {
      setCap("");
      setTicked((t) => (t.includes(id) ? t : [...t, id]));
    }
  };

  // One list for as long as the year and the screen are the same: the book works out what turns from it.
  const pages = useMemo(() => bookPages(v, wide, (list) => setViewing({ list, at: 0 }), setHeld), [v, wide]);

  const oldest = v.years[v.years.length - 1];
  const showYears =
    v.years.length > 1 || (v.years.length === 1 && v.years[0] !== year);

  return (
    <div className="y-stage" ref={stage}>
      <Defs />
      <Lights />
      {playing && <YearStory v={v} onClose={() => setPlaying(false)} />}

      <nav className="m-top" aria-label="Back">
        <Link className="m-back" to="/joy/calendar">
          <span aria-hidden="true">←</span> Calendar
        </Link>
      </nav>
      {showYears && (
        <nav className="y-years" aria-label="Other years">
          <ul>
            {v.years.map((yy) => (
              <li key={yy}>
                <Link
                  to={`/joy/year/${yy}`}
                  aria-current={yy === year ? "page" : undefined}
                >
                  {yy}
                </Link>
              </li>
            ))}
          </ul>
        </nav>
      )}

      <header className="y-head">
        <div className="y-head-text">
          <p className="y-eyebrow">Our year in the jar</p>
          {dates > 0 ? (
            <>
              <h1 className="y-title">
                <span className="y-count">
                  {dates}
                  <svg
                    className="y-count-ink"
                    viewBox="0 0 150 34"
                    aria-hidden="true"
                  >
                    <path className="y-ink" d="M6,22 C44,34 100,32 144,8" />
                  </svg>
                </span>
                <span className="y-count-word">
                  {plural(dates, "date", "dates")} kept
                  <br /> in {year}
                </span>
              </h1>
              <div className="y-acts">
                <button type="button" className="ys-play" onClick={() => setPlaying(true)}>
                  Play our year
                </button>
                <MusicButton dates={v.keepsakes} />
              </div>
              {toCome > 0 && (
                <p className="y-sub">
                  …and {toCome} more on the calendar, still to come.
                </p>
              )}
            </>
          ) : (
            <h1 className="y-title y-title-empty">Our {year}</h1>
          )}
          {v.sealed_mine > 0 && (
            <p className="y-sealed">
              <span className="y-wax" aria-hidden="true"></span>+{v.sealed_mine}{" "}
              {plural(v.sealed_mine, "surprise", "surprises")} still sealed —{" "}
              {v.sealed_mine === 1 ? "it'll join" : "they'll join"} once
              revealed
            </p>
          )}
        </div>
        <YearJar
          year={year}
          dates={v.keepsakes}
          onShake={(jar) => {
            const r = jar.getBoundingClientRect();
            jarShaken();
            if (stage.current) stirLights(stage.current, r.left + r.width / 2);
            if (dates > 0) burst({ x: r.left + r.width / 2, y: r.top + r.height * 0.3, n: 18, colors: ["#FFE7A3", "#FFD479", "#FFF6DC"], kinds: ["spark"], power: 420, spread: 120, size: 9, gravity: 260, life: 1.5 });
          }}
        />
      </header>

      {dates === 0 ? (
        <section className="y-empty grain" aria-labelledby="y-empty-h">
          {oldest !== undefined && oldest - year > 0 ? (
            <>
              <h2 id="y-empty-h">Before the jar</h2>
              <p>
                No dates kept in {year}: this was before our first slip. Our
                story starts in <Link to={`/joy/year/${oldest}`}>{oldest}</Link>
                .
              </p>
              <p className="y-empty-hand hand" aria-hidden="true">
                every jar starts empty
              </p>
            </>
          ) : (
            <>
              <h2 id="y-empty-h">This page is still blank</h2>
              <p>
                No dates kept in {year}
                {toCome > 0 &&
                  ` yet: ${toCome} ${toCome === 1 ? "is" : "are"} still to come`}
                . Every slip we keep this year will land here, month by month.
              </p>
              <p className="y-empty-act">
                <Link className="btn btn-stamp" to="/joy">
                  Draw a slip
                </Link>
              </p>
              <p className="y-empty-hand hand" aria-hidden="true">
                the best pages start empty
              </p>
            </>
          )}
        </section>
      ) : (
        <>
          <div className="y-spread" id="book">
            <div className="y-postmark" aria-hidden="true">
              <svg viewBox="0 0 210 130" width="210" height="130">
                <defs>
                  <path
                    id="y-ring"
                    d="M150,65 m-46,0 a46,46 0 1,1 92,0 a46,46 0 1,1 -92,0"
                  />
                </defs>
                <path
                  className="y-pm-wave"
                  d="M4,46 C18,36 30,56 44,46 S70,36 84,46 S98,52 106,46M4,64 C18,54 30,74 44,64 S70,54 84,64 S98,70 104,64M4,82 C18,72 30,92 44,82 S70,72 84,82 S98,88 106,82"
                />
                <circle cx="150" cy="65" r="56" className="y-pm-ring" />
                <circle
                  cx="150"
                  cy="65"
                  r="34"
                  className="y-pm-ring y-pm-inner"
                />
                <text className="y-pm-arc">
                  <textPath href="#y-ring">
                    KEPT IN THE JAR · JUST US · {year} ·
                  </textPath>
                </text>
                <text x="150" y="73" textAnchor="middle" className="y-pm-year">
                  {year}
                </text>
              </svg>
            </div>

            <Book name={String(year)} pages={pages} wide={wide} cover={<CoverArt year={year} dates={dates} />} />
          </div>

          {v.keepsakes.length > 0 && (
            <section
              className="y-shelf y-page y-page-wall"
              id="kept"
              aria-labelledby="y-shelf-h"
            >
              <KeepsakeDefs />
              <div className="y-sec-head">
                <h2 id="y-shelf-h" className="y-hand-h">
                  Our museum
                </h2>
                <p className="y-hand-label">
                  everything we kept in {year}, one keepsake for every date ♡
                </p>
                <p className="y-museum-link">
                  <Link to="/joy/museum">
                    Walk through the whole museum{" "}
                    <span aria-hidden="true">→</span>
                  </Link>
                </p>
              </div>
              <ol className="y-keepsakes" data-room="shelves">
                {museum(v.keepsakes).map(({ d, times }, i) => (
                  <MuseumPiece key={i} d={d} i={i} times={times} />
                ))}
              </ol>
            </section>
          )}

          {v.photos.length > 0 && (
            <section
              className="y-wall y-page y-page-wall"
              id="wall"
              aria-labelledby="y-wall-h"
            >
              <div className="y-sec-head">
                <h2 id="y-wall-h" className="y-hand-h">
                  The photo wall
                </h2>
                <p className="y-hand-label">
                  {v.photos.length} {plural(v.photos.length, "photo", "photos")}{" "}
                  ♡
                </p>
              </div>
              <ul className="y-photos" data-room="hangs">
                {v.photos.map((p, at) => (
                  <li
                    className="y-polaroid"
                    key={p.id}
                    style={{ "--r": p.id % 5 } as React.CSSProperties}
                  >
                    <figure>
                      <span className="y-tape" aria-hidden="true"></span>
                      <button
                        type="button"
                        className="y-frame y-open"
                        onClick={() => setViewing({ list: v.photos, at })}
                        aria-label={`Open photo ${at + 1} of ${v.photos.length}: ${p.title}, ${p.when}`}
                      >
                        <img
                          src={printOf(p.url)}
                          style={under(p.url)}
                          fetchPriority="low"
                          alt={`Photo from ${p.title}, ${p.when}`}
                          loading="lazy"
                          decoding="async"
                          width={480}
                          height={600}
                        />
                      </button>
                      <figcaption>
                        <span className="y-cap-title">{p.title}</span>{" "}
                        <span className="y-cap-when">{p.when}</span>
                      </figcaption>
                    </figure>
                    {shareIds.has(p.id) && (
                      <label className="y-pick">
                        <input
                          type="checkbox"
                          className="y-pick-in"
                          checked={ticked.includes(p.id)}
                          onChange={(e) => tick(p.id, e.target.checked)}
                        />{" "}
                        Include in picture
                      </label>
                    )}
                  </li>
                ))}
              </ul>
            </section>
          )}

          <SharePanel
            data={v.share}
            ticked={ticked}
            hasWall={wall.length > 0}
            say={cap}
          />
        </>
      )}
      <Held kept={held} year={year} onClose={() => setHeld(null)} onPhotos={(k, at) => setViewing({ list: k.photos, at })} />
      <PhotoViewer
        photos={(viewing?.list ?? []).map((p) => ({
          url: p.url,
          alt: `Photo from ${p.title}, ${p.when}`,
          caption: `${p.title} · ${p.when}`,
        }))}
        start={viewing?.at ?? null}
        onClose={() => setViewing(null)}
      />
    </div>
  );
}

/** One piece in Our museum: the keepsake in its case, and a placard. Hovering or focusing it plays its moment. */
type YearKeep = YearView["keepsakes"][number];

/** The museum's pieces: every drawn keepsake on its own, and anything kept again and again (a
 *  regular night, the same café) once, with how many times, so twelve chai tickets don't bury the rest. */
function museum(all: YearKeep[]): { d: YearKeep; times: number }[] {
  const out: { d: YearKeep; times: number }[] = [];
  const seen = new Map<string, { d: YearKeep; times: number }>();
  for (const d of all) {
    if (keepsakeOf(d.made, d.slip_key, d.visit)) {
      out.push({ d, times: 1 });
      continue;
    }
    const g = seen.get(d.slip_key);
    if (g) {
      g.times += 1;
      g.d = d; // the latest visit opens its month
    } else {
      const n = { d, times: 1 };
      seen.set(d.slip_key, n);
      out.push(n);
    }
  }
  return out;
}

function MuseumPiece({
  d,
  i,
  times,
}: {
  d: YearKeep;
  i: number;
  times: number;
}) {
  const [live, setLive] = useState(false);
  const scene = keepsakeOf(d.made, d.slip_key, d.visit);
  const name = scene?.name;
  return (
    <li
      className={scene ? "y-has-scene" : times > 1 ? "y-stack" : undefined}
      style={{ "--r": i % 5, "--n": Math.min(times, 4) } as React.CSSProperties}
    >
      <Link
        to={d.href}
        aria-label={`${name ? name + ": " : ""}${d.title}, ${times > 1 ? `${times} times, last on ` : ""}${d.day}. Open that month`}
        onPointerEnter={(e) => e.pointerType === "mouse" && setLive(true)}
        onPointerLeave={() => setLive(false)}
        onFocus={() => setLive(true)}
        onBlur={() => setLive(false)}
      >
        <span className="y-vitrine">
          {times > 1 && (
            <span className="y-times" aria-hidden="true">
              ×{times}
            </span>
          )}
          {scene ? (
            <SceneArt scene={scene} open={live} />
          ) : (
            <Keepsake d={d} no={i + 1} />
          )}
        </span>
        <span className="y-plank" aria-hidden="true" />
        <span className="y-placard" aria-hidden="true">
          {name && <span className="y-placard-name">{name}</span>}
          <span className="y-placard-what">
            {d.title}, {times > 1 ? `${times} times, last ${d.day}` : d.day}
          </span>
        </span>
      </Link>
    </li>
  );
}
