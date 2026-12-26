// The pages at the front of the year book: our months in hearts, what kind of nights, what it cost, the best one.
import { useRef } from "react";
import { Link } from "react-router-dom";

import { printOf } from "../photo";
import type { YearView } from "./api";
import { DuskArt } from "./BestPhoto";
import { useBook } from "./book/open";
import { useRest } from "./useRest";
import { under } from "./warm";

const plural = (n: number, one: string, many: string) => (n === 1 ? one : many);

export function KindsSec({ v }: { v: YearView }) {
  if (v.kinds.length === 0) return null;
  return (
    <section className="y-sec y-kinds" aria-labelledby="y-kinds-h">
      <h2 id="y-kinds-h" className="y-hand-h y-hand-h-s">
        {v.vibe_label
          ? `Mostly ${v.vibe_label.toLowerCase()}`
          : "Our kind of night"}
      </h2>
      <ul className="y-strip">
        {v.kinds.map((k) => (
          <li
            key={k.key}
            data-kind={k.key}
            style={{ "--w": k.pct } as React.CSSProperties}
          >
            <span className="y-washi" aria-hidden="true"></span>
            <span>
              {k.label} · {k.n}
            </span>
          </li>
        ))}
      </ul>
      {v.tags.length > 0 && (
        <div className="y-mostly">
          <p className="y-hand-label">mostly</p>
          <ul className="y-tags" aria-label="Top tags">
            {v.tags.map((t) => (
              <li key={t}>{t}</li>
            ))}
          </ul>
        </div>
      )}
      {v.best_kind && <p className="y-hand-sub">{v.best_kind} ♡</p>}
    </section>
  );
}

const tallyPath = (g: number) =>
  (g >= 1 ? "M6,4 L5,36" : "") +
  (g >= 2 ? "M14,5 L14,35" : "") +
  (g >= 3 ? "M22,4 L23,36" : "") +
  (g >= 4 ? "M30,5 L29,35" : "") +
  (g >= 5 ? "M1,28 L36,10" : "");

export function Rhythm({ v }: { v: YearView }) {
  const { open } = useBook();
  const { year, dates, to_come: toCome } = v;
  return (
    <section
      className="y-sec y-rhythm"
      aria-labelledby="y-months-h"
    >
      <div className="y-sec-head">
        <h2 id="y-months-h" className="y-hand-h">
          {v.busiest ? `Our ${v.busiest}` : "Month by month"}
        </h2>
        <svg
          className="y-dash"
          viewBox="0 0 400 10"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <path d="M2,5 Q50,1 100,5 T200,5 T300,5 T398,5" />
        </svg>
        {v.busiest && (
          <p className="y-busiest-note">
            <svg
              className="y-arrow"
              viewBox="0 0 40 30"
              aria-hidden="true"
            >
              <path d="M4,4 C9,17 19,24 34,24M26,18 L34,24 L26,29" />
            </svg>
            ({v.busiest_n} {plural(v.busiest_n, "date", "dates")},
            our busiest month)
          </p>
        )}
      </div>
      <ol className="y-dots">
        {v.months.map((m, i) => (
          <li
            key={m.name}
            className={`y-mo${m.pct === 100 && m.n > 0 ? " is-busiest" : ""}`}
          >
            <span className="y-mo-dots" aria-hidden="true">
              {Array.from({ length: Math.min(m.n, 9) }, (_, k) => (
                <svg key={k}>
                  <use href="#y-heart" />
                </svg>
              ))}
            </span>
            {m.n > 0 ? (
              <Link
                className="y-mo-l y-mo-a"
                to={`/joy/year/${year}/${i + 1}`}
                onClick={(e) => {
                  if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
                  e.preventDefault();
                  open(`m${i + 1}`);
                }}
              >
                <span aria-hidden="true">{m.letter}</span>
                {m.pct === 100 && (
                  <svg
                    className="y-circle"
                    viewBox="0 0 40 36"
                    aria-hidden="true"
                  >
                    <path
                      className="y-ink"
                      d="M30,6 C20,1 5,6 4,18 C3,30 20,34 30,29 C38,25 39,12 26,5"
                    />
                  </svg>
                )}
                <span className="visually-hidden">
                  {m.name}: {m.n} {plural(m.n, "date", "dates")}
                </span>
              </Link>
            ) : (
              <>
                <span className="y-mo-l" aria-hidden="true">
                  {m.letter}
                </span>
                <span className="visually-hidden">
                  {m.name}: no dates
                </span>
              </>
            )}
          </li>
        ))}
      </ol>
      <div className="y-tally-row">
        <div className="y-tally-col">
          <p className="y-hand-label">our tally:</p>
          <div
            className="y-tally"
            role="img"
            aria-label={`${dates} ${plural(dates, "date", "dates")} kept in ${year}`}
          >
            {v.tally.map((g, i) => (
              <svg
                key={i}
                viewBox="0 0 44 40"
                width="44"
                height="40"
                aria-hidden="true"
              >
                <path d={tallyPath(g)} />
              </svg>
            ))}
            {v.tally_more > 0 && (
              <span className="y-hand-label">
                +{v.tally_more} more
              </span>
            )}
          </div>
          <p className="y-hand-big">
            {dates} {plural(dates, "date", "dates")} in {year}
          </p>
          {toCome === 0 && (
            <p className="y-hand-label">(room for more ♡)</p>
          )}
        </div>
        {v.streak_weeks > 1 && (
          <div className="y-note">
            <span
              className="y-tape y-tape-dot"
              aria-hidden="true"
            ></span>
            <p className="y-note-card">
              <strong>{v.streak_weeks} weeks</strong> in a row ♡
            </p>
          </div>
        )}
      </div>
    </section>
  );
}

