# Kept cards lie straight; hand-marked days can be edited and take in a jar slip

27 Dec 2026.

**Cards.** An open kept card was turned by up to 1.65° about its middle. A few photos and the open edit form make it nearly 4,000 px tall, so its top swung more than 50 px off a phone's screen. The card now lies straight (`--lean: 0deg`); its stamp, tape and photo still lean by `--rot`. A sealed envelope is always short, so it keeps its lean. Browser test: `e2e/jar.spec.ts`, "however tall".

**Editing.** The connector could only fill blanks on a hand-marked day, on purpose, and never its title (a flat drawing is found by title). The slip page always allowed both, so the limit only got in the way. `POST /api/dates/slips/{id}/dress` takes `replace: true` to write over what is there, title included; without it, it still fills blanks only and refuses a title. A title that a jar slip already has is refused. Connector tool: `dates_edit_custom`.

**Merging.** `POST /api/dates/slips/{id}/merge {from}`: a day marked by hand turned out to be a slip in the jar. The day keeps every word it has and takes the slip's details for its blanks only. The slip is **archived, never deleted**, so it can come back from Slips; its earlier draws stay with it. Only a hand-marked day can take one in, only a jar slip can go in, and a slip sealed from the caller answers 404. Connector tool: `dates_merge_slip`. There is no button for it in the app.
