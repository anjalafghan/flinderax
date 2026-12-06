# UX and automation research, 18 Nov 2026

Six subagents researched in parallel: three looked at automation and bank access, three audited the app's navigation. Prices and platform rules change often, so check anything marked _verify_ before building on it.

## 1. Navigation: what changed (done, uncommitted on `develop`)

| Before                                                                                          | After                                                                                                                                                                                                                                 |
| ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 6 tabs, about 58px each on a phone: Today, Money, Life, People, Health, Review                  | 5 tabs: **Today, Money, Life, Us, Review**, with a pill behind the active icon                                                                                                                                                        |
| No Cards page: Money › "Cards" opened Today, and "Add a card" sat next to it as a separate tile | **Money › Cards** (`/cards`), with **Add card** in its own page header. Adding or deleting a card returns there                                                                                                                       |
| A global "Add card" button, a theme toggle and Sign out in the header on every page             | The header has only Settings (cog). Theme (Light/Dark) and Sign out moved into Settings                                                                                                                                               |
| Money had no sub-tabs, only four link tiles                                                     | Money sub-tabs: Overview · Spending · Cards · Accounts · Budget (Budget moved here from Life)                                                                                                                                         |
| Health was its own tab, and its first sub-tab was "This week"                                   | Health is a Life sub-tab: Life line · Year ahead · What if · Work · Health                                                                                                                                                            |
| Dates drew a second nav row in a different style; People showed "Us / Circle"                   | One shared row: Jar · Slips · Kept · Calendar · Regulars · Middle · Circle                                                                                                                                                            |
| Week, month and quarter reviews were spread over three tabs (`/checkin` had no tab)             | Review: This week · Month · Quarter                                                                                                                                                                                                   |
| `/wedding/:id` and `/checkin` lit no tab                                                        | They light Life › Life line and Review › Quarter                                                                                                                                                                                      |
| Sub-tabs were pills that wrapped onto two lines on a phone                                      | Sub-tabs are an underline bar that scrolls sideways and keeps the current tab in view                                                                                                                                                 |
| Today had about 17 blocks: a 3D card carousel, net worth, maturities and auto-postings          | Today: Safe to spend, Do this, Coming up, Due soon, goals, quick actions, a one-line **Cards** summary, then the rest. Net worth moved to Money › Overview; maturities and auto-postings moved to Accounts; card usage moved to Cards |

Smaller fixes:

- The Categorize quick action now opens the payee sorter. Before, it went to the same page as Log spending.
- The Sort payees page's way back leads to Spending.
- "Back to dashboard" now reads "Back to Today".
- Card labels are in sentence case ("Add a card", "Edit card").

### Still open from the audits (not done)

- **Card APIs send float rupees** (`src/handlers/card.rs`). This breaks the integer-paise rule. `CardDetailsPage` has a local `formatINR` that takes rupees and has the same name as the paise one, so a wrong import would show amounts 100× too small.
- **Budget page naming:** the sub-tab says "Budget", the h1 says "Plan", and an inner card is titled "Budget". The page also links to "Life plan" and "What if", which the sub-tabs already cover. `PlanPage.tsx` has your uncommitted edits, so I left it alone.
- **Settings in two places:** `SettingsSection` appears on both `/plan` and `/account`.
- **Salary and SIP are typed in three places:** GuidanceCard, Income and the Life profile.
- **Repeated panels:** Today has two "Coming up" lists (ComingUpCard and UpcomingDatesCard, which is now off Today) plus Due soon. Merge them into one list.
- **Five different card styles** (glass 24px, card 28px, and others) and five copies of the retry box. Pick one `PANEL` and one `PageHeader({title, sub, actions})` and use them everywhere.
- **One "+ Add" entry point:** a single sheet for statement, pasted message, manual entry and balance update would replace hunting for the right page.

## 2. Bank APIs in India: what an individual can actually do

**An individual cannot plug into banks.**

- **Account Aggregator:** only regulated entities can be FIUs, and Sahamati's FAQ says so explicitly ([Sahamati FAQ](https://sahamati.org.in/faq/)). Middleware such as Setu, Finarkein, Perfios and Digio builds for licensed FIUs; Setu's sandbox is free, but going live needs a licence.
- **Pricing:** a standard per-request AA fee starts 1 Nov 2026, amount not published _(verify)_.
- **Credit cards are not on AA.** Fold's FAQ: "credit card data is not part of the Account Aggregator framework".
- **BBPS bill fetch and UPI history:** no consumer access to either.

**What works instead** (ranked):

1. **Auto-forward bank alert emails** into joy's existing `/api/hook/ingest`, using a Gmail filter plus Apps Script.
2. **Auto-forward bank SMS** to the same hook (see §3).
3. **Fetch emailed statement PDFs automatically**, unlock them with the bank's password pattern in the browser, and parse them as today.
4. **CAS PDFs** (NSDL/CDSL monthly, CAMS/KFin on request) for mutual funds and demat. The open-source `casparser` shows the format.
5. **Bridge apps:** Fold CSV export (bank via AA, cards via Gmail; no API) and Paytm UPI Excel export.

