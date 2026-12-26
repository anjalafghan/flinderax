# joy: design language ("Technical Grotesque", 7 Dec 2026)

The source of truth is the set of mockups the user approved on 7 Dec 2026: Today, Money and the Date Jar,
in dark and light, desktop and phone, with the design-system sheet that came with them. The site is built to
look like those mockups. When a page and this document disagree with the mockups, the mockups win: fix both.

A monochrome-first product. Crisp near-black and near-white surfaces, hairline borders, greyscale photos,
and a few surgical accent colours that only ever mark data. The Date Jar is the one playful place: it keeps
the same shell and adds Chewy, Fredoka and blush.

## Principles

- **Monochrome first.** Surfaces, text and controls are greys. Colour appears only in data and status:
  a ring, a bar, a chart line, a dot, a trend figure. Never a decorative fill, never a coloured icon tile.
- **Bento of bordered cards.** Every group is a card: 18px corners, a 1px hairline, no shadow. Depth is a
  surface step (canvas → card → raised), not elevation. Cards sit on a 12-column grid with 24–32px gaps
  on desktop and stack on phones with 16–20px gaps.
- **The current place is inverted.** The active nav item, the active tab and the chosen option are a filled
  pill in the opposite of the canvas (white on dark, black on light).
- **Buttons are outlined pills.** A card-coloured pill with a 1px border in the text colour. The only filled
  buttons are the inverted primary (rare) and the Date Jar's blush "Draw a slip".
- **Numbers are typeset.** Every figure and amount is Outfit with equal-width digits (`font-metric`, and `font-mono` in rows).
  Outfit has no ₹, so Poppins draws it. Never Josefin, Poppins, Chewy or Fredoka digits in a column. Money is rupees from integer paise (`formatINR`, `formatWholeINR`,
  `formatCompactINR` for chart scales and phones).
- **Eyebrows are small and uppercase.** "NET WORTH", "PERIOD SPENT · 15%": 13px semibold, tracked, uppercase,
  often led by a 6px status dot.
- **Calm voice.** Direct, actionable, a quiet daily briefing. Verb-led buttons ("Log Spending", "Draw a slip").

## Tokens

All tokens live in `web/src/index.css` as HSL triples behind Tailwind names. Components use the names, never hex.
The mockups' own names are on the left; use the app name on the right.

| Mockup | App name | Dark | Light |
|---|---|---|---|
| `canvas` | `canvas`, `background` | #0A0A0A | #F5F5F5 |
| `sidebar` | `sidebar` | #111111 | #FFFFFF |
| `card` | `card` | #141414 | #FFFFFF |
| `card-elevated` | `raised` | #1F1F1F | #F0F0F0 |
| `line` | `separator`, `border` | #262626 | #E5E5E5 |
| `on-dark` | `foreground` | #FAFAFA | #0A0A0A |
| `on-dark-muted` | `muted-foreground` | #A3A3A3 | #525252 |
| `card-light` / `on-light` | `primary` / `primary-foreground` | #FAFAFA / #0A0A0A | #0A0A0A / #FAFAFA |
| `mint` `coral` `lavender` `amber` (tonal chips) | `shade-1` … `shade-4` / `on-shade` | white → light greys | black → dark greys |
| `accent-red` | `accent-red` (`over`) | #FF2A5F | #BE123C |
| `accent-blue` | `accent-blue` | #38BDF8 | #0369A1 |
| `accent-emerald` | `accent-emerald` (`good`) | #10B981 | #047857 |
| `accent-amber` | `accent-amber` (`warn`) | #FBBF24 | #B45309 |
| `blush` / `on-blush` | `blush` | #FDA4AF on #0A0A0A | same |

The tonal chips are greys, not colours: in dark mode `shade-1` … `shade-4` step down from white
(100%, 84%, 70%, 56% lightness); in light mode they step up from black (4%, 20%, 32%, 44%). The four
are kept clearly apart because the Money place's earmark bar draws them side by side (S2-R36; the
mockups' "lavender" #D4D4D4 is no longer a step). Text on them is `on-shade`.

