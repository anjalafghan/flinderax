import { JarLoading } from "../components/JarLoading";
import { useEffect, useRef, useState } from "react";
import { Link, Navigate, useLocation, useNavigate, useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { getYear, getYearGo, yearKeys, type YearView } from "../year/api";
import { Defs, Jar, Lights } from "../year/Decor";
import { YearStory } from "../year/YearStory";
import { BestNight, Cost, Doodles, KindsSec, Rhythm } from "../year/Album";
import { Book, type Spread } from "../year/book/Book";
import { CoverArt } from "../year/book/CoverArt";
import { Held, PopMonth } from "../year/book/PopMonth";
import { NAMES, hasMoney, monthsOf, type Pop } from "../year/book/spreads";
import { useEye } from "../year/book/useEye";
import { useWide } from "../year/book/useWide";
import { PhotoViewer } from "../components/PhotoViewer";
import { SharePanel } from "../year/SharePanel";
import { MAX_PHOTOS } from "../year/layout";
import { burst, PAPERS } from "@/motion/fx";
import { dealIn, dropSlips, rattle } from "../year/motion";
import { ApiError } from "../api";
import { mapGoTo } from "../paths";
import { errText } from "../components/useBusy";
import { Keepsake, KeepsakeDefs } from "../keepsakes/Keepsake";
import { SceneArt } from "../keepsakes/Scene";
import { sceneFor } from "../keepsakes/scene-find";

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

/** The pages before the months: one spread in an open book, a page for each part on a flip pad. */
function frontPages(v: YearView, wide: boolean, onOpen: (list: YearView["photos"]) => void): Spread[] {
  const money = hasMoney(v);
  const rhythm = <Rhythm v={v} />;
  const best = v.best && <BestNight v={v} onOpen={onOpen} />;
  if (wide)
    return [
      {
        key: "year",
        label: "Our year",
        says: "Our year",
        pages: [
          <article key="l" className="y-page y-page-l">
            {rhythm}
            {/* with no money page, the kinds of night go right so the spread stays balanced */}
            {money && <KindsSec v={v} />}
            <Doodles heart />
          </article>,
          <article key="r" className="y-page y-page-r">
            {money && <Cost v={v} />}
            {best}
            {!money && <KindsSec v={v} />}
            <Doodles />
          </article>,
        ],
      },
    ];
  const page = (key: string, label: string, says: string, body: React.ReactNode): Spread => ({ key, label, says, pages: [<article key={key} className="y-page">{body}<Doodles heart={key === "year"} /></article>] });
  return [
    page("year", "Our year", "Our year, month by month", rhythm),
    ...(v.kinds.length > 0 ? [page("kinds", "Mostly", "What kind of nights", <KindsSec v={v} />)] : []),
    ...(money ? [page("cost", "Cost", "What it cost us", <Cost v={v} />)] : []),
    ...(best ? [page("best", "Best", "Our best night", best)] : []),
  ];
}

function Year({ v }: { v: YearView }) {
  const { year, dates, to_come: toCome } = v;
  const stage = useRef<HTMLDivElement>(null);
  const [ticked, setTicked] = useState<number[]>([]);
  const [cap, setCap] = useState("");
  const [playing, setPlaying] = useState(false);
  const wide = useWide();
  const [held, setHeld] = useState<Pop | null>(null);
  const [viewing, setViewing] = useState<{
    list: YearView["photos"];
    at: number;
  } | null>(null);

  useEye(stage);
  // Coming back from a month's page (#book), or from Kept to the photos (#wall), opens the page there.
  const { hash } = useLocation();
  useEffect(() => {
    if (hash === "#book" || hash === "#wall") document.getElementById(hash.slice(1))?.scrollIntoView?.({ block: "start" });
  }, [hash]);
  useEffect(() => {
    if (!stage.current) return;
    dropSlips(stage.current);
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

  const months = monthsOf(v.keepsakes, v.photos);
  const front = frontPages(v, wide, (list) => setViewing({ list, at: 0 }));
  const spreads: Spread[] = [
    ...front,
    ...months.map((m) => ({
      key: `m${m.month}`,
      label: NAMES[m.month - 1]!.slice(0, 3),
      says: `${NAMES[m.month - 1]}: ${m.pops.length} ${plural(m.pops.length, "date", "dates")}`,
      lies: true,
      pages: (wide ? (["left", "right"] as const) : (["one"] as const)).map((side) => <PopMonth key={side} m={m} year={year} side={side} onPick={setHeld} />),
      foot: (
        <>
          <p>Tap a date to pick it up, drag to look around</p>
          <Link to={m.href}>
            Everything from {NAMES[m.month - 1]} <span aria-hidden="true">→</span>
          </Link>
        </>
      ),
    })),
  ];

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
              <button type="button" className="ys-play" onClick={() => setPlaying(true)}>
                Play our year
              </button>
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
        <button
          type="button"
          className="y-jar-tap"
          aria-label={dates > 0 ? `Shake the jar: ${dates} ${plural(dates, "slip", "slips")} in ${year}` : "Shake the empty jar"}
          onClick={(e) => {
            rattle(e.currentTarget);
            if (dates === 0) return;
            const r = e.currentTarget.getBoundingClientRect();
            burst({ x: r.left + r.width * 0.46, y: r.top + r.height * 0.2, n: 26, colors: PAPERS, kinds: ["paper", "heart"], power: 520, spread: 70, size: 13 });
          }}
        >
          <Jar year={year} dates={dates} slips={v.jar_slips} />
        </button>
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

            <Book name={String(year)} spreads={spreads} wide={wide} cover={<CoverArt year={year} dates={dates} />} />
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
                          src={p.url}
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
      <Held pop={held} year={year} onClose={() => setHeld(null)} onPhotos={(p) => setViewing({ list: p.photos, at: 0 })} />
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
    if (sceneFor(d.slip_key, d.visit)) {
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
  const scene = sceneFor(d.slip_key, d.visit);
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
