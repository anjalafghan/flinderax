# New fonts, and everything within 3 taps (design, 24 Dec 2026)

Status: waiting for the owner's approval.

"Owner" marks what the owner asked for or picked. "My call" marks what was filled in, with the reason.

## Why

- Owner: use Outfit, Poppins and Josefin Sans for most of the app; look at the fonts in Us and use a cute one that suits them.
- Owner: everything in the app is reachable in 3 taps or fewer. Adding a slip or updating a payment is also **saved** within 3.
- My reading: joy is used on a phone, in short moments. A quick job should stay quick.

## Goals

1. One font system, with a playful pair in Us only.
2. Every feature opens within 3 taps from any page.
3. Adding a slip, and updating a payment, is saved by the third tap.
4. A test that fails when a feature goes past 3.

## Not in scope

- No change to a money rule, a figure or the database. The web uses the routes that exist.
- A bank's own payment keeps the bank's amount and day. A card payment typed by hand still can't have its amount edited: it is deleted and added again, as now.
- The lettering inside keepsakes, the scrapbook and the year page (Caveat, Kalam, Gochi Hand, Permanent Marker, Young Serif, Shippori Mincho, Space Mono, Fraunces) stays.
- Colours, card shapes and motion stay as `docs/design.md` has them.

## This would be a failure

- Amounts in a list no longer line up, or ₹ is drawn in a stray font.
- A page passes the count but is a wall of open forms.
- Deleting, or saving something that looks entered twice, loses its question to save a tap.
- A sealed surprise shows in the + sheet to the partner it is for.

## How a tap is counted

Counting starts on any signed-in page with no sheet open.

- **Counts:** every tap on a tab, button, link or row, including Save.
- **Does not count (my call):** typing, scrolling, swiping, and choosing values inside a form that is already open. These are filling in, not finding.
- **Allowed after the third tap:** "Are you sure?" on a delete; "Both are real, save" and "Save it anyway" on a likely duplicate; later steps of something that runs in steps (draw, then keep, then plan).
- A feature passes when **one** route to it is within 3.

## Approaches considered