Meaning stays fixed: red is money moving out, over and to-do; blue is spending, health and pace; emerald is done,
good and money in; amber is "do this". Today's pillars: Money red, Circle emerald, Health blue, This week neutral.

## Type

The scale is a set of Tailwind utilities (`text-<name>` carries size, line height, tracking and weight).

| Utility | Family | Size / line / weight | Use |
|---|---|---|---|
| `text-hero-title` | Outfit | 32/38 700, -0.5 | hero figures, Money's headline |
| `text-page-title` | Outfit | 22/28 600, -0.3 | top bar place name |
| `text-section-title` | Outfit | 18/24 600, -0.2 | card titles, greetings |
| `text-card-title` | Outfit | 16/22 600, -0.1 | small card titles |
| `text-body-md` | Poppins | 14/20 400 | body |
| `text-body-sm` | Poppins | 12/16 400 (13/18 under 768px) | captions, secondary lines |
| `text-label-md` | Poppins | 13/18 600 | nav, row names, buttons |
| `text-label-sm` | Josefin Sans | 13/16 600 | eyebrows, chips, dates (a button is Poppins) |
| `text-metric-xl` + `font-metric` | Outfit | 26/32 700 | KPI figures |
| `text-metric-md` + `font-mono` | Outfit | 15/20 600 | amounts in rows |
| `font-chewy`, `font-fredoka` | Chewy, Fredoka | — | Date Jar only |

Keys, tokens and code use `font-code`, the device's own monospace. Josefin Sans is never smaller than 13px and never sets a sentence.
All fonts are self-hosted (`web/src/fonts`, `web/src/joy/fonts`); the CSP allows no font host. `scripts/fonts.ts` trims and packs them.

## Shape, spacing, motion

- Radii: `rounded-card` 18px (cards), `rounded-input` 10px (inputs, tiles inside cards, the phone tab
  items), `rounded-pill` (badges, nav, buttons).
- Spacing: 4 / 8 / 16 / 24 / 32. Desktop main has 32px padding and is capped at 1200px (Date Jar 1100px).
- Motion is plain CSS. State changes (hover, border, background) take 180ms on `ease-state`
  (`cubic-bezier(0.2, 0, 0, 1)`): `transition-colors duration-180 ease-state`. Surfaces that appear (toasts,
  revealed cards) use `.surface-enter` (240ms, same curve). Bigger moments: see "Big motion". No animation library:
  Magic UI and `motion` were removed on 7 Dec 2026; use shadcn/ui primitives (`components/ui`) for behaviour.

## Logo

Use the lowercase Smile wordmark (`web/src/layout/joy.svg`) in the sidebar and phone header,
including Us. The two dots and the curve of the j form a smile. Use that j on its own for sign-in,
the favicon and notification badge. Both forms sit directly on the surface in white on dark and
ink on light, with no tile, border or shadow. Home-screen icons use the white j on near-black.

## Layout

- **Desktop shell:** a 240px sidebar (joy wordmark, theme toggle; the five sections as pills with the open
  one's pages nested on a hairline; Settings; the couple's photo or a heart with "Both of you" and
  "Mon, 7 Dec · 23d left" at the foot), then an 80px top bar: "Today · Monday, 7 December", a search box
  (max 448px) and the outlined "Log Spending" pill.
- **Phone shell:** a sticky top bar (joy wordmark, date and theme toggle), the open
  section's pages as pills under it, and a five-tab bottom bar whose active item is an inverted 10px tile.
- **Today:** the hero (latest kept-date photo in greyscale under a scrim, or a plain card; status pill, the
  working, the days-left ring, safe to spend, Personal and Dates boxes, the pay-period bar); the brief (col 7)
  beside the forecast (col 5); net worth; plan split, life in balance and pay period & coming up; your month
  in order; money moved to the reserve; the four pillars; at a glance & coming up; our goals (col 5) beside
  shortcuts (col 7).