export function Cost({ v }: { v: YearView }) {
  const { year } = v;
  return (
    <section className="y-sec y-cost" aria-labelledby="y-cost-h">
      <div className="y-sec-head">
        <h2 id="y-cost-h" className="y-hand-h">
          What it cost us
        </h2>
        <svg
          className="y-dash"
          viewBox="0 0 400 10"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <path d="M2,5 Q50,9 100,5 T200,5 T300,5 T398,5" />
        </svg>
      </div>
      <div className="y-ticket-wrap">
        <span
          className="y-tape y-tape-stripe"
          aria-hidden="true"
        ></span>
        <div className="y-ticket">
          <div className="y-ticket-stub" aria-hidden="true">
            <span>ADMIT TWO · {year}</span>
          </div>
          <div className="y-ticket-body">
            {v.year_total ? (
              <>
                <p className="y-ticket-k">Spent in {year}</p>
                <p className="y-ticket-big">{v.year_total}</p>
                {v.budget_note && (
                  <p className="y-ticket-line">
                    on a budget of {v.budget_note}
                  </p>
                )}
              </>
            ) : (
              v.money && (
                <>
                  <p className="y-ticket-k">Spent on our dates</p>
                  <p className="y-ticket-big">{v.money.spent}</p>
                </>
              )
            )}
            {v.money && (
              <p
                className={`y-ticket-line${v.money.over ? " is-over" : ""}`}
              >
                {v.money.diff}{" "}
                <span>
                  (on the {v.money.n}{" "}
                  {plural(v.money.n, "date", "dates")} we logged)
                </span>
              </p>
            )}
            {v.cabs && (
              <p className="y-ticket-line">
                <span>plus {v.cabs} getting there</span>
              </p>
            )}
          </div>
        </div>
      </div>
      {v.year_total && (
        <div className="y-blot-chart">
          <p className="y-hand-label">
            each blot is a month; bigger means we spent more
            {v.budget_note && ", coral when over"}
          </p>
          <ol className="y-blots">
            {v.month_blots.map((b, i) => (
              <li
                key={i}
                className={`${b.over ? "is-over" : ""}${b.r === "0.0" ? " is-none" : ""}`}
                style={{ "--r": b.r } as React.CSSProperties}
              >
                <span
                  className="y-blot"
                  aria-hidden="true"
                ></span>
                <span className="y-mo-l" aria-hidden="true">
                  {b.letter}
                </span>
                <span className="visually-hidden">{b.text}</span>
              </li>
            ))}
          </ol>
          <p className="y-hand-label">
            dinners that weren’t a slip count too
          </p>
        </div>
      )}
    </section>
  );
}

