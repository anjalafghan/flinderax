# Dates simplification, first pass (21 Dec 2026)

Asked: "simplify the dates code without breaking anything". Part of plan `docs/superpowers/plans/2026-12-19-simplify.md` (batch W6, plus the Dates parts of W1).

## Rulings

- **Scope is behaviour-neutral only.** Removed only code nothing reaches, and folded exact copies into one. Nothing a person sees, and no money figure, changes. Left for later, because each one changes behaviour or needs its own ruling: S3 (one Dates share rule, dropping `JoyPayload`), generated types in place of the hand-written ones in `web/src/joy` (they regenerate `generated.ts`, which has uncommitted date-groups work in the main checkout), one HTTP client (W4), and the three `day_label` copies (they differ for a blank or malformed day, so merging them is not neutral).
- **The jar's lantern and fireflies are gone.** Since the 7 Dec look, `.joy .jar` hid `.lantern`, `.fireflies` and the `::before` halo in every place a jar is drawn (each one sits inside `.joy`). Removed the SVG, the `--glow`, `--firefly` and `--lit` tokens, and `JarCanvas`'s `total` prop, which only set `--lit`. The year page's jar (`year/Decor.tsx`) is separate and untouched.
- **53 unused CSS classes removed**, with their rules, plus 7 keyframes nothing animated with. Each one was checked against every `.ts`/`.tsx` file in `web/src`, `index.html`, `web/public`, the server's HTML, the e2e specs and the connector. Classes put together at run time (`tint-${key}`, `--jar-${t}`) stay.
- **Fonts stay.** The keepsake fonts (Caveat, Fraunces, Kalam…) look unused to a search, but the keepsake scenes and Regulars use them.
- **Dead code:** `DatesNudge.tsx` (imported nowhere), `navFor` and `weekdaysLabel` (only their own tests called them).
- **One copy of a rule instead of two or four:** the share picture's file name now comes from `year/layout.ts::shareFile` (already tested) instead of an inline copy in `paint.ts`, and the server splits a stored tag list through one `jar::tags::split` instead of four inline copies.

Cost if wrong: a style no one sees. The checks and browser tests ran clean before merging.