- **Money:** "How the household is doing" and the saved pill; five KPI cards; saved this pay period (col 5)
  beside net worth (col 7); money in and out (three lines); where the money goes (col 5) beside top payees
  (col 7); patterns in thirds (salary, weekday spending, notes, then SIPs and AutoPay); insights (health card
  with three figure boxes and impact cards, then refunds, charges, duplicates, unusual months in halves).
- **Date Jar:** the sidebar's Us group opens with a red heart, "joy" in Chewy and the slip count beside Jar;
  a 64px top bar with "{couple}: the date jar" in Chewy, a blush "tonight" chip, "Can't agree? Check in
  separately" and "Add a slip". The jar (clear glass, zinc lid, dark label with a blush edge, pastel slips,
  no lantern) on the left; on the right "Make it fit tonight" (a card with a round +), the blush Chewy
  "Draw a slip" with its heart and the outlined "something new", whose turn it is, "Mark a day to remember",
  and the month's dates budget with the blush amount left and a red bar.

## Building blocks

- `components/ui/panel.tsx`: `Panel` (the bordered card), `Eyebrow` (dotted uppercase label), `SectionHead`
  (a section title and its quiet note), `pillClass` / `PillLink` (the outlined pill), `Chip` (tonal chip on
  `shade-*` or `raised`), `Bar` (thin bar on the raised track).
- `components/ui/accent.ts`: accent names as classes (`ACCENT`) and as CSS colours for SVG (`ACCENT_VAR`).
- `components/ui/ring.tsx`: the plain SVG ring (r 50, stroke 10, round caps).
- `components/feature/today/`: Today's pieces (forecast, net worth trend, plan split, balance radar, coming-up
  timeline, hero photo). `hooks/useLifeBalance.ts` feeds the pillars, the brief and the radar.
- `components/layout/jarHead.ts`: what the jar tells the header and sidebar (couple, slip count, turn).
- Dates: `web/src/joy/styles/bento.css` loads last and restyles the jar to these rules.

## Charts

One axis, recessive dashed grid, compact rupee labels, 2–2.5px lines with round joins, a hover crosshair
with the month's figures. Money in emerald, spent red, invested blue; net worth red over a red wash.
Each chart is drawn twice (wide and phone), and CSS shows one: no layout script, no flash on resize.

## Images

Photos are greyscale (`.photo-mono`), except Dates keepsakes, which keep their colour. Images are only ever
served from joy's own origin (the CSP allows no other image host), so there are no stock photos: the hero
uses the couple's own latest kept-date photo, or none.

## Reading first (22 Dec 2026, from the UX audit)

- **A page is for reading.** Add and edit forms open from one button (`AskForm`), which reads "Close" while open.
  Destructive buttons sit inside Edit or behind "Tidy up", never beside a figure.
- **A row is one button.** It opens that record's one form in the sheet (`components/ui/sheet.tsx`), the same form the round + opens. Never two sheets at once.
- **Every feature is at most 3 taps from any page** (`e2e/reach.spec.ts`, `e2e/taps.spec.ts`).
- **In a sheet:** no card around the form; Save is solid, on the right, and says "Saved"; other actions come under a line, the one that deletes last, and wait while something typed is unsaved (`OtherActions`, `useTyped`). It closes by its cross, Escape, Back, a tap outside or a pull down, and asks first when something was typed.
- **A long page has its parts in a row that stays on screen** (`money/PartsNav.tsx`, on Budget). A long list is drawn in batches.
- **Small pink words** in Us use `--stamp-word`: blush in the dark, red in light mode, where blush is too pale to read.
- **Long lists are cut** (8 to 40 rows) with "Show more", and finished dates in Kept are diary lines that open.
- **Loading keeps the page's shape:** `CardsSkeleton` / `PanelSkeleton`; the jar's outline (`JarLoading`) in Us.
  Never a blank page or a line of "Loading…".