export function BestNight({ v, onOpen }: { v: YearView; onOpen: (list: YearView["photos"]) => void }) {
  const ref = useRef<HTMLElement>(null);
  useRest(ref);
  const best = v.best;
  if (!best) return null;
  const photos = v.photos.filter((p) => p.date_id === best.date_id);
  return (
    <section ref={ref} className="y-sec y-best" aria-labelledby="y-best-h">
      <div className="y-print-wrap">
        <div className="y-sway">
          <span
            className="y-tape y-tape-stripe"
            aria-hidden="true"
          ></span>
          <figure className="y-print">
            <span className="y-print-photo">
              {best.photo ? (
                <button
                  type="button"
                  className="y-open"
                  onClick={() => onOpen(photos.length > 0 ? photos : v.photos)}
                  aria-label={
                    photos.length > 1
                      ? `Open the ${photos.length} photos from ${best.title}`
                      : `Open the photo from ${best.title}`
                  }
                >
                  <img
                    src={printOf(best.photo)}
                    alt={`Photo from ${best.title}`}
                    decoding="async"
                    width={480}
                    height={600}
                    style={under(best.photo)}
                  />
                </button>
              ) : (
                <DuskArt />
              )}
            </span>
            <figcaption>
              <span id="y-best-h" className="y-cap-big">
                our best night ♡
              </span>
              <span className="y-cap-small">{best.when}</span>
            </figcaption>
          </figure>
          <svg
            className="y-print-heart y-beat"
            aria-hidden="true"
          >
            <use href="#y-heart" />
          </svg>
        </div>
      </div>
      <div className="y-best-text">
        <h3 className="y-hand-h y-hand-h-s">{best.title}</h3>
        <p
          className="y-stars-big"
          role="img"
          aria-label={`${best.rating} out of 5 stars`}
        >
          {[1, 2, 3, 4, 5].map((n) => (
            <svg
              key={n}
              className={
                n <= best.rating ? "is-on" : ""
              }
              aria-hidden="true"
            >
              <use href="#y-star" />
            </svg>
          ))}
        </p>
        {best.note && (
          <p className="y-hand-line">“{best.note}”</p>
        )}
        {best.more > 0 && (
          <p className="y-hand-line">
            and {best.more} more{" "}
            {best.rating === 5
              ? "five-star"
              : `${best.rating}-star`}{" "}
            {plural(best.more, "night", "nights")}
          </p>
        )}
        {v.rated > 0 && v.avg_rating && (
          <div
            className="y-gave"
            role="group"
            aria-label={`Stars we gave: ${v.rating_line}`}
          >
            <p className="y-hand-label">stars we gave:</p>
            {v.rating_rows.map((rr) => (
              <p
                className="y-gave-row"
                aria-hidden="true"
                key={rr.stars}
              >
                <span className="y-stars-small">
                  {Array.from({ length: rr.stars }, (_, k) => (
                    <svg key={k}>
                      <use href="#y-star" />
                    </svg>
                  ))}
                </span>{" "}
                × {rr.n}
              </p>
            ))}
            <p className="y-hand-label">
              {v.avg_rating} on average across {v.rated} rated{" "}
              {plural(v.rated, "night", "nights")}
            </p>
          </div>
        )}
      </div>
    </section>
  );
}

/** The little drawings at the foot of a page. */
export function Doodles({ heart = false }: { heart?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  useRest(ref);
  return (
    <div ref={ref} className="y-doodles" aria-hidden="true">
      <svg className="y-doodle-sparkle">
        <use href="#y-sparkle" />
      </svg>
      {heart && (
        <svg className="y-doodle-heart y-beat">
          <use href="#y-heart" />
        </svg>
      )}
    </div>
  );
}
