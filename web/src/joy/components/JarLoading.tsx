/**
 * What an Us page shows while it opens: the jar's outline, always in the same place, so the section, the
 * page's code and its data waiting one after another read as one wait. `children` says it in words for
 * a screen reader.
 */
export function JarLoading({ children = "Loading…" }: { children?: string }) {
  return (
    <div className="loading" role="status">
      <svg viewBox="0 0 120 150" aria-hidden="true" className="jar-outline">
        <rect x="30" y="8" width="60" height="16" rx="5" />
        <path d="M36 24v8c0 7-18 11-18 30v60c0 12 8 20 20 20h44c12 0 20-8 20-20V62c0-19-18-23-18-30v-8" />
        <path d="M34 108h52M40 122h40" />
      </svg>
      <span className="visually-hidden">{children}</span>
    </div>
  );
}
