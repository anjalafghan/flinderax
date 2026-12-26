---
name: improve-the-kept
description: Give kept dates their own 3D keepsake. Use when the owner says "improve the kept", asks for keepsakes for new, impromptu or plain dates, or wants one redone. Finds the dates without one, asks about them, models each in Blender, checks it and puts it on the live date.
---

# Improve the kept

Every kept date can have its own 3D object, whether or not it was ever a slip. The owner asks; you look, **ask, then make**.

## 1. Look
- `bash tools/keepsakes3d/put.sh list` gives the live dates one can be made for (`made: false` are the candidates). It never lists a sealed surprise.
- Read each candidate with the joy connector (`dates_kept`), which hides what must stay hidden. **Never query the database copy for dates without excluding `surprise = 1 AND revealed = 0`, never print a sealed title, and never use a partner's line while `theirs_waiting` is true.**
- A date whose slip already has a drawing (`web/src/joy/keepsakes/scenes.gen.ts`, by title) is not plain. Offer those only if the owner wants them redone.
- Look at the photos: small real things in them (a cup, a toy, a paper crown) make the best pieces. The payment often names the place.

## 2. Ask (always, before making)
One question per date with AskUserQuestion: say what you found, offer two or three objects, and invite a memory in their own words. Ask for any fact that would look wrong if guessed (what they ate, the car's colour). Never invent a detail and never model the two of them as people.

## 3. Make
**Read `blender.md` beside this file first**: the settings, shapes and mistakes already paid for. After a batch, add what you learnt to it.

- One file, `tools/keepsakes3d/pieces/<name>.py`: `META`, `build(k)`, `pose(k, t)`. `kit.py` has the shapes, materials and light. Read two finished pieces first: they show the bar.
- Every piece needs: one clear hero, a small detail only the two of them would get, real materials, and a moment worth touching (`t` 0 to 1: a lamp comes on, a pot rises, a donut lands). It must look finished at rest, and from behind.
- `bash look.sh <name>` takes about 15 s and makes `out/<name>.jpg` (rest, done, two sides). Look, fix, repeat. Check: nothing floating, nothing hidden behind something else, words readable, nothing touching the picture's edge.
- `bash full.sh <name>` renders every frame (minutes: run it in the background, one at a time, they share one graphics chip). Then `python3 -I pack.py <name>`: aim for a still under 40 KB and a pack under 1.5 MB (steam and glass cost the most).

## 4. Check and put
- `bash put.sh <id> <name> --local`, then look at `/joy/kept` in `bun run dev` at 375px: rest, play, drag, close.
- Show the owner the pictures. Then `bash put.sh <id> <name>` puts it on the live app at once, no release needed. That is live data: do it when they asked for it to go live, otherwise ask.
- Doing it again replaces the old one. Pieces and labels are git-ignored on purpose: **the repository is public**. Never put a date's details (names, lines, places, bills) in anything that is committed, tests and commit messages included.
