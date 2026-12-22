import { useEffect, useRef, useState } from "react";
import { useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import "../styles/index.css";
import "../styles/app.css";
import { getEnvelope, keys } from "../api";
import { burst, PAPERS } from "@/motion/fx";
import { Countdown, ScratchHint } from "../envelope/Sealed";
import { prefersReducedMotion } from "@/utils/motion";

/** The date, arriving in a sealed envelope. Public (no login) and bare (no app chrome). */
export default function EnvelopePage() {
  const { token = "" } = useParams();
  const q = useQuery({
    queryKey: keys.envelope(token),
    queryFn: () => getEnvelope(token),
    retry: false,
    staleTime: Infinity,
    // Sealed and open in their hands: look now and then, so it opens there the moment it is revealed.
    refetchInterval: (query) => (query.state.data?.sealed ? 12_000 : false),
  });
  const [open, setOpen] = useState(false);
  /** It was sealed when they opened it, and has been revealed since. */
  const [wasSealed, setWasSealed] = useState(false);
  const [out, setOut] = useState(false);
  const envelope = useRef<HTMLDivElement>(null);
  const letter = useRef<HTMLElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const env = q.data;
  if (env?.sealed && !wasSealed) setWasSealed(true);
  const revealedNow = wasSealed && !!env && !env.sealed;

  useEffect(() => () => clearTimeout(timer.current), []);

  // Only the people with the link: keep it out of search.
  useEffect(() => {
    const m = document.createElement("meta");
    m.name = "robots";
    m.content = "noindex";
    document.head.appendChild(m);
    return () => m.remove();
  }, []);

  useEffect(() => {
    const prev = document.title;
    document.title = env
      ? env.from
        ? `${env.from} sent you a date · joy`
        : "A note from our jar · joy"
      : "joy";
    return () => {
      document.title = prev;
    };
  }, [env]);

  const still = prefersReducedMotion();

  // The planner has just revealed it, with the letter open here: the big moment happens in their hands.
  useEffect(() => {
    if (!revealedNow || !out || still) return;
    letter.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    title.current?.focus({ preventScroll: true });
    try {
      navigator.vibrate?.([20, 60, 20, 60, 60]);
    } catch {
      /* not supported */
    }
    burst({ x: innerWidth / 2, y: innerHeight * 0.4, n: 46, colors: ["#FDA4AF", "#FF6B81", "#FFD1D8"], kinds: ["heart"], power: 760, spread: 180, size: 18, gravity: 460, life: 2.2 });
    burst({ x: 0, y: innerHeight * 0.75, n: 70, colors: PAPERS, power: 1100, angle: -60, spread: 22, life: 2.6 });
    burst({ x: innerWidth, y: innerHeight * 0.75, n: 70, colors: PAPERS, power: 1100, angle: -120, spread: 22, life: 2.6 });
  }, [revealedNow, out, still]);

  const openIt = () => {
    if (open) return;
    setOpen(true);
    try {
      navigator.vibrate?.(10);
    } catch {
      /* not supported */
    }
    const wax = envelope.current?.querySelector(".env-seal")?.getBoundingClientRect();
    if (wax && !still) {
      const x = wax.left + wax.width / 2;
      const y = wax.top + wax.height / 2;
      burst({ x, y, n: 26, colors: ["#FDA4AF", "#E8788A", "#C9566A"], kinds: ["shard"], power: 460, spread: 180, size: 9, life: 1 });
    }
    timer.current = setTimeout(
      () => {
        setOut(true);
        if (!still) {
          burst({ x: innerWidth / 2, y: innerHeight * 0.42, n: 30, colors: ["#FDA4AF", "#FF6B81", "#FFD1D8"], kinds: ["heart"], power: 620, spread: 150, size: 16, gravity: 480, life: 1.9 });
          burst({ x: innerWidth / 2, y: innerHeight * 0.42, n: 50, colors: PAPERS, power: 820, spread: 100, life: 2.2 });
        }
        requestAnimationFrame(() => {
          letter.current?.scrollIntoView?.({
            behavior: still ? "auto" : "smooth",
            block: "start",
          });
          title.current?.focus({ preventScroll: true });
        });
      },
      still ? 0 : 1500,
    );
  };

  /** The envelope leans towards a finger or pointer. */
  const lean = (e: React.PointerEvent) => {
    const el = envelope.current;
    if (!el || open || still) return;
    el.style.setProperty("--ry", `${(e.clientX / innerWidth - 0.5) * 26}deg`);
    el.style.setProperty("--rx", `${(0.5 - e.clientY / innerHeight) * 18}deg`);
  };

  return (
    <div className="joy grain joy-bare" data-page="envelope" data-sealed={env?.sealed || undefined} onPointerMove={lean}>
      <main id="main">
        <div className="js">
          {q.isPending ? (
            <p className="loading" role="status">
              Opening…
            </p>
          ) : q.isError || !env ? (
            <div className="env-page">
              <h1 className="env-to" role="status">
                This envelope is no longer here.
              </h1>
              <p className="env-hint">
                It may have been opened or replaced. Ask them to send it again.
              </p>
            </div>
          ) : (
            <div className="env-page">
              <p className="env-to">
                {env.to
                  ? `For ${env.to}${env.from ? `, from ${env.from}` : ""}`
                  : "From our jar"}
              </p>

              <div className={`env${open ? " is-open" : ""}${out ? " is-gone" : ""}`} id="env" ref={envelope}>
                <div className="env-glow" aria-hidden="true" />
                <div className="env-back" aria-hidden="true"></div>
                <div className="env-peek" aria-hidden="true">
                  <p className="env-peek-k">{env.kicker}</p>
                  <p className="env-peek-t">{env.title}</p>
                </div>
                <div className="env-pocket" aria-hidden="true"></div>
                <div className="env-flap" aria-hidden="true"></div>
                <button
                  className="env-seal"
                  id="env-open"
                  type="button"
                  aria-controls="letter"
                  aria-expanded={open}
                  disabled={open}
                  onClick={openIt}
                >
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M12 20.3c-4.6-3.2-8.3-6.4-8.3-10.4 0-2.6 2-4.6 4.4-4.6 1.6 0 3 .9 3.9 2.2.9-1.3 2.3-2.2 3.9-2.2 2.4 0 4.4 2 4.4 4.6 0 4-3.7 7.2-8.3 10.4z" />
                  </svg>
                  <span className="visually-hidden">Open the envelope</span>
                  <i className="env-half" aria-hidden="true" />
                  <i className="env-half" aria-hidden="true" />
                </button>
              </div>
              <p className="env-hint" id="env-hint">
                {open ? "" : "Tap the seal to open it"}
              </p>

              <article
                key={env.sealed ? "sealed" : "open"}
                ref={letter}
                className={`env-letter grain${env.sealed ? " is-sealed" : ""}${out ? " is-out" : ""}${revealedNow ? " is-revealed" : ""}`}
                id="letter"
                aria-labelledby="letter-t"
              >
                <p className="env-k">{env.kicker}</p>
                <h1 className="env-t" id="letter-t" ref={title} tabIndex={-1}>
                  {env.title}
                </h1>
                {env.when && <p className="env-when">{env.when}</p>}
                {env.place && (
                  <p className="env-place">
                    <svg className="ico" viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M12 21.2c-3.9-4.6-6.4-8.2-6.4-11.2a6.4 6.4 0 0 1 12.8-.2c.1 3.1-2.5 6.7-6.4 11.4z" />
                      <circle cx="12" cy="9.8" r="2.3" />
                    </svg>
                    {env.maps_url ? (
                      <a
                        href={env.maps_url}
                        target="_blank"
                        rel="noopener noreferrer"
                      >
                        {env.place}
                        <span className="visually-hidden">
                          {" "}
                          (opens the map)
                        </span>
                      </a>
                    ) : (
                      <span>{env.place}</span>
                    )}
                  </p>
                )}
                {env.meta && <p className="env-meta">{env.meta}</p>}
                {env.steps.length > 0 && (
                  <ol className="env-route">
                    {env.steps.map((st, i) => (
                      <li key={i} className={st.mine ? "is-mine" : ""}>
                        <span className="env-at">{st.at}</span>
                        <span>{st.what}</span>
                      </li>
                    ))}
                  </ol>
                )}
                {env.hours_note && <p className="env-note">{env.hours_note}</p>}
                {env.notes && <p className="env-notes">{env.notes}</p>}
                {env.sealed && env.starts_at && <Countdown to={env.starts_at} />}
                {env.sealed && env.hints?.length > 0 && (
                  <section className="env-hints" aria-labelledby="hints-h">
                    <h2 id="hints-h">Scratch for a hint</h2>
                    <ul>
                      {env.hints.map((h, i) => (
                        <li key={h}>
                          <ScratchHint hint={h} n={i + 1} />
                        </li>
                      ))}
                    </ul>
                  </section>
                )}
                {env.sealed && (
                  <p className="env-locked">
                    <svg className="ico" viewBox="0 0 24 24" aria-hidden="true">
                      <rect x="5" y="10.5" width="14" height="9.5" rx="2" />
                      <path d="M8.2 10.5V8a3.8 3.8 0 0 1 7.6 0v2.5" />
                    </svg>
                    <span>
                      The rest stays locked until{" "}
                      {env.from ? `${env.from} reveals it` : "it's revealed"}.
                      Keep this open and it will open here.
                    </span>
                  </p>
                )}
                <p className="env-sign">— joy</p>
              </article>
            </div>
          )}
        </div>
      </main>
    </div>
  );
}
