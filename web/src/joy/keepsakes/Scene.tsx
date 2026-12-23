// A kept date's illustrated keepsake: a die-cut object with one moment of its own (the coin tosses,
// the cat wakes, the card gets punched) that plays when it's touched and rewinds on a second touch.
// Its photo, when there is one, is an instant print tucked in behind it that can be pulled out.
// The drawings are files of their own (/keepsakes/<id>-<hash>.svg), fetched once a keepsake is
// near the screen and then kept by the browser for good.
import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type RefObject,
} from "react";
import type { SceneDef } from "./scene-types";
import { mountInTurn, takeTurn, useCue, whenSmooth } from "./smooth";
import { edgeUrl, stillUrl, withoutGrain } from "./stills";
import { MadeArt, MadeButton } from "./MadeArt";

export type { SceneDef };

const ratio = (s: SceneDef) =>
  ({
    "--ar": `${s.vb[2]} / ${s.vb[3]}`,
    "--arn": s.vb[2] / s.vb[3],
  }) as CSSProperties;

/** The paper grain is noise worked out again on every frame the drawing moves: too much for a phone. */
const coarse = () => typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
const files = new Map<string, Promise<string | null>>();
/** The drawing's markup (our own static file), fetched once per page load. */
function loadScene(s: SceneDef): Promise<string | null> {
  let p = files.get(s.file);
  if (!p) {
    p =
      typeof fetch === "function"
        ? fetch(`/keepsakes/${s.file}`)
            .then((r) => (r.ok ? r.text() : null))
            .then((t) => t && (coarse() ? withoutGrain(t) : t))
            .catch(() => null)
        : Promise.resolve(null);
    files.set(s.file, p);
  }
  return p;
}