- **One colour per purpose** (`money/purpose.ts`): bills red, savings blue, Dates blush, on its way amber, yours to
  spend emerald, locked grey. The same on Today and on every account. It replaces the four greys (S2-R36).
- **One way back:** `BackLink`, "← Budget", first on every page that sits under another, naming its real parent.

## Don'ts

- No coloured icon tiles, no coloured card backgrounds, no gradients on cards (the hero scrim is the one).
- No colour that means nothing: a coloured dot, bar or figure is one of the accent or status colours.
- No animation library, and no motion beyond the two CSS timings above and the places "Big motion" names.
- No hex in components: use the token names.

## Big motion (22 Dec 2026, the owner's "over the top")

Show in Us, restraint in Money. All of it is the browser's own (CSS, Web Animations, one canvas); nothing to download.

- **Us puts on a show** when something happens: the draw (`joy/jar/stage.ts`: the room dims, light and papers leave the jar,
  the note flies and unfolds along its creases, `motion/paperfold.ts`), the stamp, the envelope, "Walk the gallery"
  (`joy/keepsakes/GalleryWalk.tsx`) and "Play our year" (`joy/year/YearStory.tsx`). The first draw of a visit is the full
  show, later ones are quicker, and a tap or key skips to the end. These rooms keep their own fixed colours in both themes.
- **Money shows what changed, never delays it.** `RollingMoney` holds the real figure as text from the first frame; the
  digits that differ drop in and the difference lifts off. `useFrom` moves a bar from where it was when last on screen.
  With nothing remembered there is no motion. Remembered figures live in memory only and go with the login (`forgetSeen`).
- **The cards are the real ones** (`money/cards/carousel`, ruling `2026-12-24-card-carousel.md`): a carousel of finished 3D pictures heads
  the Cards page. It follows the finger and springs to a card; the front card's figures are under it from the first frame. Tap it to pick
  it up, drag to turn it; it rests on its front or its back. A streak of light crosses a card only as it swings.
- **Connected pages.** `AppRouter` gives `<Link viewTransition>` the browser's View Transitions: sideways between tabs, in and
  out of a page. The same `viewTransitionName` on a row and on its page makes one grow into the other; it must be unique on a page.
- **Keepsakes play their own moment** where the show calls for it: once over the stamp (`joy/jar/Prize.tsx`, never for a
  surprise), as you reach one in the gallery, and in the year's story. Everywhere else they still wait to be touched.
- **A sealed surprise** arrives in a midnight envelope with gold wax (`joy/envelope/Sealed.tsx`): hints under scratch-off
  foil (not in the page until the foil is off), a countdown once a day is picked, and, if the planner reveals it while the
  letter is open, it turns over there and then (the page looks every 12 s while sealed).
- **Made keepsakes** (`keepsakes/MadeArt.tsx`) are real 3D objects shown as pictures: one still until touched, then their moment, then a finger turns
  them. Their shadow is one gradient: no CSS filter, wooden edge or tilt on them.
- **Keepsakes are standees**: once the one on show has played its moment, its outline is cut from wood (`keepsakes/stills.ts`
  `edgeUrl`, one small picture) and stacked behind it, and it turns. A new drawing needs nothing extra. A pointer tips the
  others. Money and reading pages stay flat.
- **Keep it smooth on a phone** (the museum lagged, 22 Dec): only `transform` and `opacity` move; no `filter`,
  `mix-blend-mode` or `clip-path` on or around something that is animating. Grey shapes are pictures (`stillUrl`), never live
  SVG. Drawings mount one at a time (`keepsakes/smooth.ts` `mountInTurn`), a moment that starts by itself waits for steady
  frames (`whenSmooth`, `useCue`), and new keepsakes take turns (`takeTurn`). Paper grain (`feTurbulence`) is left out on phones.
