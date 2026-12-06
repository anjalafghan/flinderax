# joy: Apple-style rebuild (5 Dec 2026)

Brief from the user: strip the old styling and every UI and motion library, rebuild every page with intent, and follow Apple's design principles. Magic UI is the component source. The boxy "Work becomes optional" tiles are called out as ugly.

## What joy is for
Two people run their household together: what they can spend before payday, what's due, where life is heading, and the date jar. What they should feel: calm about money, and warmth toward each other.

## Decisions
- **Libraries.** These are removed: @react-spring/web, canvas-confetti, sonner, class-variance-authority, the 14 "bits" effects (react-bits copies), both @fontsource fonts and the JetBrains Mono shell font. lucide-react stays; it is the icon set Magic UI itself uses. Toasts and springs are now small code of our own.
- **Magic UI, with `motion`.** The user confirmed motion is fine; only libraries unrelated to Magic UI go. In use:
  - `AnimatedCircularProgressBar` becomes the rings: pay period, habits, date budget.
  - `NumberTicker` rolls the big rupee numbers once.
  - `BlurFade` is the one entrance, on Today's hero.
  - `ProgressiveBlur` sits under the phone tab bar, the way iOS bars blur content.
  - `motion` also drives the segmented-control thumb and the toasts.
- **Type.** The system font: SF Pro on Apple devices, Segoe/Roboto elsewhere. Big numbers use SF Pro Rounded (`ui-rounded`), as Fitness and Health do. Newsreader and Figtree go. Sizes follow Dynamic Type:
  - Large title 34, title 28/22/20, headline 17 semibold.
  - Body 17 on phones and 15 on desktop, subheadline 15, footnote 13, caption 12.
- **Color.** Grouped surfaces with one sage tint (the leaf). Night is warm, after the night artboard the user liked, not pure black.

  | Role | Light | Dark |
  |---|---|---|
  | Canvas | #F2F2EF | #0E0D0C (warm) |
  | Cell | #FFFFFF | #1B1917 |
  | Raised cell | #F7F7F5 | #282521 |
  | Label | #1D1D1F | #F2EDE4 |
  | Secondary label | #6E6E73 | #A39C90 |
  | Separator | #E3E3DE | #312D29 |
  | Sage tint | #4F5F3E | #A7B98A |
  | Orange | #B25000 | #FF9F0A |
  | Red | #D70015 | #FF453A |

- **Structure.** The inset grouped list everywhere:
  - A section title (headline weight) sits above a rounded 14px cell group.
  - Rows are divided by hairlines inset 16px from the leading edge.
  - A footnote under the group explains it.
  - No boxes inside boxes. Key figures are label-left, value-right rows, as in Settings, not KPI tiles.
- **Navigation.** On desktop, a macOS-style sidebar lists each section with its pages nested under it, so there is no second tab bar. On phones, an iOS bottom tab bar, plus a segmented row of the section's pages under the large title.
- **Motion.** Motion only answers what someone did: a button press, a sheet opening, a ring filling once on arrival. There are no staggered page entrances, wiggles, bouncing, background washes or confetti. Reduced motion turns it all off.
- **The one bold thing.** The Today ring: what's left to spend this pay period as a single Fitness-style ring around the number. Everything else stays quiet.
- **Dates.** The jar, slips and keepsakes are illustrations, not UI kit. They keep their art. Their chrome (buttons, sheets, type, colors) moves to the same tokens.