1. **A + on every screen, and flat pages (owner's pick).** Meets both goals. Most work; several Money and Us pages change.
2. **Flat pages only.** No new button, but a payment takes 4 taps to save.
3. **A search box.** Least work, but needs typing to find anything, and a payment still takes about 4.

## Part 1: fonts

| Role | Font | Where |
|---|---|---|
| Headings | Outfit 600, 700 for hero figures | page, section and card titles |
| Body | Poppins 400, 500 and 600 | sentences, row names, buttons, form fields |
| Small labels | Josefin Sans 500, 600 for emphasis | eyebrows, chips, dates, tab labels |
| Amounts | Outfit 600 with equal-width digits, ₹ from Poppins | every amount and big figure |
| Us titles | Chewy | as today |
| Us notes and labels | Fredoka 400 to 600 | everywhere Sniglet is today |
| Keys, tokens and code | the device's own monospace | the token and key shown once, the connector's header line |

- **Why amounts are not Josefin (my call).** Measured in the browser: in Josefin and Poppins a "1" is about half as wide as a "0", and neither offers equal-width digits. Outfit does.
- **₹.** Outfit appears to have no ₹: it measured the same as the fallback font. The amount font list is therefore Outfit, then Poppins, whose ₹ is real. Check the glyph tables of the files before relying on this. Amounts in Us use the same pair, never Chewy.
- **Josefin runs small and sits high (my call).** Use it at 13px or more, and correct its vertical position in the `@font-face` metrics so labels sit centred in pills. Sentences never use it.
- **Files.** Self-hosted, as the content policy requires. Subsets must keep ₹, −, ·, →, •, … and curly quotes. The fonts come from the Google Fonts repository under the Open Font License; keep each licence text beside its files.
- **How.** Change the font tokens and the type scale, not each page. Then fix the places that name a font directly. `font-mono` is used both for amounts and for real code, so code gets its own utility first.
- **Remove** Red Hat Display, Instrument Sans, IBM Plex Sans, Geist Mono and Sniglet once nothing refers to them. Update the jar's font preloads to Chewy and Fredoka.
- **Poppins is wider than Instrument Sans.** Check every page at 375px: nothing wraps mid-word or runs off the screen.

## Part 2: the + button

- **Phone:** the middle of the bottom bar, between Money and Us, a round inverted button at least 44px across. Its label for screen readers is "Add or update".
- **Wide screens:** an "Add" pill in the sidebar, under the wordmark. The jar's own "Add a slip" stays.
- It dims with the bar during the Us show. The public envelope page and sign-in have none.
- It opens the app's existing sheet. Choosing something replaces the sheet's content with the form and a way back; it never opens a second sheet.

```
 Add
 [ Slip ]          [ Payment ]   [ Kept date ]
 [ Fixed payment ] [ Goal ]      [ Person ]

 Update a payment
 Just paid
   Tea stall                          ₹110
   Grocery shop                     ₹1,480
 Fixed payments
   Internet, 5th                      ₹999
   Phone, 12th                        ₹411
 Earlier payments
   ...more load as you scroll
```

- **Slip:** the idea, the cost and how long, then Save. "Add more" shows the rest of today's form. After saving you stay where you were, with a message that it is in the jar. Before there is a couple, the button leads to setting up Us.
- **Payment:** today's form.
- **Just paid:** the 8 latest payments. Earlier ones load a month at a time while scrolling, so an old payment is also 3 taps to a save.
- **Fixed payments:** all of them, soonest first, switched-off ones last. A card's EMI opens the EMI's form, since that is where it is kept.
- **Tapping a payment** opens its form:
  - From the bank: its category choices are showing, and one tap files it and saves. "Remember for this payee" sits above them.
  - Typed by hand: amount, day, payee and category are showing, with one Save.
- Saving uses the existing requests, so offline saving, "done once" and the duplicate check keep working.
- The sheet opens at once with what is already loaded. Its forms load after, so the app does not start slower.

## Part 3: flat pages

Three rules:

1. **Tapping a row opens its form**, in the sheet, with that row's other actions below the fields. No ⋯, no More, no Edit in between. This replaces "a row has one control" in `docs/design.md`.
2. **A page that is itself the third tap shows its forms open**, at the foot of the page, below what there is to read.
3. **A fold that is the third tap holds no further buttons to open.** What is inside is ready to use.

| Today | After |
|---|---|
| **Budget:** goals, fixed payments, pay and settings on pages below it | Goals, bills and fixed payments, and pay and settings are sections of Budget. Each row opens its form. The old addresses lead to the section. |
| **Goals** | Tapping a goal shows put money in, its fields, skip, bought and archive. Put-away goals are rows at the end, and tapping one offers Restore. The ways to close a gap and the fill order stay as folds. |
| **Wants** | Tapping a want shows its monthly amount, pause or resume, take back, bought and its place in the order. |
| **Pay and settings** | Each income and each setting is a row that opens its form. |
| **Financial review** | Stays a page. "Assumptions" is also a row on Budget that opens its form. |
| **Spending** | Tapping anywhere on a payment opens the same form as in +. Choosing several still ticks rows. |
| **Accounts** | Tapping an account shows its balance, details and the rest of its actions. |
| **Cards** | Under the front card: Type in figures, Add an EMI, Add a charge, Edit card. Each form has a "Which card" field, set to the front card. The front card's EMIs and charges are rows that open their forms. The card's own page stays for its history. |
| **Kept** | Opening a date shows its story, then its fields: day, time, cost, cabs, line and photos. "More" and the folds inside it go. A planned date has one "Change this date" button. |
| **Slips** | Tapping a slip shows its whole form, as now. Slips in the drawer are rows at the end, each with Put back. |
| **Regulars** | A regular's page shows its fields, its nights' amounts and Stop, open. |
| **Year** | Gets its own tab in Us, so a photo, a month or "Play our year" is the third tap. |
| **People** | A person's page shows its fields, dates, facts and follow-ups ready to edit. |
| **Health** | Tapping a reading offers Delete. "Tidy up" goes. |

Destructive actions sit last, apart from the rest, and ask once.

If the plan finds another control past 3, it is fixed by one of these rules or by a place in the + sheet. It is never left as an exception.

## Checks

- `e2e/reach.spec.ts` counts taps and fails above 3. It gains a row for every feature in Us, for card actions, and for editing a payment.
- A second list checks the saves: add a slip; change a fixed payment; file a bank payment; fix a payment typed by hand. Each is saved by tap 3.
- A test that a sealed surprise never shows in the + sheet to the partner it is for.
- A test that the amount font's digits are equal in width and ₹ is drawn by Poppins.
- By eye on a copy of real data, at 375px and on desktop, light and dark. Every control is at least 44px tall.
- `docs/design.md` and `CLAUDE.md` are updated with the fonts, the three rules and the tap limit.

## Order

Two releases, each asked about before it goes out:

1. **Fonts.** Small, and seen on every page, so it settles first.
2. **Three taps.** The tap-counting test first, then the + sheet, then Money, then Us, then Me.

## Left to the builder

- Exact sizes and line heights, kept close to today's scale.
- Wording of messages, in the app's plain voice.
- How the shared forms are split between the sheet and the pages, as long as each form exists once.
