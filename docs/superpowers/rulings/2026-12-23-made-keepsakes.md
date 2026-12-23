# 3D keepsakes for any kept date (23 Dec 2026)

**Asked for:** every date, planned or not, gets something as special as KOKO's emblem. "Go above and beyond", light on the battery, fine on slow internet.

**Ruled:**
- A keepsake can belong to a **date** (`joy_keepsakes.history_id`), not only to a slip's title. A made one wins over the slip's drawing. Two visits to the same café can look different.
- Made **on request** ("improve the kept", `.claude/skills/improve-the-kept`): look, ask the owner, then make. An overnight job was offered and dropped: asking first gives better objects than guessing.
- Modelled in Blender on the owner's Mac (`tools/keepsakes3d`). The app gets **finished pictures**, never a 3D scene: no WebGL, no library, and nothing runs while it is still.
- A page loads one still (about 20–40 KB). The frames (about 1 MB) are fetched when it is touched or shown, moment first and the turn from coarse to fine, so it plays before it has all arrived. On a metered or 2G/3G line (where the browser says so) nothing plays by itself.
- Put on the live app with `joy keepsake` over `fly ssh`, as backups are read: no upload route and no new token. It is data, so a new one needs no release.
- The pieces themselves (`tools/keepsakes3d/pieces`, `labels`) are git-ignored: the repository is public and they say what a date was. The kit is committed.
- A sealed surprise can't have one: `joy keepsakes` leaves it out, `joy keepsake` refuses it, and a link stops working if the date is sealed.
