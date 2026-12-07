# joy: design language (7 Dec 2026)

This replaces the Apple-style rebuild of 5 Dec (`.claude/design-apple-refresh.md`, kept locally for history).
The reference is the set of mockups the user approved on 7 Dec: Today, Money and the Date jar, each in
dark and light, desktop and phone. A neutral, almost monochrome product: black and white do the work,
and a few accent colours mark data, never decoration. Dates is the one place that is allowed to be playful.

## Principles

- **Monochrome first.** Surfaces, text and controls are greys from near-black to white. Colour appears only
  in data: a ring, a bar, a chart line, a status dot.
- **Bento of bordered cards.** Every group is a card: an 18px radius, a 1px hairline border, no shadow.
  Cards sit in grids (12 columns on desktop, one column on phones) with 24px gaps.
- **The current place is inverted.** The active nav item, the active tab and the chosen option are a
  filled pill in the opposite of the canvas (white on dark, black on light).
- **Buttons are outlined pills.** A card-coloured pill with a 1px border in the text colour. No filled
  colour buttons, except the Dates draw button (blush).
- **Numbers are typeset, not decorated.** Big figures in IBM Plex Sans, amounts in rows in Geist Mono with
  tabular figures. Money is always rupees from integer paise (`formatINR`, `formatWholeINR`).
- **Small labels may be uppercase.** Eyebrows over a figure ("NET WORTH", "SPEND FORECAST") are 12px,
  semibold, tracked and uppercase, often led by a 6px accent dot.
- **Motion is Magic UI.** Sections arrive with Blur Fade (`PageMain`), figures roll with Number Ticker,
  rings fill with Animated Circular Progress Bar, the hero carries a Border Beam, its backdrop is a
  Flickering Grid, and cards light up under the cursor with Magic Card. Animations always play.

## Tokens

All tokens live in `web/src/index.css` as HSL triples behind Tailwind colour names. Components use the names,
never hex.

| Role | Name | Dark | Light |
|---|---|---|---|
| Canvas | `canvas`, `background` | #0A0A0A | #F5F5F5 |
| Sidebar, top bars | `sidebar` | #111111 | #FFFFFF |
| Card | `card` | #141414 | #FFFFFF |
| Raised (inside a card, inputs) | `raised` | #1F1F1F | #F0F0F0 |
| Hairline | `separator`, `border` | #262626 | #E5E5E5 |
| Text | `foreground` | #FAFAFA | #0A0A0A |
| Secondary text | `muted-foreground` | #A3A3A3 | #525252 |
| Inverted pill | `primary` / `primary-foreground` | #FAFAFA on #0A0A0A | #0A0A0A on #FAFAFA |
| Red (money, over) | `accent-red`, `over` | #FF2A5F | #BE123C |
| Blue (spend, health, pace ring) | `accent-blue` | #38BDF8 | #0369A1 |
| Emerald (done, good, circle) | `accent-emerald`, `good` | #10B981 | #047857 |
| Amber (warning, "do this") | `accent-amber`, `warn` | #FBBF24 | #B45309 |
| Blush (Dates only) | `blush` | #FDA4AF | #FDA4AF |

Pillars keep one colour each, everywhere: Money red, Health blue, Circle emerald, This week / cards neutral.

## Type

| Use | Family | Size / line / weight |
|---|---|---|
| Headings (`h1`–`h4`, `.font-display`) | Red Hat Display | hero 32/38 700, page 22/28 600, section 18/24 600, card 16/22 600 |
| Body | Instrument Sans | 14/20 400; small 12/16 |
| Labels | Instrument Sans | 13/18 600; small 12/16 600 |
| Big figures (`.font-rounded`, `.font-metric`) | IBM Plex Sans | 26–48px 600–700, tabular |
| Amounts in rows (`.font-mono`) | Geist Mono | 15/20 600, tabular |
| Dates (`.font-chewy`, `.font-sniglet`) | Chewy, Sniglet | jar title, slips, Dates buttons |

All fonts are self-hosted (`web/src/fonts`, `web/src/joy/fonts`); the CSP allows no font host. The rupee sign
falls back to the system font, which is fine.

## Layout

- **Desktop shell:** a 240px sidebar (brand mark and theme toggle, the five sections as pills with their pages
  nested under the open one, Settings and "Both of you" at the foot), then a top bar 80px high with the place
  ("Money · Overview"), a jump-to search and the "Log spending" pill. Content is capped at 1200px with 32px padding.
- **Phone shell:** a sticky top bar (mark, "joy · Mon, 7 Dec", Log spending), the open section's pages as
  pills under it, and a five-column bottom tab bar (Today, Money, Life, Us, Review) whose active item is inverted.
- **Today:** the hero (safe to spend, days-left ring, the working, personal and Dates parts, the pay-period bar),
  then "Do this" and the forecast, net worth, the plan split / life in balance / coming up row, the month in
  order, transfers to classify, the pillars, at a glance, goals and shortcuts.
- **Money:** "How the household is doing" with a row of KPI cards, saved this pay period beside the net worth
  breakdown, money in and out, where the money goes beside top payees, patterns, and insights.
- **Dates:** the jar on the left, the draw controls on the right (make it fit tonight, the blush "Draw a slip"
  pill, whose turn it is, mark a day to remember, the month's dates budget). Chewy and Sniglet, blush and the
  slip colours; no green in the jar.

## Building blocks

- `components/ui/panel.tsx`: `Panel` (the bordered card), `Eyebrow` (the dotted uppercase label), `PillLink`
  (the outlined pill that goes somewhere) and `Bar` (a thin bar on the raised track).
- `components/ui/accent.ts`: the accent names as Tailwind classes (`ACCENT`) and CSS colours for SVG (`ACCENT_VAR`).
- `components/feature/today/`: Today's bento pieces (forecast, net worth trend, plan split, balance radar,
  before-payday timeline, the hero photo). `hooks/useLifeBalance.ts` feeds the pillars, the brief and the radar.
- `hooks/useThemeColor.ts`: a token as a concrete colour for canvases (the Flickering Grid can't read CSS variables).
- Dates: `web/src/joy/styles/bento.css` is loaded last and restyles the jar's chrome to these rules.

## Images

Photos are shown in greyscale (`.photo-mono`), except Dates keepsakes and the jar, which keep their colour.
The hero uses the couple's latest kept-date photo when there is one, else a Flickering Grid. Images are only
ever served from joy's own origin (the CSP allows no other image host).

## Don'ts

- No sage tint, no grouped-list-with-inset-hairline styling, no SF Pro Rounded: those were the 5 Dec look.
- No coloured card backgrounds or gradients on cards (the hero's photo scrim is the one gradient).
- No colour that means nothing: if a dot or bar is coloured, it is one of the pillar or status colours.
