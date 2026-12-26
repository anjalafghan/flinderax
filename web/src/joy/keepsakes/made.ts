// Which keepsake a kept date shows: the 3D one made for that very date, else the one drawn for its slip.
import type { Made, SceneDef } from "./scene-types";
import { sceneFor } from "./scene-find";

const scenes = new Map<string, SceneDef>();

/** The same object for the same picture every time, so a page that refreshes does not start it over. */
function madeScene(m: Made): SceneDef {
  const key = m.still;
  let s = scenes.get(key);
  if (!s) {
    s = { id: `made${m.id}`, key: "", visit: 1, name: m.name, vb: [0, 0, m.width, m.height], open: m.open, close: m.close, file: m.still, made: m };
    scenes.set(key, s);
  }
  return s;
}

export function keepsakeOf(made: Made | null | undefined, slipKey: string | undefined, visit = 1): SceneDef | null {
  return made ? madeScene(made) : sceneFor(slipKey, visit);
}
