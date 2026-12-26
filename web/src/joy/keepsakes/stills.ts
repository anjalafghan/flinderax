// A drawing as a plain picture: no live shapes on the page, nothing to redraw. The grey ones still in
// the jar are only ever this, and a turning keepsake's wooden edge is cut from one.
import type { SceneDef } from "./scene-types";

/** The drawing without its noise filters. A shape that is only grain goes with them; one that is painted, or only roughened by noise, stays. */
export function withoutGrain(svg: string): string {
  let out = svg;
  for (const [whole, id] of svg.matchAll(/<filter id="([^"]+)"[\s\S]*?<\/filter>/g)) {
    if (!whole.includes("feTurbulence")) continue;
    const use = ` filter="url(#${id})"`;
    if (!whole.includes("feDisplacementMap"))
      out = out.replace(/<(rect|path|circle|ellipse|polygon)\b[^>]*>(?:<\/\1>)?/g, (el) => (el.includes(use) && !/\bfill="/.test(el) ? "" : el));
    out = out.replaceAll(use, "");
  }
  return out;
}

/** The drawing with its moment stopped, before (`open` false) or after it. Its own rules only match inside the app, so they are unscoped here. */
export function stillSvg(text: string, scene: SceneDef, open: boolean): string {
  const own = `.joy .ksc-${scene.id}`;
  return text
    .replace(/<style>[\s\S]*?<\/style>/, (css) =>
      css
        .replaceAll(`${own}.open `, open ? "svg " : ".never ")
        .replaceAll(`${own} `, "")
        .replace(/(?:animation|transition)(?:-[a-z]+)?:[^;}]+;?/g, ""),
    )
    .replace("<svg ", `<svg width="${scene.vb[2]}" height="${scene.vb[3]}" `);
}

const urls = new Map<string, string>();
/** A link to that picture, made once per drawing and state. */
export function stillUrl(text: string, scene: SceneDef, open: boolean): string {
  const key = `${scene.file} ${open}`;
  let url = urls.get(key);
  if (!url) {
    url = URL.createObjectURL(new Blob([stillSvg(text, scene, open)], { type: "image/svg+xml" }));
    urls.set(key, url);
  }
  return url;
}

const EDGE_PX = 480;
const edges = new Map<string, Promise<string | null>>();
/** The keepsake's outline cut from wood: one small flat picture, stacked by CSS into a thickness. */
export function edgeUrl(text: string, scene: SceneDef): Promise<string | null> {
  let edge = edges.get(scene.file);
  if (!edge) {
    edge = (async () => {
      const img = new Image();
      img.src = stillUrl(text, scene, true);
      await img.decode();
      const k = EDGE_PX / Math.max(scene.vb[2], scene.vb[3]);
      const c = document.createElement("canvas");
      c.width = Math.round(scene.vb[2] * k);
      c.height = Math.round(scene.vb[3] * k);
      const g = c.getContext("2d");
      if (!g) return null;
      g.drawImage(img, 0, 0, c.width, c.height);
      g.globalCompositeOperation = "source-in";
      g.fillStyle = "#a87a45";
      g.fillRect(0, 0, c.width, c.height);
      const png = await new Promise<Blob | null>((done) => c.toBlob(done));
      return png && URL.createObjectURL(png);
    })().catch(() => null);
    edges.set(scene.file, edge);
  }
  return edge;
}
