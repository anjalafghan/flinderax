# Making a piece in Blender: what worked, what didn't

Learnt on the first four pieces (23 Dec 2026, Blender 5.3.1, M2 Pro). The repository is public: keep this about technique, never about a date. Add to it after each batch.

## The quick way
1. Ask first. Then list the piece on paper: one hero, two or three small true details, one moment.
2. Write `pieces/<name>.py` in one go, using `kit.py`. Start from the finished piece closest to it.
3. `look.sh` (about 12 s once the graphics code is warm, 45 s the first time) and read the sheet. Two or three rounds are enough.
4. Zoom only on what must be recognised (a car, a face-sized toy, words): `render.py -- <name> look 1100 40`, then crop.
5. `full.sh` in the background, one run for all pieces. About 2 s a frame at 640 px and 72 samples: 70 to 78 frames take 2.5 to 3 minutes.
6. Changed only the moment? `ONLY=m bash full.sh <name>`; only the turn? `ONLY=t`. Don't render the rest again.
7. `pack.py`, `put.sh --local`, look in the app on a phone-sized page, then live.

Don't: edit `full.sh` while it runs (bash reads it as it goes and it dies at the end); render while a release or the tests run (it starved a test into a 161 s timeout); name a thing `k.shot`, `k.light` or anything else `kit.py` already has (it replaces the function); trust a sheet after a quiet failure (the old picture is still there: check its time); look for Blender with a glob that may match nothing (zsh stops the whole command: it is at `/Applications/Blender.app`).

## Composition
- Everything stands on a **round base** of radius about 1.7 at z = 0, centred: it turns without wobbling and the page can draw its shadow. Change the base's material to give each piece its own character (dark wood, marble with a brass edge, a grass island).
- Camera 24 to 31 degrees up, `width` 3.75 to 4.2. Taller pieces need the wider one; `pack.py` refuses a piece that touches the picture's edge, moving parts included (a thing dropping in from above must start inside the frame).
- Hero in the middle or slightly back, small things in front at y of about -0.8 to -1.2, tall thin things (poles, trunks) never in front of the hero or of words.
- Check the back: walls need something, and a card needs two sides.
- Something behind the hero (a sea, a view) is hidden by anything with a back at this camera height: use a bench without one, and turn the piece with `front=14` in `META`.
- A figure should face the front (-y), turned 15 to 25 degrees at most.

## Light
- `studio()` with a big soft light from the left, a weak cool one from the right and a rim behind reads well on both light and dark pages.
- A moment made of light needs a **dim start**: key 120 at rest. A lamp of 200 W looked like nothing; 1,500 W with a faint warm cone (`beam` in the lamp piece) looked switched on.
- For dusk, bring the key down by about two thirds while the small lights come up. Neon: emission 3 to 5. At 9 or more it burns out to flat red.
- AgX "Medium High Contrast" keeps food and wood rich.
- Coloured bulbs: emission 1 to 1.7, and darken the bulb's own paint as it comes on. Otherwise a lamp beside it lights the paint and red turns pastel pink. Never 5.

## Materials (Principled, through `k.mat`)
- **Two colours mixed by noise, plus a little bump, on everything.** One flat colour is what makes a thing look like plastic.
- Glossy sauce or glaze: roughness 0.1 to 0.2, coat 1. If a big light shows as a hard white ring (chocolate did), use roughness 0.3 and coat 0.35.
- Wet clay: roughness 0.42, coat 0.2, noise stretched along z. Lower roughness turns it into metal.
- Cream and yoghurt: near-white (`#fffaf0`), subsurface 0.15. At 0.5 it goes grey-blue.
- Wood: noise stretched 9 to 1. Steel: metallic 1, roughness 0.2, tiny bump. Glass and gloss black: roughness 0.05 to 0.12, coat 1.
- Jade or jelly: subsurface 0.35, coat 1.
- A clear plastic cup: shell alpha 0.05, rim alpha 0.6, and a solid drink inside (colour by height on a ramp, emission 0.1 to 0.15). A shell at 0.14 or more turns the drink milky. A drink that changes colour: move the ramp's colours in `pose`.
- Dark food on a dark tray disappears: make the food a shade lighter than life.

## Shapes
- `lathe` does most things: plates, bowls, bases, lamps, pots, cakes, tyres. Its `wobble` makes them hand-made.
- `ball` with `lump` is any food in pieces; vary size, squash and turn, heap them with a height that falls off from the middle, then scatter thin curved `petal`s and small rings on top.
- A drizzle is a `tube` laid along a height function of what it falls on.
- A small animal: 15 to 20 balls joined, voxel remesh at 0.008, corrective smooth 12. Eyes are separate glossy balls, slightly sunk.
- A car: cross-sections along its length from the real dimensions, subdivided 3 times, materials by face, wheels and lamps added. Attach mirrors and spoilers to the narrowed glasshouse, not to the full width, or they float.
- Words: `words` for signs, `labels/*.html` printed to a picture for anything with several lines. Offset words **along the surface's own normal**, a little more than its thickness, or they sink in.
- A pot rising: keep one mesh and move its points between two profiles resampled to the same count.

## Moments
- 20 frames for something simple, 28 to 30 when things travel. Ease with `smooth`. Overlap the steps: light, then steam; landing, squash, then sprinkles.
- A tiny flaw sells it: a tube light that stutters, clay slightly off centre, a donut that squashes.
- At rest it must already be a finished object.
- Pouring: lift, tip past 110 degrees, a thin straight stream for a fifth of the moment, shrink what is left in the glass, then set it back down empty.

## Pictures and size
- **Never render the shadow into the frames.** It made square edges, blotches and bigger files. The page draws it.
- See-through things (steam, a light beam) cost the most: keep `AQ` at 80. At 40 the steam breaks into bands.
- Fine texture everywhere (grass, tar) doubles the size: `Q=42 AQ=60` looked the same there.
- Typical: still 18 to 31 KB, pack 1.2 to 1.5 MB.

## In the app
- Test with a real press and hold, not a made-up event: the app faded any pressed button, and only a real finger showed it.
- The live server is small. Put pieces one at a time and let `put.sh` check the memory.
