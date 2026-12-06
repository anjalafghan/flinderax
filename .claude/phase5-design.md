# joy Phase 5: Diet and Relationships (design draft)

Status: draft for the owner. No code yet. Written against master at 5381931.

## 0. What exists that Phase 5 builds on

- **Routes.** `src/app.rs` nests one router per area under `/api/<area>`, each wrapped in `protected(...)` (PASETO check). Public token routes live under `/api/public/<area>`. Phase 5 adds `/api/diet` and `/api/people`, both protected. Nothing new is public.
- **Habits are computed, not stored.** `planner/habits.rs` is a set of pure rules over a `HabitsInput` that `handlers/habits.rs::load_input` fills from the DB. `build()` returns at most 12 `Habit { key, area, title, why, action, cadence, due_on, status, impact }`, sorted by status, then impact, then due date. `Area` today is `data | money | food | goals | protection`. There is already a `food_budget` rule (weekly meal budget from `food` + `groceries` spend, flagged at 115% of pace) and a `tag_food_payees` rule.
- **Quarterly check-in.** `planner/checkin.rs` builds a `CheckinStatus` (four steps: statements, balances, payees, report) and a `QuarterReport { totals, categories, wins, watch, habits }`. A finished check-in saves the report as `checkins.summary_json`. Wins and watch are capped at 3 lines each.
- **Calendar feed.** `planner/reminders.rs::from_habits` turns every habit with a `due_on` into an all-day event with a 9am alarm. `handlers/reminders.rs` adds one fixed check-in event. The feed is a public, token-keyed `.ics` URL that the owner subscribes to from a third-party calendar.
- **Spending categories** (`alerts::CATEGORIES`) already include `food` (Swiggy, Zomato, restaurants, cafes), `groceries` (Blinkit, Zepto, kirana), `health` (pharmacy, clinic, diagnostic, cult), `travel`, and `people` (UPI to a person's name, from `payees.rs`). Phase 5 reads these; it adds no categories.
- **Dates** (`src/joy/`, `/joy/*`, `joy_*` tables) are couple-scoped (`couple_id`, whole rupees). Phase 5 tables are user-scoped (`user_id`, paise), like goals and check-ins.
- **Web.** `App.tsx` lazy-loads pages; the phone tab bar in `components/layout/Header.tsx` has five tabs (Today, Money, Plan, Dates, Review). The dashboard composes feature cards (`HabitsCard`, `CheckInCard`, `DatesPanel`, ...). `HabitsCard` maps `area` to an icon through a `Record`, so a new area value without an icon would break it.
- **Conventions used below.** ids are `TEXT` from `nanoid!()`; `user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE`; money is `INTEGER` paise; dates are `'YYYY-MM-DD'` TEXT; booleans are `INTEGER CHECK (x IN (0, 1))`; `created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP`. `user_settings.week_start` already exists and decides which day a diet week starts on.

## 1. Diet

### Problem

The owner wants to eat better and spend sensibly on food without keeping a food diary. Food money is already visible: eating out and delivery (`food`) and groceries (`groceries`) come in with every statement. What is missing is (a) a split that says whether money is going to delivery or to cooking at home, (b) a light way to track two or three behaviour habits, and (c) a few body and health numbers that matter on a quarterly scale, not a daily one. With a wedding and a child planned, the annual health check and health insurance also matter, and the life plan already computes the health cover gap.

Non-goals: calorie or macro counting, per-meal logs, photos of food, integrations with fitness trackers.

### First features (smallest useful set)

1. **Food money split (no data entry).** From transactions already imported: eating out and delivery vs groceries per month, the eating-out share of all food spend, and delivery orders per week (count of `food` debits whose merchant matches the delivery list: Swiggy, Zomato, EatSure, Box8). Shown on the Diet page and in the quarterly report. Optional monthly eating-out cap in rupees; when set, the existing `food_budget` habit uses it instead of the three-month average for the eating-out part.
2. **Weekly diet check-in (about 30 seconds, optional).** The owner picks up to three habits from a short preset list or writes their own, each with a target of days per week. Examples: "Home-cooked dinner, 5 of 7", "No sugary drinks, 6 of 7", "Fruit or salad daily, 5 of 7", "Walk 30 minutes, 4 of 7". Once a week, one screen: a 0–7 stepper per habit and an optional 1–5 "how did eating feel" rating. Missed weeks are fine and can be back-filled up to 8 weeks.
3. **Quarterly body numbers, inside the quarterly check-in.** One optional step: weight, optionally waist. Stored as marks with a date. The report shows change since the last quarter, nothing more.
4. **Annual health check.** Record the date of the last full check-up. A yearly habit becomes due 12 months later and shows in the calendar feed. The life plan's health cover gap already raises a protection habit; this sits next to it.

Deliberately later: a quick "ate out / ordered in" tap (statements already capture it), grocery list, meal plans.

### Hooks into what exists

- **Habits.** Add `Area::Health`. New rules, written as pure functions in a new `planner/diet.rs` and called from `habits::build`:
  - `diet_week` (area food, weekly, low impact): only when at least one diet habit is active. `due_on` is the last day of the current week (from `user_settings.week_start`). Status `due_soon` from that day until two days after, if the week is not logged. Title "Log this week's eating", why names the habit that is furthest behind its target over the last 4 weeks.
  - `eating_out` (area food, weekly, medium): replaces the eating-out half of `food_budget` when eating out is at least 40% of food spend over 90 days, or a cap is set. Title "Order in at most N times this week", where N is the 90-day weekly average minus one (minimum 1). Why: "Eating out and delivery was ₹X last month, Y% of food."
  - `health_checkup` (area health, yearly, low; once and overdue if nothing is recorded): `due_on` = last check-up + 365 days. Links to `/health`.
  - To keep joy finance-first, `build` keeps at most 2 habits from food + health and at most 2 from people before applying the overall cap of 12. Diet and people habits are never `high` impact.
- **Quarterly check-in.**
  - New optional step `body` ("Weigh in", done when a weight mark exists in the period). Add `optional: bool` to `Step`; optional steps do not hold back completion.
  - `QuarterReport` gains `diet: Option<DietReport>`: eating-out and groceries paise for the period and previous period, eating-out share (bps), delivery orders per week (hundredths), weeks logged of weeks in the period, each habit's hit rate (bps of target), weight change in tenths of a kg (only with two marks), and the next check-up due date.
  - Diet wins and watch lines go in the `DietReport` itself (`wins`, `watch`, at most 2 each) so they do not displace the three money lines. Examples: "Eating out fell to 31% of food, from 44%." "Ordered in 3.5 times a week, up from 2." "Home-cooked dinner hit target in 9 of 13 weeks." "Annual check-up is overdue since 12 Mar."
  - `StoredSummary` must read old `summary_json` rows without the new fields (`#[serde(default)]`).
- **Calendar feed.** `diet_week` and `health_checkup` carry a `due_on`, so `from_habits` puts them in the feed with no change. Event text never includes weight or any health value.
- **Dashboard.** No new card by default. The habits card shows the diet habits; a small "Log this week" row appears in `HabitsCard` only while `diet_week` is due. The existing spending panel can show the eating-out share as a second line.

### Data model

```
diet_habits
  habit_id      TEXT PRIMARY KEY
  user_id       TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  label         TEXT NOT NULL                 -- 1..60 chars
  preset_key    TEXT                          -- e.g. 'home_dinner'; NULL for custom
  target_days   INTEGER NOT NULL CHECK (target_days BETWEEN 1 AND 7)
  active        INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
  sort          INTEGER NOT NULL DEFAULT 0
  created_at    DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  INDEX (user_id, active)
  -- at most 3 active per user, enforced in the handler

diet_weeks
  user_id       TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  week_start    TEXT NOT NULL                 -- 'YYYY-MM-DD', the first day of the week
  feel          INTEGER CHECK (feel BETWEEN 1 AND 5)
  note          TEXT NOT NULL DEFAULT ''      -- max 280 chars
  updated_at    DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  PRIMARY KEY (user_id, week_start)

diet_week_habits
  user_id       TEXT NOT NULL
  week_start    TEXT NOT NULL
  habit_id      TEXT NOT NULL REFERENCES diet_habits (habit_id) ON DELETE CASCADE
  days_hit      INTEGER NOT NULL CHECK (days_hit BETWEEN 0 AND 7)
  PRIMARY KEY (user_id, week_start, habit_id)
  FOREIGN KEY (user_id, week_start) REFERENCES diet_weeks (user_id, week_start) ON DELETE CASCADE

health_marks
  mark_id       TEXT PRIMARY KEY
  user_id       TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  kind          TEXT NOT NULL CHECK (kind IN ('weight', 'waist', 'checkup'))
  measured_on   TEXT NOT NULL                 -- 'YYYY-MM-DD'
  value_x10     INTEGER                       -- weight kg x10, waist cm x10; NULL for checkup
  note          TEXT NOT NULL DEFAULT ''      -- max 140 chars; UI warns not to write diagnoses
  created_at    DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  INDEX (user_id, kind, measured_on DESC)

user_settings  (new nullable columns)
  eating_out_cap_paise  INTEGER               -- NULL = no cap
```

The preset habit list lives in code (`planner/diet.rs`), not in a seed migration.

### API (`/api/diet`, JSON, all protected)

| Method | Path                          | Request                                               | Response                                                                                                                                                                                   |
| ------ | ----------------------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| GET    | `/`                           | –                                                     | `{ habits: DietHabit[], week: Week, recent: { week_start, logged, hit_bps }[] (12), money: FoodMoney, body: { weight_x10, weight_on, prev_weight_x10, last_checkup_on, checkup_due_on } }` |
| POST   | `/habits`                     | `{ label, preset_key?, target_days }`                 | `DietHabit`; 409 if 3 are active                                                                                                                                                           |
| PATCH  | `/habits/{id}`                | `{ label?, target_days?, active?, sort? }`            | `DietHabit`                                                                                                                                                                                |
| DELETE | `/habits/{id}`                | –                                                     | 204; sets `active = 0` so past weeks keep their meaning                                                                                                                                    |
| PUT    | `/weeks/{week_start}`         | `{ feel?, note?, entries: { habit_id, days_hit }[] }` | `Week`; 422 if `week_start` is not a week start, is in the future, or is more than 8 weeks back                                                                                            |
| POST   | `/marks`                      | `{ kind, measured_on, value_x10?, note? }`            | `Mark`                                                                                                                                                                                     |
| GET    | `/marks?kind=weight&limit=12` | –                                                     | `{ marks: Mark[] }`                                                                                                                                                                        |
| DELETE | `/marks/{id}`                 | –                                                     | 204 (hard delete; health data should be removable)                                                                                                                                         |
| PUT    | `/settings`                   | `{ eating_out_cap_paise: number \| null }`            | `{ eating_out_cap_paise }`                                                                                                                                                                 |

`DietHabit = { id, label, preset_key, target_days, active }`. `Week = { week_start, feel, note, entries: { habit_id, days_hit }[] }`. `FoodMoney = { months: { month: 'YYYY-MM', eating_out_paise, groceries_paise, delivery_orders }[] (6), eating_out_share_bps, delivery_per_week_x100, cap_paise }`. Presets come from `GET /` as `presets: { key, label, target_days }[]`.

### Web

- Route `/health`, page `web/src/pages/HealthPage.tsx`.
- Components in `components/feature/`: `DietWeekCard` (steppers plus feel, saves on change), `FoodMoneyCard` (six-month bars of eating out vs groceries, cap input), `BodyCard` (last weight, change since last quarter, check-up due date, "add" sheet), `DietHabitPicker` (sheet with presets and a custom field).
- `CheckInPage`: render `report.diet` when present, and the optional body step.
- `HabitsCard`: icons for `health` and `people` areas.

## 2. Relationships

### Problem

Dates already cover the couple. What slips for this person is everyone else: calling parents and grandparents regularly, birthdays and anniversaries in two families (more after the wedding), gifts that arrive as lumpy spending (birthdays, weddings of friends, Rakhi, Diwali), and trips home to see family that show up as `travel` spend without a plan. The aim is a short list of people who matter, the dates that matter, a nudge when someone has not been in touch for a while, and a gift budget that the money side can plan for.

Non-goals: a full contacts book, phone numbers, addresses, importing the phone's contacts, social media.

### First features

1. **Circle.** A short list of people: a name or nickname, a circle (family, close friend, friend, work, other), and an optional "catch up every N weeks". No contact details.
2. **Important dates.** Birthdays, anniversaries, remembrance days, with a day and month (year optional) and how many days ahead to remind. Upcoming dates for the next 60 days on the People page and the dashboard.
3. **One-tap "caught up".** A button on each person: call, visit, message or met, today by default. It updates the person's last contact date. A visit can carry an optional cost (for trips home), which the quarterly report sums.
4. **Gifts and a gift budget.** Per date an optional gift budget; gifts move idea → bought → given, with an optional amount and an optional link to an imported transaction so it is not counted twice. A yearly gift plan sums the budgets of the next 12 months and suggests a monthly set-aside, which can create a "Gifts" goal through the existing goals API.

Deliberately later: festival gifting seasons (dates move each year, see open questions), wedding guest list that feeds the wedding budget (guests x per-plate cost into the life plan), linking `people` category UPI payees to a person to show money sent to family, sharing parts of the circle with the partner.

### Hooks into what exists

- **Habits.** Add `Area::People`. New rules in a new pure `planner/people.rs`, merged into `habits::build` under the 2-habit cap for this area:
  - `catch_up:{person_id}` (monthly cadence label, low impact; medium for family): when `last_contact_on + every_days` has passed or falls in the next 7 days. `due_on` is that date. Only the two most overdue people become habits; the People page shows the rest. Title "Call A", why "Last caught up 5 weeks ago."
  - `gift:{date_id}:{year}` (once, medium): when a date with a gift budget is within `remind_days + 14` days and no gift for that year is bought or given. `due_on` = date minus `remind_days`. Title "Gift for A's birthday on 14 Dec, about ₹2,000."
  - `gift_fund` (once, low): when planned gifts in the next 12 months exceed ₹10,000 and there is no active goal named "Gifts". Why gives the monthly figure; action links to the gift plan.
- **Quarterly check-in.** `QuarterReport` gains `people: Option<PeopleReport>`: catch-ups logged, people past their catch-up date (count), gifts given in the period (paise) vs budgeted, gifts budgeted for the next quarter (paise, with count of occasions), visit costs, and `people` category spend for the period vs previous (money sent to individuals, shown without names). Its own `wins` and `watch`, at most 2 each. Examples: "₹14,000 of gifts are due next quarter across 5 occasions." "3 family members are past their catch-up date." No new step: the report is enough.
- **Calendar feed.** Add `reminders::from_dates(dates, today)` that emits one all-day event on the actual day for each important date in the next 90 days (`uid joy-pdate-{date_id}-{yyyy}@joy`), next to the habit events. The `gift` and `catch_up` habits already reach the feed through `due_on`. Event text is generic by default ("Birthday, family", "Catch up with someone"); a setting can turn on names.
- **Dashboard.** `UpcomingDatesCard`: the next three important dates within 14 days, with gift status. Hidden when empty.
- **Dates (couple) module.** No change in the first steps. Later, an upcoming anniversary of the couple's own could prompt a date idea from the jar.
- **Goals.** `gift_fund` and the gift plan call the existing `POST /api/goals` to create a custom "Gifts" goal; no new goal kind.

### Data model

```
people
  person_id         TEXT PRIMARY KEY
  user_id           TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  name              TEXT NOT NULL                -- name or nickname, 1..40 chars
  circle            TEXT NOT NULL CHECK (circle IN ('family', 'close', 'friend', 'work', 'other'))
  every_days        INTEGER CHECK (every_days BETWEEN 7 AND 365)   -- NULL = no catch-up nudge
  last_contact_on   TEXT                          -- 'YYYY-MM-DD', kept equal to max(touches.on_day)
  note              TEXT NOT NULL DEFAULT ''      -- max 280 chars
  archived          INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
  created_at        DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  INDEX (user_id, archived)

person_dates
  date_id           TEXT PRIMARY KEY
  user_id           TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  person_id         TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE
  kind              TEXT NOT NULL CHECK (kind IN ('birthday', 'anniversary', 'remembrance', 'other'))
  label             TEXT NOT NULL DEFAULT ''      -- for 'other', e.g. "Housewarming"
  month             INTEGER NOT NULL CHECK (month BETWEEN 1 AND 12)
  day               INTEGER NOT NULL CHECK (day BETWEEN 1 AND 31)
  year              INTEGER                       -- optional; enables "turns 60"
  remind_days       INTEGER NOT NULL DEFAULT 7 CHECK (remind_days BETWEEN 0 AND 60)
  gift_budget_paise INTEGER CHECK (gift_budget_paise > 0)
  created_at        DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  INDEX (user_id, month, day)
  -- month/day instead of 'YYYY-MM-DD' because the date repeats and the year is often unknown.
  -- 29 Feb falls on 28 Feb in other years.

touches
  touch_id          TEXT PRIMARY KEY
  user_id           TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  person_id         TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE
  on_day            TEXT NOT NULL                 -- 'YYYY-MM-DD'
  kind              TEXT NOT NULL CHECK (kind IN ('call', 'visit', 'message', 'met'))
  cost_paise        INTEGER CHECK (cost_paise > 0) -- visits only, optional
  note              TEXT NOT NULL DEFAULT ''      -- max 140 chars
  created_at        DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  INDEX (person_id, on_day DESC)
  INDEX (user_id, on_day)

gifts
  gift_id           TEXT PRIMARY KEY
  user_id           TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE
  person_id         TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE
  date_id           TEXT REFERENCES person_dates (date_id) ON DELETE SET NULL
  for_year          INTEGER                       -- which year's occasion; NULL for a loose idea
  status            TEXT NOT NULL DEFAULT 'idea' CHECK (status IN ('idea', 'bought', 'given'))
  title             TEXT NOT NULL                 -- 1..80 chars
  amount_paise      INTEGER CHECK (amount_paise > 0)
  on_day            TEXT                          -- 'YYYY-MM-DD' bought or given
  txn_id            TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL
  created_at        DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
  INDEX (user_id, status)
  INDEX (person_id)

user_settings  (new column)
  feed_names        INTEGER NOT NULL DEFAULT 0 CHECK (feed_names IN (0, 1))
```

Every handler query filters by `user_id`, including lookups by `person_id`, `date_id` and `gift_id`, so one user can never reach another's rows by guessing an id. A `txn_id` on a gift must belong to the same user.

### API (`/api/people`, JSON, all protected)

| Method         | Path                  | Request                                                                               | Response                                                                                                                       |
| -------------- | --------------------- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| GET            | `/`                   | –                                                                                     | `{ people: PersonRow[], upcoming: Upcoming[] (60 days), catch_up: PersonRow[] (due or overdue) }`                              |
| POST           | `/`                   | `{ name, circle, every_days?, note? }`                                                | `PersonRow`                                                                                                                    |
| GET            | `/{id}`               | –                                                                                     | `{ person: PersonRow, dates: PersonDate[], gifts: Gift[], touches: Touch[] (last 20) }`                                        |
| PATCH          | `/{id}`               | `{ name?, circle?, every_days?, note?, archived? }`                                   | `PersonRow`                                                                                                                    |
| DELETE         | `/{id}`               | –                                                                                     | 204; hard delete with cascade (archiving is the PATCH)                                                                         |
| POST           | `/{id}/touches`       | `{ kind, on_day?, cost_paise?, note? }`                                               | `PersonRow` (with new `last_contact_on`)                                                                                       |
| DELETE         | `/touches/{touch_id}` | –                                                                                     | 204; recomputes `last_contact_on`                                                                                              |
| POST           | `/{id}/dates`         | `{ kind, label?, month, day, year?, remind_days?, gift_budget_paise? }`               | `PersonDate`; 422 on an impossible day such as 31 Apr                                                                          |
| PATCH / DELETE | `/dates/{date_id}`    | same fields, all optional                                                             | `PersonDate` / 204                                                                                                             |
| POST           | `/gifts`              | `{ person_id, date_id?, for_year?, title, status?, amount_paise?, on_day?, txn_id? }` | `Gift`                                                                                                                         |
| PATCH / DELETE | `/gifts/{gift_id}`    | same fields, all optional                                                             | `Gift` / 204                                                                                                                   |
| GET            | `/gift-plan`          | –                                                                                     | `{ months: { month: 'YYYY-MM', budget_paise, occasions }[] (12), total_paise, monthly_paise, given_this_year_paise, goal_id }` |
| PUT            | `/settings`           | `{ feed_names: boolean }`                                                             | `{ feed_names }`                                                                                                               |

`PersonRow = { id, name, circle, every_days, last_contact_on, next_due_on, status: 'overdue' | 'due_soon' | 'ok' | null }`. `Upcoming = { date_id, person_id, name, kind, label, on, days_away, turns, gift_budget_paise, gift_status }`. Names never appear in URLs or query strings; paths carry ids only.

### Web

- Route `/people`, page `web/src/pages/PeoplePage.tsx`: `UpcomingList` (60 days, gift status chips), `CatchUpList` (one tap per row, long-press or menu for kind and cost), `CircleList` grouped by circle, `GiftPlanCard` (12 months, monthly figure, "Make a Gifts goal").
- Route `/people/:id`, `PersonPage.tsx`: dates, gifts, recent touches, edit sheet.
- Dashboard: `UpcomingDatesCard`.
- `CheckInPage`: render `report.people` when present.
- Navigation: see open question 1.

## 3. Privacy

- **What is sensitive.** Weight, check-up dates and notes are health data. Names and birthdays are data about third parties who did not sign up. Collect the minimum: no phone, email, address, photos, medical conditions or relationship notes beyond short free text; the UI says so next to note fields.
- **Deletion.** Every new table cascades from `users`. Health marks and people hard-delete from the UI. Account deletion removes all of it.
- **Export.** `handlers/export.rs` lists tables by name; add the six new tables so the owner can take their data with them.
- **Backups.** Encrypted backups (`backup.rs`) copy the whole database, so new tables are covered without change.
- **Calendar feed.** The feed is a bearer-token URL synced to a third-party calendar. Default event text has no names (`feed_names = 0`) and never any health values. Resetting the link already exists.
- **Partner.** Phase 5 data is per user and never shown to the partner in the couple; the couple export does not include it.
- **Logs.** Request bodies are not logged today; keep it that way for the new routes, and keep ids, not names, in paths.
- **Public repo.** Tests and fixtures use synthetic data only ("Person A", "Aunt B", weights such as 70.0 kg, dates in a fixed test year). No seed migration inserts people, dates or marks. Screenshots in PRs use a synthetic account. Do not copy anything from the owner's database into tests or docs.

## 4. Build order

Each step is one PR with its own tests (pure planner tests plus an integration test where a handler is new). Effort: S under half a day, M about a day, L two days or more.

| #   | PR                                                                                                                                                                                                        | Effort |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| 1   | `Area::Health` and `Area::People`, per-area habit cap in `habits::build`, icons in `HabitsCard`. No new rules yet.                                                                                        | S      |
| 2   | Food money split: delivery merchant list, eating-out share and orders per week in the habits input, the `eating_out` rule, `eating_out_cap_paise` setting, `GET /api/diet` returning `money` only.        | M      |
| 3   | Diet report section: `DietReport` with money lines in `QuarterReport`, `serde(default)` for old summaries, rendering in `CheckInPage`.                                                                    | M      |
| 4   | Diet habits and weeks: migration for `diet_habits`, `diet_weeks`, `diet_week_habits`; endpoints; `diet_week` rule; `HealthPage` with `DietWeekCard` and `FoodMoneyCard`; habit hit rates in `DietReport`. | L      |
| 5   | Health marks: migration, endpoints, optional `body` check-in step (`Step.optional`), `health_checkup` rule, `BodyCard`, weight change in the report. Add diet tables to export.                           | M      |
| 6   | People core: migration for `people`, `touches`; endpoints; `catch_up` rule; `PeoplePage` with `CatchUpList` and `CircleList`; navigation change.                                                          | L      |
| 7   | Important dates: `person_dates`, endpoints, `from_dates` in the calendar feed with `feed_names`, `UpcomingDatesCard` on the dashboard.                                                                    | M      |
| 8   | Gifts: `gifts` table, endpoints, `gift` and `gift_fund` rules, gift plan endpoint and card, "Make a Gifts goal" using the goals API, `PersonPage`.                                                        | M      |
| 9   | People report section in the check-in (`PeopleReport`, visit costs, `people` category spend). Add people tables to export.                                                                                | S      |

Steps 1–3 need no new data entry and give value from statements alone, so they can ship first and be judged before the logging features.

## 5. Open questions for the owner

1. **Navigation.** The phone tab bar has five tabs. Proposed: rename "Dates" to "People" with two sub-tabs (Us, which is today's Dates, and Circle), and add a sixth tab "Health". Alternative: keep five tabs and reach Health from the Today page only. Which do you want?
2. **Weekly diet log in the calendar.** The `diet_week` habit would put a reminder in your calendar every week. Do you want it there, or only in the app?
3. **Festival gifting.** Diwali, Rakhi and similar dates move every year. Is a yearly "gift season" budget you set by hand (one amount and month per festival) enough, or do you want festival dates entered each year?
4. **Sharing with your partner.** Should family dates (for example both sets of parents' anniversaries) be shared with your partner in the couple, or stay private to each of you as proposed?
5. **Body numbers.** Is weight (and optionally waist) the right quarterly measure, or would you rather track only the annual check-up and skip body numbers entirely?