- **The year is a scrapbook** (`joy/year/book/`), and it must feel like a real one: flat pages of one paper, a cloth cover that
  opens when you reach it, and no boards, rings or tilted tables on a phone, where one page goes edge to edge. Wide, it lies open
  on two. Our own pages come first, then every month: its name in letter stickers on a torn scrap, and about two dates a page,
  stuck down with tape, corners and clips; a date with three photos or more has a page to itself and shows up to seven (`scrap.ts` places them by a seed from the date, so a page never changes by itself).
- **A photo is never a blank** (`joy/year/warm.ts`): its small copy lies under it until it is there, a page uses the 900px copy (`printOf`; only the viewer opens the full photo), the pages either side are fetched
  while one is read, and photo links stay the same for a day (`sign_steady`), so a refresh never fetches them again.
- **A phone's bars come and go**: size a page by `svh`, never `dvh`, and lock what a finger may be holding (`Book.tsx`).
- **Paper folds where the finger is** (`curl.ts`): the held point of the edge stays under the finger, the fold is the line half way
  back to where it lay, with a small round roll, the print showing faintly through its back and a soft shadow either side. The
  binding never lets go. Only transforms move, and what turns is a copy, so live pages are never touched.
- **Lights and the jar over it** (`joy/year/Lights.tsx`, `joy/year/jar/`): glass bulbs on a wire from edge to edge, which come on one after
  another; and a glass jar with a folded paper for every date (`tumble.ts` is the falling and piling up, pure and tested; `papers.ts`
  draws them on one canvas that stops when they lie still). Tap it or shake it. Glows are gradients that fade to nothing before
  their box ends, never a blur, and only turn, shift or fade.
- **Out of sight, hold still** (`useRest`): the lights, the jar and the book stop moving when they are off the screen. One endless
  animation, however small, keeps a phone awake; give a new one `useRest` too.
- **The music box** (`joy/year/music/`): off until turned on, remembered on that device, silent when the page is left or hidden. The
  tune is made from the year's own dates (`tune.ts`, pure: in D, always comes home) and every sound is made on the spot (`sounds.ts`):
  no audio files, nothing borrowed. Page and jar sounds are heard only while it is on.
- **Rooms** (`[data-room]`, `year/book/useEye.ts`): the museum's shelves show their tops or undersides by where your eyes are, and
  the photo wall's prints swing with the scroll. Nothing runs while the page is still.
- **Pieces that fly** come from `burst` (`motion/fx.ts`): one canvas, gone when the last one lands.
- Never remove a node React owns to hide it: hide it.

### Second round of the audit (22 Dec 2026)

- **One question at a time.** Everything that waits for an answer is one card, "To review" (`money/ToReview.tsx`), on Today and on Money: money in, withdrawals, things entered twice, dates to confirm, payments that may be one date, unread texts. A new kind of question joins that card; it never gets a section of its own. "Later" puts one at the back, nothing is dropped.
- **What leaves next** sits greyed and dashed above this month's payments (`money/bills/Soon.tsx`). A bill whose day passed without the bank showing it reads "Not seen leaving yet", never "missed".
- **Comparisons are like for like**: spending so far is set against the same day of the last period, never a whole month. The server works them out.
- **Bars say how it stands**: green on track or under half a limit, amber behind or from half, red from 90%, ink where there is no state.
- **Payees** read as names (`money/payee.ts`); rows are still matched and filed by the bank's own words, which stay in the row's title.
- **Settings are rows** with what they are now; one opens at a time with its own Save. A part with nothing entered is one line and a button, not a table of zeros.
- **Long forms ask the least first** ("Write a slip": idea, cost, length; the rest under "Add more").
- **Days you both did a habit** show as a heart only when both partners have turned it on, and only days both ticked.
