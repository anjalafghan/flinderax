/** The front of the book: teal cloth, a pasted label in our own letters, the jar pressed into it and an elastic to hold it shut. */
export function CoverArt({ year, dates }: { year: number; dates: number }) {
  return (
    <>
      <span className="visually-hidden">Open the book of {year}</span>
      <span className="bc-label" aria-hidden="true">
        <span className="bc-our">Our</span>
        <span className="bc-year">{year}</span>
        <span className="bc-n">
          {dates} {dates === 1 ? "date" : "dates"}, so far
        </span>
      </span>
      <svg className="bc-jar" viewBox="0 0 120 140" aria-hidden="true">
        <path d="M36 14h48M40 14v12C28 32 18 40 18 56v56c0 10 7 16 17 16h50c10 0 17-6 17-16V56c0-16-10-24-22-30V14" />
        <path d="M60 104S38 90 34 76c-3-10 4-18 13-18 6 0 10 3 13 8 3-5 7-8 13-8 9 0 16 8 13 18-4 14-26 28-26 28z" />
      </svg>
      <span className="bc-band" aria-hidden="true" />
    </>
  );
}