## 3. Free automation (₹0)

| What               | How                                                                                                                         | Effort | Notes                                                                                                                                                          |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Android SMS → joy  | "SMS to URL Forwarder" (F-Droid, MIT): a rule for each bank sender POSTs to the hook with `X-Ingest-Key`                    | 15 min | Android 13+: App info › _Allow restricted settings_. Turn off battery optimisation                                                                             |
| iPhone SMS → joy   | Shortcuts › Message automation › **Message Contains** "debited" (and one each for "credited" and "spent") › Run Immediately | 20 min | iOS can't filter on bank sender IDs, and always shows a "ran" notification. **The setup screen in `IngestSetup.tsx` is wrong on both points and needs fixing** |
| Gmail alerts → joy | Apps Script on a 5–15 min trigger (already in `readme.md`)                                                                  | 10 min | Fix: it uses `is:unread`, so a mail you've already read is never sent. Swap labels instead                                                                     |
| Scheduled jobs     | cron-job.org (free, per-minute) as the main caller, GitHub Actions as backup                                                | 15 min | **Backups never run on a schedule today.** `/api/internal/backup/run` exists but nothing calls it                                                              |
| Notifications      | Web Push (built). On iPhone it needs the app added to the Home Screen first, then a Telegram bot as a second channel        | —      | Keep the "counts only, no names or amounts" rule                                                                                                               |
| Calendar           | ICS feed already built; subscribe from Apple or Google Calendar                                                             | done   | —                                                                                                                                                              |
| Widgets            | Scriptable or Shortcuts reading a token-keyed JSON feed (new endpoint)                                                      | medium | Wallet passes need the $99/yr Apple developer account, so skip them                                                                                            |
| Auto-categorising  | Merchant-key rules learned from your corrections, a seed table of Indian merchants, then optional TF-IDF                    | medium | Matches `reports/Local ML for joy app.md`: the limit is data, not models                                                                                       |

**Five things to build to enable the above:**

1. `/api/internal/tick`, idempotent per slot, running push digests, backup, autopost and reminders, with "last run" shown in Settings.
2. Hook upgrades: optional `sender`, `received_at` and `message_id` fields (for dedupe), batch `texts[]`, and a "send test alert" button.
3. `POST /api/hook/statement` with an inbox, plus a pdf.js password prompt that remembers the pattern per bank on the device only.
4. An Apps Script generator in Settings, with your URL and key filled in.
5. A Telegram sender in `push.rs`, and a read-only widget feed. Both must go in export or on the deny list.

## 4. Small paid helpers (recommended bundle ≈ ₹150–350/month)

| Item                                                                                                                                                       | Cost/month                    | What it buys                                                                                 |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------- | -------------------------------------------------------------------------------------------- |
| **Claude Haiku 5.5** as a _fallback_ parser for anything that lands in `unrecognized_alerts`, plus receipts and plain-language entry ("spent 450 on chai") | about ₹15 at household volume | Saves an estimated 20–40 min a week fixing missed transactions                               |
| **Claude Sonnet 5.5** for failed statement parses and a weekly money letter                                                                                | about ₹100                    | Most of the bundle's cost                                                                    |
| Prepaid cap on the API account                                                                                                                             | Set to ₹300                   | No surprise bills                                                                            |
| **Litestream → Cloudflare R2** (encrypted)                                                                                                                 | ₹0                            | Off-site backup. Today the database lives only on the Fly volume, the **biggest risk found** |
| Tasker (Android, optional)                                                                                                                                 | about ₹300 once               | A more flexible SMS forwarder                                                                |
| WhatsApp utility digests (optional)                                                                                                                        | about ₹20–40                  | Needs Meta Business setup. Only worth it if push and Telegram get ignored                    |
| SMS gateways (MSG91/Twilio)                                                                                                                                | skip                          | India's DLT sender registration is too much paperwork for one household                      |
| Separate OCR                                                                                                                                               | skip                          | A vision LLM reads receipts in one call                                                      |

Privacy rules for any LLM use:

- Use paid tiers only. Gemini's free tier trains on your data.
- Mask account and card numbers to the last 4 digits before sending.
- Use strict JSON output in integer paise, and only fill blanks.
- Anthropic's API does not train on your data and deletes it within 30 days ([retention docs](https://platform.claude.com/docs/en/build-with-claude/api-and-data-retention)).
- DPDP Act 2023 exempts processing for personal or domestic purposes (s.3(c)(i)).

## 5. Suggested order

1. **Schedule backups** (cron-job.org → `/api/internal/backup/run`) and **Litestream → R2**. Free, and protects everything.
2. **Fix the iPhone and Apps Script setup instructions**, then turn on SMS and email forwarding on both phones.
3. **Fallback LLM parser** for unrecognised alerts (Haiku, masked input, prepaid cap).
4. **Statement inbox and password unlock.**
5. **Finish the UX cleanup** listed in §1 "Still open".