/** True once the element has come within a screen of view (and stays true). */
function useNear(ref: RefObject<HTMLElement | null>, eager: boolean) {
  const [near, setNear] = useState(eager);
  useEffect(() => {
    if (near) return;
    const el = ref.current;
    if (!el || typeof IntersectionObserver !== "function") return setNear(true);
    const io = new IntersectionObserver(
      (seen) => seen.some((s) => s.isIntersecting) && setNear(true),
      { rootMargin: "400px" },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [near, ref]);
  return near;
}

function useSvg(scene: SceneDef, near: boolean, now = false) {
  const [svg, setSvg] = useState<{ file: string; text: string } | null>(null);
  useEffect(() => {
    if (!near) return;
    let live = true;
    let cancel = () => {};
    void loadScene(scene).then((t) => {
      if (!live || !t) return;
      const put = () => setSvg({ file: scene.file, text: t });
      if (now) put();
      else cancel = mountInTurn(put);
    });
    return () => {
      live = false;
      cancel();
    };
  }, [scene, near, now]);
  return svg?.file === scene.file ? svg.text : null;
}

/** How long a keepsake's moment lasts, near enough: what turns waits for it. */
const MOMENT_MS = 2400;

/** The wooden edge for a keepsake on show, once its moment is over (its outline has stopped changing). */
function useEdge(scene: SceneDef, text: string | null, on: boolean) {
  const [edge, setEdge] = useState<string | null>(null);
  if (!on && edge) setEdge(null);
  useEffect(() => {
    if (!on || !text) return;
    let live = true;
    const t = setTimeout(() => void edgeUrl(text, scene).then((u) => live && setEdge(u)), MOMENT_MS);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [on, text, scene]);
  return on ? edge : null;
}

const EDGES = [1, 2, 3, 4, 5];

function Drawing({ text, edge = null }: { text: string | null; edge?: string | null }) {
  if (!text) return <span className="ksc-svg ksc-wait" />;
  return (
    <span className={`ksc-solid${edge ? " is-turning" : ""}`}>
      <span className="ksc-svg" dangerouslySetInnerHTML={{ __html: text }} />
      {edge && EDGES.map((k) => <img key={k} className="ksc-edge" src={edge} alt="" style={{ "--k": k } as CSSProperties} />)}
    </span>
  );
}

/** A pointer over a keepsake turns it a little, the way you would tip it to the light. */
const turn = (e: React.PointerEvent<HTMLElement>) => {
  if (e.pointerType === "touch") return; // a finger is scrolling or pressing
  const el = e.currentTarget;
  const r = el.getBoundingClientRect();
  el.style.setProperty("--ry", String(Math.round(((e.clientX - r.left) / r.width - 0.5) * 56)));
  el.style.setProperty("--rx", String(Math.round((0.5 - (e.clientY - r.top) / r.height) * 34)));
};
const settle = (e: React.PointerEvent<HTMLElement>) => {
  e.currentTarget.style.removeProperty("--ry");
  e.currentTarget.style.removeProperty("--rx");
};
const tilt = { onPointerMove: turn, onPointerLeave: settle };

interface ArtProps {
  scene: SceneDef;
  /** On show: its moment waits until the page is steady, then it turns to show its thickness. */
  turning?: boolean;
  open?: boolean;
  ghost?: boolean;
  eager?: boolean;
  className?: string;
}

interface ButtonProps {
  scene: SceneDef;
  what: string;
  className?: string;
  arrive?: boolean;
  playing?: boolean;
  onArrived?: () => void;
  /** It hangs in something you swipe sideways, so a finger there never turns it. */
  swipes?: boolean;
}

/** Just the drawing. `open` plays its moment (the Year shelf opens it while hovered); `ghost` shows
 *  a slip's keepsake before it's ours: the shape of it, in grey. */
export function SceneArt(props: ArtProps) {
  return props.scene.made ? <MadeArt {...props} /> : <DrawnArt {...props} />;
}

function DrawnArt({
  scene,
  open = false,
  ghost = false,
  eager = false,
  turning = false,
  className = "",
}: ArtProps) {

  const ref = useRef<HTMLSpanElement>(null);
  const text = useSvg(scene, useNear(ref, eager), eager);
  const cue = useCue(open && turning && !!text);
  const playing = turning ? cue : open;
  const edge = useEdge(scene, text, cue);
  return (
    <span
      ref={ref}
      className={`ksc ksc-${scene.id}${playing ? " open" : ""}${ghost ? " is-ghost" : ""}${turning ? " is-show" : ""} ${className}`}
      style={ratio(scene)}
      aria-hidden="true"
    >
      {ghost ? (
        text ? <img className="ksc-svg" src={stillUrl(text, scene, false)} alt="" decoding="async" /> : <span className="ksc-svg ksc-wait" />
      ) : (
        <Drawing text={text} edge={edge} />
      )}
    </span>
  );
}

/** The keepsake you can touch. `what` names the date for a screen reader: "Cat café, 9 Nov".
 *  `playing`: its place in a show plays it (the gallery, as you reach it) until it is touched.
 *  `arrive`: the first time it's seen it plays its moment by itself, marked new, then calls `onArrived`. */
export function SceneButton(props: ButtonProps) {
  return props.scene.made ? <MadeButton {...props} /> : <DrawnButton {...props} />;
}

function DrawnButton({
  scene,
  what,
  className = "",
  arrive = false,
  playing = false,
  onArrived,
}: ButtonProps) {

  const ref = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [fresh, setFresh] = useState(arrive);
  const text = useSvg(scene, useNear(ref, false));
  const arrived = useRef(onArrived);
  useEffect(() => {
    arrived.current = onArrived;
  }, [onArrived]);
  // Its place in a show plays it, once the page is steady; leaving that place puts it back.
  const cue = useCue(playing && !!text);
  const [cued, setCued] = useState(false);
  if (cue !== cued) {
    setCued(cue);
    setOpen(cue);
  }
  const edge = useEdge(scene, text, cue && open);
  useEffect(() => {
    if (!fresh || !text) return;
    const el = ref.current;
    if (!el || typeof IntersectionObserver !== "function") return;
    let live = true;
    let seen = false;
    let asked = false;
    const io = new IntersectionObserver(
      (all) => {
        seen = all.some((s) => s.isIntersecting && s.intersectionRatio > 0.5);
        if (!seen || asked) return;
        asked = true;
        // New ones take turns, and only one still in view plays; the rest wait to be scrolled to.
        takeTurn(
          () =>
            new Promise<void>((done) => {
              if (!live) return done();
              whenSmooth(() => {
                asked = false;
                if (!live || !seen) return done();
                io.disconnect();
                setOpen(true);
                arrived.current?.();
                setTimeout(done, MOMENT_MS);
              });
            }),
        );
      },
      { threshold: [0.5, 0.8] },
    );
    io.observe(el);
    return () => {
      live = false;
      io.disconnect();
    };
  }, [fresh, text]);
  return (
    <button
      ref={ref}
      type="button"
      className={`ksc ksc-btn ksc-${scene.id}${open ? " open" : ""}${fresh ? " is-new" : ""}${playing ? " is-show" : ""} ${className}`}
      style={ratio(scene)}
      {...tilt}
      aria-expanded={open}
      aria-label={`${scene.name}, from ${what}. ${open ? scene.close : scene.open}.`}
      onClick={() => {
        setFresh(false);
        setOpen((o) => !o);
      }}
    >
      <Drawing text={text} edge={edge} />
      {fresh && (
        <span className="ksc-new" aria-hidden="true">
          new in the museum
        </span>
      )}
    </button>
  );
}

/** An instant print tucked behind a keepsake: touch it to pull it out, again to tuck it back. */
export function TuckedPrint({
  src,
  alt,
  className = "",
}: {
  src: string;
  alt: string;
  className?: string;
}) {
  const [up, setUp] = useState(false);
  return (
    <button
      type="button"
      className={`ksc-print${up ? " up" : ""} ${className}`}
      aria-expanded={up}
      aria-label={`${alt}. ${up ? "Tuck it back" : "Pull it out"}.`}
      onClick={() => setUp((u) => !u)}
    >
      <img
        src={src}
        alt=""
        loading="lazy"
        decoding="async"
        width={240}
        height={300}
      />
    </button>
  );
}
