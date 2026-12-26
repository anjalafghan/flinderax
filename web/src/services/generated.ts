// Generated from the Rust structs by `src/ts_bindings.rs`. Do not edit:
// change the struct, then run `UPDATE_GOLDEN=1 cargo test ts_bindings`.

export type DailyCheck = { personal_over_paise: number, dates_over_paise: number, cards_paise: number, ready_paise: number, card_gap_paise: number, other_gap_paise: number, offer: ReserveOffer | null, };

export type ReserveOffer = { period: string, key: string, card: string, account_id: string, reserve: string, open_paise: number, gap_paise: number, max_paise: number, };

export type Profile = { policies: Array<Policy>, liquid_deposits: Array<string>, target_months: number, age: number, retire: number, through: number, inflation_bps: number, return_bps: number, pension_bps: number, step_bps: number, tax_due: string, tax_year: string, essentials: string, tax_estimate: string, tds: string, advance: string, retirement_assets: string, retirement_spend: string, investing: string, pension: string, other_assets: string, equity: string, other_debt: string, other_investments: string, support: string, future_needs: string, available_for_family: string, health_target: string, parents_target: string, disability_target: string, revolving: string, equity_exposure: string, purchase: string, extra_income: string, };

export type Policy = { name: string, kind: string, renewal: string, terms: string, cover: string, premium: string, deductible: string, employer: boolean, };

export type Flows = { invested: string, withdrawn: string, principal: string, interest: string, };

export type Wealth = { flows: Flows | null, investment_change_paise: number | null, month: string, assets_paise: number, debt_paise: number, net_paise: number, liquid_net_paise: number, cards_paise: number, retirement_paise: number, invested_paise: number, equity_paise: number, };

export type Runway = { emergency_paise: number, essential_paise: number, lifestyle_paise: number, target_paise: number, months: number | null, lifestyle_months: number | null, gap_paise: number, status: string, };

export type Scenario = { name: string, first_short: string | null, needs_inputs: boolean, gap_paise: number, impact_paise: number, response: string, };

export type Retirement = { first_month_paise: number, required_paise: number, projected_paise: number, required_monthly_paise: number, gap_paise: number, earliest_age: number | null, purchase_cost_paise: number, raised_paise: number, step_up_paise: number, };

export type Protection = { kind: string, personal_paise: number, employer_paise: number, required_paise: number, gap_paise: number, };

export type ReviewStep = { text: string, to: string, };

export type Review = { runway: Runway, wealth: Wealth, retirement: Retirement | null, scenarios: Array<Scenario>, policies: Array<Protection>, actions: Array<ReviewStep>, tax_paise: number, budget_margin_paise: number, };

export type PlanningOut = { revision: number, profile: Profile, review: Review, history: Array<Wealth>, deposits: Array<[string, string]>, };

export type Category = { key: string, label: string, 
/**
 * Its umbrella; `None` for money that is not spending, for EMIs (held on their own line) and for
 * a row not filed yet.
 */
group: Group | null, 
/**
 * Spending at all (`alerts::is_spending`): not a transfer, income, investment, refund, a buy put
 * on EMI or money lent.
 */
spending: boolean, };

export type Group = "food" | "travel" | "dates" | "home" | "me" | "people" | "other";

export type TodayOut = { alerts: Array<Alert>, week: WeekBrief, 
/**
 * The treat jar's unlocked money; `None` until the jar is wired in (Task 9).
 */
treat_jar_paise: number | null, 
/**
 * The People nudge; `None` until People is wired in (Task 9).
 */
people_nudge: string | null, 
/**
 * "2 of 3 this week, a good-week run of 3, and …".
 */
life_line: string, };

export type Alert = { kind: AlertKind, count: number, text: string, to: string, };

export type AlertKind = "gap" | "question" | "texts" | "did_it_happen" | "duplicates";

export type WeekBrief = { gym_days: number, gym_target: number, healthy_days: number, healthy_target: number, within_means: boolean, money_tracked: boolean, met: number, run: number, 
/**
 * Anything ticked this week yet.
 */
ticked: boolean, };

export type RecordKind = "payment" | "goal" | "account" | "card" | "income" | "transaction";

export type DuplicateSide = { name: string, detail: string, to: string, };

export type DuplicatePair = { key: string, kind: RecordKind, text: string, sides: Array<DuplicateSide>, 
/**
 * "Remove the one on 1 Oct": joy can take the extra bank row out itself. None: it is changed on
 * its own page.
 */
remove: string | null, };

export type DuplicateChoice = "both_real" | "remove";

export type DuplicateAnswer = { key: string, choice: DuplicateChoice, };

export type ReviewBefore = { income_paise: number, spent_paise: number, dates_spent_paise: number | null, moved_to_savings_paise: number, };

export type MonthReview = { start: string, end: string, 
/**
 * What actually came in: the period's own-account credits filed as income.
 */
income_paise: number, 
/**
 * What the plan expected to come in (`Planned`).
 */
planned_income_paise: number, spent_paise: number, allowance_paise: number, dates_spent_paise: number | null, dates_allowance_paise: number | null, moved_to_savings_paise: number, planned_move_paise: number, goals: Array<GoalStep>, good_weeks: number, weeks: number, 
/**
 * The five categories most was spent on, biggest first.
 */
top: Array<CategoryAmount>, sentences: Array<string>, 
/**
 * `None` when nothing was recorded before it.
 */
before: ReviewBefore | null, previous: string | null, next: string | null, };

export type GoalStep = { name: string, added_paise: number, saved_paise: number, target_paise: number, };

export type CategoryAmount = { category: string, paise: number, };

export type BudgetView = { spent: string, 
/**
 * This month's budget, including anything rolled over. Empty when none is set.
 */
budget: string, 
/**
 * Raw standing amount for the edit field ("6000" or "").
 */
budget_raw: string, 
/**
 * 0–100, for a progress bar.
 */
pct: number, over: boolean, 
/**
 * What is left of this month's budget, never below zero ("₹15,370"). Empty when none is set.
 */
left: string, 
/**
 * "includes ₹1,800 from last month", or empty.
 */
carry_note: string, 
/**
 * Last month's leftover, offered until we choose to roll it over or start fresh.
 */
rollover: Rollover | null, 
/**
 * The same figures as data, for the page to format (G3): the couple's currency symbol,
 * spent, the budget with anything rolled over (None when none is set), what is left of it
 * (never below zero), and what was rolled over.
 */
currency: string, spent_paise: number, budget_paise: number | null, left_paise: number | null, carry_paise: number, };

export type Rollover = { 
/**
 * "October".
 */
month: string, spent: string, budget: string, left: string, spent_paise: number, budget_paise: number, left_paise: number, };

export type PastMonth = { label: string, spent: string, 
/**
 * Empty when no budget was set.
 */
budget: string, spent_paise: number, budget_paise: number | null, };

export type GroupsOut = { groups: Array<DateGroup>, };

export type DateGroup = { 
/**
 * `YYYY-MM-DD`.
 */
first_day: string, last_day: string, 
/**
 * The name a new date gets unless one is typed ("A date on 12–13 Dec").
 */
title: string, 
/**
 * The Dates payments (offered ticked).
 */
rows: Array<GroupTxn>, 
/**
 * Card payments of a going-out kind on these days (offered unticked).
 */
card_rows: Array<GroupTxn>, 
/**
 * Kept or planned dates on these days.
 */
dates: Array<GroupDate>, 
/**
 * Other eligible dates, offered only for explicit selection.
 */
other_dates: Array<GroupDate>, 
/**
 * The sum of `rows`.
 */
total_paise: number, };

export type GroupTxn = { txn_id: string, 
/**
 * `YYYY-MM-DD`.
 */
day: string, merchant: string | null, 
/**
 * The person's own UPI note, else the remark in the row's raw text (D1).
 */
note: string | null, 
/**
 * The card's or the account's name.
 */
source_name: string | null, amount_paise: number, 
/**
 * The other row of the same payment recorded twice (a hand-typed card row and its bank text,
 * `rules::date_groups::twins`), when both are in this group: tick one of the two, never both.
 */
twin_of?: string, };

export type GroupDate = { history_id: number, title: string, 
/**
 * `YYYY-MM-DD`, local.
 */
day: string, 
/**
 * The cost typed for it while no payment is linked yet: a confirm replaces it (F-I14).
 */
typed_cost_paise: number | null, 
/**
 * When only one day of a two-day group is eligible, its payment day.
 */
only_for_day?: string, };

export type ConfirmGroup = { txn_ids: Array<string>, history_id?: number, title?: string, 
/**
 * `YYYY-MM-DD`, today or before.
 */
on?: string, place?: string, };

export type ConfirmOut = { history_id: number, 
/**
 * The date's real cost after the confirm.
 */
total_paise: number, 
/**
 * Payments newly linked by this confirm (a repeat on the same date links none).
 */
linked: number, 
/**
 * The cost someone had typed for the kept date, now replaced by its payments (F-I14).
 */
replaced_cost_paise: number | null, };

export type SkipGroup = { txn_ids: Array<string>, };

export type SkipOut = { skipped: number, };

export type CreateToken = { 
/**
 * 1 to 80 characters, trimmed.
 */
name: string, 
/**
 * One or more of `scopes::ALLOWED_SCOPES`, each once.
 */
scopes: Array<string>, 
/**
 * Days until it stops working, 1 to 365; none means never.
 */
expires_in_days?: number, };

export type TokenView = { id: string, name: string, scopes: Array<string>, created_at: string, last_used_at: string | null, expires_at: string | null, revoked_at: string | null, };

export type CreatedToken = { token: string, id: string, name: string, scopes: Array<string>, created_at: string, expires_at: string | null, };

export type AuditView = { id: number, token_id: string, method: string, route: string, 
/**
 * The answer's status; 0 while the write is still running (its row is written first).
 */
status: number, created_at: string, };

export type TokenInfo = { id: string, scopes: Array<string>, };

export type StatementResult = { total: number, added: number, 
/**
 * Already recorded: the same file or an overlapping one imported before.
 */
duplicates: number, 
/**
 * Alert rows this statement confirmed. Same number as `upgraded`; kept for older clients.
 */
matched_alerts: number, 
/**
 * Bank-alert transactions that the statement confirmed (kept, with the statement's reference and text).
 */
upgraded: number, 
/**
 * Rows already in joy with no account or card that this import put on its account or card.
 */
linked: number, 
/**
 * Rows under the header that could not be read.
 */
skipped: number, 
/**
 * Rows this import left without a category.
 */
uncategorized: number, 
/**
 * Rows this import added or confirmed that got a category from structure, rules or keywords.
 */
categorized: number, first_date: string | null, last_date: string | null, balance_updated: BalanceUpdated | null, 
/**
 * The account kept a balance known after this statement ends, so the statement's closing one wasn't applied.
 */
balance_kept: BalanceKept | null, 
/**
 * Rows from earlier imports whose category changed when this import re-checked them.
 */
older_recategorized: number, 
/**
 * Each row's balance follows from the one before it (in file order, or reversed).
 */
chain_ok: boolean, opening_paise: number | null, closing_paise: number | null, 
/**
 * Bank-alert transactions on this account or card inside the statement's dates that the statement never confirmed.
 */
not_on_statement: number, 
/**
 * A payee the user seems to pay and receive from, when no holder names are saved.
 */
holder_name_suggestion: string | null, 
/**
 * What a card statement's summary box did to the card's bill: always empty until card bills
 * come back in Stage 2.
 */
card_bill: unknown, 
/**
 * Notes this import put on rows that had none (added, confirmed or already there).
 */
notes_added: number, 
/**
 * Rows this import filed by their note ("DATE FOOD" is Dates), added or already there.
 */
filed_by_note: number, };

export type BalanceKept = { account_name: string, balance_paise: number, 
/**
 * The local day the kept balance was known (`YYYY-MM-DD`).
 */
set_on: string, statement_paise: number, statement_on: string, };

export type BalanceUpdated = { account_name: string, balance_paise: number, };

export type TxnRow = { txn_id: string, occurred_on: string, direction: string, amount_paise: number, merchant: string | null, category: string, card_id: string | null, account_id: string | null, 
/**
 * The card's or account's name.
 */
source_name: string | null, last4: string | null, source: string, created_at: string, 
/**
 * The category was set by hand, so automatic re-checks leave it alone.
 */
category_locked: boolean, 
/**
 * A statement listed it (a bank text it confirmed, or a line it added), preflight M13.
 */
on_statement: boolean, 
/**
 * The person's own UPI note ("CAB RIDE TO METRO"): the `note` column a statement filled, else
 * the remark in the row's raw narration. Never the narration itself (it carries the payee's VPA).
 */
note: string | null, 
/**
 * Where the money left from or came into (PF-I9): `spending` (HDFC), `reserve` (Kotak: its
 * withdrawals are answered through their question, S5-R1/R7), `card`, or `other` (an RD, a
 * locked account, none).
 */
account_side: string, personal_extra?: boolean, savings_funded?: boolean, 
/**
 * A category the page offers for it with one tap (O-5: "Office travel?" for a metro, train,
 * bus or UTS payee). Only a suggestion: nothing refiles the row until that tap.
 */
suggested_category: string | null, 
/**
 * A debit's "what was it?" pot to start on (`rules::money::picker::row_guess`): set by the
 * transactions list for HDFC, card and Kotak rows.
 */
guess: PickerPot | null, 
/**
 * An HDFC or card debit's "what was it?" ready to show (`rules::money::picker::bank_picker`),
 * set by the transactions list. A Kotak row uses its question's.
 */
picker: Array<PotChoice> | null, };

export type UpdateTxn = { personal_extra?: boolean, savings_funded?: boolean, txn_id: string, 
/**
 * Left out: the category stays (to fix only the amount or day).
 */
category?: string, merchant?: string, remember?: boolean, 
/**
 * A new amount or day: only for a row typed in by hand. The bank's own rows keep the bank's.
 */
amount_paise?: number, 
/**
 * The new amount as typed in rupees ("1,200.50"): the server turns it into paise
 * (`validate::paise_from_text`). Not with `amount_paise`.
 */
amount?: string, occurred_on?: string, };

export type FileTxns = { txn_ids: Array<string>, category: string, };

export type UpdateResult = { status: boolean, 
/**
 * Other uncategorised transactions the new rule also applied to.
 */
recategorized: number, };

export type CategorizePayee = { payee: string, category: string, remember?: boolean, 
/**
 * The list's window, so the write re-files what was shown (365 by default).
 */
days?: number, };

export type Categorized = { updated: number, };

export type PayeeList = { 
/**
 * Every untagged debit in the window, payees cut off by the limit included.
 */
total_uncategorized_paise: number, 
/**
 * The money in the returned payees.
 */
covered_paise: number, payees: Array<PayeeRow>, };

export type PayeeRow = { payee: string, count: number, paise: number, last_on: string, 
/**
 * This payee's share of `total_uncategorized_paise`, in basis points.
 */
share_bps: number, suggestion: string | null, 
/**
 * One raw narration for the payee, with 12-digit-or-longer reference numbers masked.
 */
sample: string, };

export type RememberedPayee = { pattern: string, 
/**
 * `uncategorized`: joy asks each time.
 */
category: string, max_paise: number | null, };

export type SetPayeeRule = { pattern: string, 
/**
 * A category, or `uncategorized`: ask me each time.
 */
category: string, 
/**
 * Rupees as typed; empty or left out: any amount.
 */
up_to?: string, };

export type Before = { 
/**
 * The last period's day this one has got as far as.
 */
by: string, 
/**
 * Spent by that day.
 */
paise: number, 
/**
 * The average of the last three periods by the same day; `None` until there are three.
 */
average_paise: number | null, 
/**
 * The first day any card was read, when that is after the earliest period compared: what went on
 * cards before it is not in these figures.
 */
cards_from: string | null, };

export type SpendingBreakdown = { 
/**
 * The pay period: its first day and the next payday (not included).
 */
start: string, until: string, 
/**
 * The period's last day (the day before `until`).
 */
end: string, in_paise: number, out_paise: number, refunds_paise: number, 
/**
 * Money in less money out (negative when more went out).
 */
net_paise: number, before: Before | null, 
/**
 * Most spent first.
 */
categories: Array<CategorySpend>, 
/**
 * The same, under their groups, most spent first; they add up to `out_paise`.
 */
groups: Array<GroupSpend>, payees: Array<PayeeSpend>, 
/**
 * Oldest first, this month last.
 */
months: Array<MonthFlow>, };

export type CategorySpend = { category: string, 
/**
 * As shown (`rules::categories::label`, or the plan's own line: "On cards", "From the reserve").
 */
label: string, paise: number, count: number, 
/**
 * Its share of the period's spending, in basis points (1/100 of a percent).
 */
share_bps: number, };

export type GroupSpend = { key: string, label: string, paise: number, count: number, 
/**
 * Its share of the period's spending, in basis points.
 */
share_bps: number, 
/**
 * What went on it by the same day of the last period; `None` with no last period to compare.
 */
before_paise: number | null, 
/**
 * Most spent first.
 */
categories: Array<CategorySpend>, };

export type PayeeSpend = { payee: string, paise: number, count: number, };

export type MonthFlow = { 
/**
 * `YYYY-MM`.
 */
month: string, in_paise: number, out_paise: number, 
/**
 * The bigger of in and out across the months shown is 10 000: what each bar is drawn against.
 */
in_bps: number, out_bps: number, };

export type CreateTxn = { 
/**
 * `YYYY-MM-DD`: today or before, within about three years.
 */
occurred_on: string, 
/**
 * `debit` (paid) or `credit` (received).
 */
direction: string, 
/**
 * Rupees as typed ("120", "₹1,200.50"): the server turns them into paise.
 */
amount: string, merchant?: string, category: string, 
/**
 * A cash account (its balance moves). Left out with no card: the only cash account.
 */
account_id?: string, 
/**
 * A card purchase affects estimates only. The bank supplies its own figures.
 */
card_id?: string, };

export type Created = { txn_id: string, };

export type TxnId = { txn_id: string, };

export type ParsePayload = { text: string, };

export type IngestResult = { 
/**
 * created | duplicate | unrecognized
 */
status: string, transaction: TxnRow | null, balance_updated: BalanceUpdated | null, 
/**
 * A word for the phone about what the text meant, when there is one.
 */
hint: string | null, };

export type Inbox = { count: number, items: Array<InboxItem>, 
/**
 * How many unread texts name each bank, most first: the bank whose template keeps failing
 * is the one the parser should learn next.
 */
by_bank: Array<BankCount>, };

export type InboxItem = { alert_id: string, text: string, source: string, received_at: string, };

export type BankCount = { bank: string, count: number, };

export type KeyStatus = { has_key: boolean, created_at: string | null, last_used_at: string | null, };

export type NewKey = { key: string, };

export type Plan = { today: string, period: PeriodOut, safe_to_spend: Figure, 
/**
 * Safe to spend said as money in hand, free and held (O-1).
 */
in_hand: InHand, 
/**
 * Each fixed payment the spending account pays this pay period: amount, paid so far, left (O-2).
 */
fixed: Array<FixedOut>, 
/**
 * What those fixed payments still hold until payday: their `left_paise` added up.
 */
fixed_left_paise: number, per_week: Figure, status: Status, budget: Budget, spending: Spending, cash: CashOut, accounts: Array<AccountEarmarks>, cards: Array<CardOut>, questions: Array<QuestionOut>, dates_pot: DatesPot | null, 
/**
 * The month in order: save, invest, needs, wants, dates, cards, spend.
 */
order: Array<Step>, upcoming: Array<Upcoming>, actions: Array<Action>, recovery: Recovery | null, next_period: NextPeriod | null, 
/**
 * Planned dates still to come: said beside Safe to Spend.
 */
planned: Planned, 
/**
 * Spare money in the reserve and the job it is given.
 */
spare: SparePlan, 
/**
 * Cash in the spending account beyond what this pay period still needs.
 */
idle_paise: number, 
/**
 * The month's wants: Dates, envelopes, wants paid as fixed payments, personal money, and
 * money taken back out of envelopes (Stage 3).
 */
wants: WantsOut, 
/**
 * The weekly check: this week and last, the run, food nudges (Stage 4). Worked out on the
 * final pass only (`replay::run`, F-M22); a replayed pass leaves it empty.
 */
week: WeekOut, 
/**
 * The treat jar today (Stage 4).
 */
treat_jar: TreatJarOut, 
/**
 * The four pots: Myself, Dates, Needs and Savings (Stage 5).
 */
pots: Pots, date_transfer?: DateTransfer, 
/**
 * The month in one sentence (S5-R10).
 */
month_line: string, 
/**
 * Money that came into the spending account, still to say what it was (S7-T13).
 */
money_in: Array<MoneyInOut>, 
/**
 * Card bills paid through an app that names no card, still to say which card.
 */
card_payments: Array<CardPaymentOut>, daily?: DailyCheck, 
/**
 * Allocated, funded and awaiting money in every account and goal, in one order of who is paid
 * first; each goal's projected fully-funded month and how a gap closes (ruling
 * 2026-12-21-funded-money). The forecasts and recovery are worked out on the final pass.
 */
funding: FundingOut, 
/**
 * What the accounts hold, split by what it is kept for, and what is promised beyond it
 * (ruling 2026-12-22-left-to-spend). Worked out on the final pass.
 */
standing: Standing, 
/**
 * This period's pay is due and the bank has not shown it (ruling 2026-12-23-bank-says).
 */
pay_waiting_text?: string, };

export type PeriodOut = { 
/**
 * The last payday (the key for this period's allocation in the ledger).
 */
start: string, 
/**
 * The next payday: the safe number covers today up to this date.
 */
until: string, days_left: number, 
/**
 * "October money".
 */
label: string | null, next_income: NextIncome | null, };

export type NextIncome = { label: string, arrives: string, };

export type Figure = { paise: number, how: How, };

export type How = { terms: Array<Term>, 
/**
 * What the terms come to, once [`How::equals`] has closed it.
 */
result_paise: number, 
/**
 * The figure's name ("Personal"), once closed.
 */
result_label: string, };

export type Term = { label: string, paise: number, };

export type Status = "green" | "yellow" | "red";

export type Budget = { income_paise: number, 
/**
 * Of `income_paise`, what a partner puts in (0 when there is none).
 */
partner_paise: number, needs_paise: number, 
/**
 * The spending (wants) allowance, the partner's money included.
 */
spending_paise: number, savings_paise: number, 
/**
 * Card EMI instalments this month: the first savings line (S6-R1), moved with the savings to
 * each card's pay-from account and held there as card money until the bill.
 */
card_emis_paise: number, 
/**
 * Savings paid as fixed payments (the SIP, an RD), card EMIs left out.
 */
sip_paise: number, 
/**
 * Savings beyond the SIP: moves to the reserve every month.
 */
rest_savings_paise: number, 
/**
 * The monthly share of the needs the reserve pays (yearly bills, every-few-months ones).
 */
reserve_needs_paise: number, 
/**
 * The monthly share of the wants the reserve pays (a yearly subscription paid in one go).
 */
wants_set_aside_paise: number, 
/**
 * What should reach the reserve each month: the rest of savings + the reserve's needs and
 * wants shares + the wants goals' monthly amounts, less what is skipped or kept.
 */
allocation_paise: number, 
/**
 * Of the rest of savings, what goes to needs goals by priority this month.
 */
needs_goals_paise: number, 
/**
 * Out of the spending allowance, what goes to wants goals this month.
 */
wants_goals_paise: number, 
/**
 * The rest of savings no goal takes.
 */
plain_savings_paise: number, 
/**
 * Needs goals skipped this month: their share stays in plain savings.
 */
skipped_paise: number, 
/**
 * Goals kept in the spending account: this month's share stays there.
 */
kept_paise: number, 
/**
 * Every goal this month, needs first by priority, then wants.
 */
goals: Array<GoalPlan>, 
/**
 * The wants listed as fixed payments, a month's share each.
 */
wants_listed_paise: number, 
/**
 * Savings in order: card EMIs, the SIP, need goals, the treat jar, plain savings.
 */
savings_split: Array<SplitLine>, 
/**
 * The allowance less Dates, want goals and wants paid as fixed payments,
 * plus money back from envelopes this period: yours to spend on anything else this month.
 */
personal: Figure, };

export type SplitLine = { key: string, label: string, paise: number, };

export type GoalPlan = { id: string, name: string, bucket: GoalBucket, target_paise: number, 
/**
 * Contributions less draws.
 */
saved_paise: number, 
/**
 * What this month's move puts towards it: from savings for a need, from the spending
 * allowance for a want.
 */
this_month_paise: number, 
/**
 * What it needs each month from now to make its (effective) date.
 */
needs_monthly_paise: number, months_left: number, status: GoalStatus, 
/**
 * Fully saved and something to buy: take it out of the reserve and buy it.
 */
ready: boolean, 
/**
 * For a goal projected to miss its date: the month it is projected fully funded (the funding
 * forecast fills it on the plan's final pass).
 */
reached_by: string | null, 
/**
 * For a goal that's behind or drawn on: what to do about it, plainly.
 */
fixes: Array<string>, 
/**
 * Skipped this month. Needs stay in savings and wants return to the allowance.
 */
skipped_paise: number, 
/**
 * Its money stays in the spending account (set aside there) instead of moving to the reserve.
 */
keep: boolean, 
/**
 * The account it is kept in.
 */
account_id: string | null, 
/**
 * Taken out by answered withdrawals: never more than the goal held.
 */
drawn_paise: number, 
/**
 * What withdrawals asked of this goal beyond what it held (for the plan's dip order).
 */
untaken_paise: number, 
/**
 * The date it is planned to be reached: its own date, moved later by its draws' refill months.
 */
ready_by: string | null, 
/**
 * After a draw: the first of the month it is whole again at its refill pace, while that is
 * still ahead.
 */
back_on_track_by: string | null, protected: boolean, emergency: boolean, refill_left_paise: number, };

export type GoalStatus = "done" | "awaiting_funding" | "on_track" | "behind" | "open" | "skipped" | "waiting";

export type GoalBucket = "needs" | "wants";

export type TakeBackReason = "take_back" | "pause" | "bought" | "treat";

export type WantsOut = { allowance_paise: number, dates_paise: number, 
/**
 * What the envelopes take this month.
 */
envelopes_paise: number, 
/**
 * Wants paid as fixed payments.
 */
wants_listed_paise: number, 
/**
 * Taken back out of envelopes and moved to the spending account this pay period.
 */
back_paise: number, 
/**
 * The budget's personal money, the same figure (M15).
 */
personal: Figure, envelopes: Array<EnvelopeOut>, take_backs: Array<TakeBackOut>, 
/**
 * The 12 money months after this one, as "Can I afford it?" takes them for `when`.
 */
months: Array<MonthChoice>, };

export type EnvelopeOut = { id: string, name: string, 
/**
 * 1..n down the list, by (priority, name, id).
 */
position: number, target_paise: number, 
/**
 * What it holds (contributions less draws).
 */
saved_paise: number, 
/**
 * Its monthly amount: the one set, else its date's pace.
 */
monthly_paise: number, 
/**
 * Whether a monthly amount is set (otherwise it follows its date).
 */
monthly_set: boolean, 
/**
 * The date it is wished for.
 */
wish_by: string | null, 
/**
 * The first of the month it is full at its monthly amount.
 */
ready_by: string | null, 
/**
 * `ready_by` as the month's word ("February", "May 2031"): the web never formats months (F-I6).
 */
ready_word: string | null, 
/**
 * When it is ready after its wished-for month: "Ready in February; ₹3,000 a month makes January".
 */
late: string | null, 
/**
 * The line under it (S3-R30): "₹2,000 a month · ready in February", `late`, "Paused this month ·
 * ₹2,000 a month from January · ready in March", "Holds all it is for" or "Nothing goes in a
 * month yet".
 */
line: string, status: EnvelopeStatus, this_month_paise: number, moved_this_period_paise: number, 
/**
 * Starts over this many months after it is bought.
 */
repeat_months: number | null, funded_paise: number, };

export type MonthChoice = { value: string, word: string, };

export type Blocked = { 
/**
 * The withdrawal's question.
 */
txn_id: string, 
/**
 * "Your answer to ₹2,000 leaving Kotak on 10 Dec says it wasn't money moved to HDFC; this tap
 * says it was. The bank can't show the move until one of them changes."
 */
text: string, };

export type EnvelopeStatus = "filling" | "paused" | "ready" | "waiting";

export type TakeBackOut = { id: string, goal_id: string, 
/**
 * The envelope's name.
 */
name: string, reason: TakeBackReason, amount_paise: number, to_spending: boolean, moved_on: string | null, 
/**
 * "Move ₹2,000 from Kotak to HDFC" while it waits; "Moved ₹2,000 from Kotak to HDFC on 5 Oct".
 */
text: string, 
/**
 * Moved, but a Kotak debit answered as something else keeps the bank from showing it (S3-R29):
 * the answer and the tap disagree. Set by the loader, which decides it as the links are.
 */
blocked: Blocked | null, can_move: boolean, };

export type WantAction = { "action": "reorder", goal_ids: Array<string>, } | { "action": "monthly", goal_id: string, monthly_paise: number | null, } | { "action": "pause", goal_id: string, } | { "action": "resume", goal_id: string, } | { "action": "take_back", goal_id: string, amount_paise: number, to_spending: boolean, expect_saved_paise: number, } | { "action": "cancel_take_back", take_back_id: string, } | { "action": "bought", goal_id: string, price_paise: number, paid_from: PaidFrom, } | { "action": "moved_back", take_back_id: string, };

export type PaidFrom = { "from": "spending" } | { "from": "reserve", txn_id: string, } | { "from": "card", card_id: string, };

export type TakeBackPreview = { goal_id: string, name: string, amount_paise: number, 
/**
 * What it holds now (M8).
 */
saved_now_paise: number, saved_after_paise: number, ready_before: string | null, ready_after: string | null, 
/**
 * "Take ₹2,000 from Shoes? Shoes is ready in January, not December."
 */
text: string, from_account: string, to_account: string, funded_paise: number, };

export type WantsDone = { 
/**
 * "Move ₹2,000 from Kotak to HDFC, then say you moved it".
 */
say: string, allowance_paise: number, dates_paise: number, 
/**
 * What the envelopes take this month.
 */
envelopes_paise: number, 
/**
 * Wants paid as fixed payments.
 */
wants_listed_paise: number, 
/**
 * Taken back out of envelopes and moved to the spending account this pay period.
 */
back_paise: number, 
/**
 * The budget's personal money, the same figure (M15).
 */
personal: Figure, envelopes: Array<EnvelopeOut>, take_backs: Array<TakeBackOut>, 
/**
 * The 12 money months after this one, as "Can I afford it?" takes them for `when`.
 */
months: Array<MonthChoice>, };

export type AffordBody = { amount_paise: number | null, 
/**
 * The price as typed ("30,000"), when `amount_paise` is not given.
 */
amount: string | null, pay: Pay, 
/**
 * An EMI's processing fee as typed ("199.50"), standing in for `pay.fee_paise`.
 */
fee: string | null, 
/**
 * "now" (the default) or the money month "YYYY-MM".
 */
when: string | null, envelope_id: string | null, };

export type AffordApply = { ask: AffordBody, 
/**
 * The steps as shown: they must be what the answer is now.
 */
steps: Array<AffordStep>, 
/**
 * FitsLater with no envelope named: the new envelope's name.
 */
name: string | null, };

export type AffordAsk = { price_paise: number, when: When, envelope_id: string | null, pay: Pay, };

export type When = "now" | { "month": number };

export type Pay = { "mode": "now" } | { "mode": "emi", 
/**
 * 1..=24.
 */
months: number, 
/**
 * Yearly interest, 0..=6000; 0 for a "no-cost" EMI.
 */
rate_bps: number, 
/**
 * Processing fee (GST is added on top).
 */
fee_paise: number, };

export type AffordAnswer = { verdict: Verdict, headline: string, 
/**
 * A second sentence: what it costs, or what it would take (F-I7: never in a how line).
 */
say: string, how: How, steps: Array<AffordStep>, 
/**
 * FitsLater: the payday the last month's money arrives.
 */
month: string | null, 
/**
 * FitsLater: what to put aside a month; NotWithin12: what 12 months would take; EMI: the EMI.
 */
monthly_paise: number, new_envelope: NewEnvelope | null, emi: EmiOut | null, };

export type Verdict = "fits_now" | "fits_if" | "fits_later" | "not_within_12" | "emi_fits" | "emi_risky" | "emi_too_much";

export type AffordStep = { kind: StepKind, goal_id: string, name: string, paise: number, 
/**
 * "Want B is ready in May, not March." / "Want B is ready a month later" / "pause Want B in
 * January".
 */
effect: string, };

export type StepKind = "pause" | "take_back";

export type NewEnvelope = { goal_id: string | null, name: string | null, target_paise: number, monthly_paise: number, by: string, };

export type EmiOut = { monthly_paise: number, months: number, fees_paise: number, total_paise: number, extra_paise: number, until: string, 
/**
 * "Estimated instalments of ₹2,611 a month on your card until June".
 */
kept_text: string, assessment: string, warnings: Array<string>, };

export type Spending = { 
/**
 * False for incomplete coverage. `spent_paise` still includes known activity.
 */
tracked: boolean, spent_paise: number, 
/**
 * Allowance assumed used before tracking started, at an even pace.
 */
before_tracking_paise: number, allowance_paise: number, 
/**
 * Personal left plus Dates left, each counted from zero.
 */
left_paise: number, overspend_paise: number, 
/**
 * The allowance less your share of Dates and want goals (skipped needs added back).
 */
personal_allowance_paise: number, personal_left_paise: number, 
/**
 * The Dates part, when you share Dates.
 */
dates: DatesSpending | null, 
/**
 * Fixed payments seen paid this period.
 */
paid_commitments: Array<string>, 
/**
 * Spread payments and what has paid them so far.
 */
spread_paid: Array<SpreadPaid>, };

export type SpreadPaid = { commitment_id: string, paid_paise: number, };

export type DatesSpending = { allowance_paise: number, spent_paise: number, left_paise: number, };

export type CashOut = { free_before_top_up: number, alloc_remaining: number, alloc_to_move: number, alloc_unfunded: number, 
/**
 * S5-R1: what reserve withdrawals answered "Just spending" took this pay period. It is part
 * of `alloc_remaining` (the savings move puts it back), never of the allocation.
 */
myself_back: number, free: number, for_dates: number, };

export type InHand = { in_hand_paise: number, 
/**
 * Safe to spend.
 */
free_paise: number, 
/**
 * How far what is held is beyond what is in hand (0 unless the account is short).
 */
short_paise: number, 
/**
 * Largest first; a fixed payment fully paid is not held.
 */
held: Array<HeldPart>, };

export type HeldPart = { kind: HeldKind, 
/**
 * The fixed payment's name; for the other kinds the page words it.
 */
label: string, paise: number, ref_id: string | null, };

export type HeldKind = "fixed" | "cards" | "tapped" | "early_pay" | "goals" | "savings" | "money_in" | "reserve_bills" | "dates" | "allowance";

export type FixedOut = { commitment_id: string, label: string, 
/**
 * The commitment's category (`office_travel`, `donation`...): the Today boxes read it.
 */
category: string, 
/**
 * The commitment's bucket as stored: `needs`, `savings`, `wants` or `dates`.
 */
bucket: string, 
/**
 * Paid in bits through the month by debits of its category (`commitments.spread`).
 */
spread: boolean, 
/**
 * What falls due this pay period, every due date in it.
 */
amount_paise: number, 
/**
 * What has paid it: a spread one's debits so far, or a due date the reserve paid.
 */
paid_paise: number, 
/**
 * Still held in the spending account for it (part of "Fixed payments" in Safe to spend).
 */
left_paise: number, 
/**
 * A due date in this period has passed (it is no longer held), whether or not the bank has
 * shown it leaving: not a spread one.
 */
day_passed: boolean, };

export type AccountEarmarks = { account_id: string, name: string, role: Role, balance_paise: number, 
/**
 * When the balance was last true (R17).
 */
balance_as_of: string | null, 
/**
 * Where that balance came from: `bank_text`, `statement`, `typed`, else an estimate (S5-R11).
 */
balance_source: string | null, earmarks: Array<Earmark>, 
/**
 * What the earmarks promise: each one above zero, added up.
 */
promised_paise: number, 
/**
 * Balance less every earmark; below zero it is the gap.
 */
free: Figure, gap: Gap | null, bank_check: BankCheck | null, };

export type Earmark = { kind: EarmarkKind, label: string, paise: number, 
/**
 * The goal or commitment it is for.
 */
ref_id: string | null, };

export type EarmarkKind = "need_goal" | "envelope" | "to_move_back" | "treat_jar" | "bill_set_aside" | "fixed_payments" | "card_money" | "card_money_to_move" | "tapped_not_seen" | "early_pay" | "savings_to_move" | "reserve_bills" | "dates" | "left_to_spend" | "locked";

export type Gap = { paise: number, 
/**
 * Newest first.
 */
causes: Array<GapCause>, 
/**
 * "₹31,870 on 9 Dec took ₹6,839 of goal money".
 */
text: string, 
/**
 * What of it appeared since the question window began with no withdrawal to show for it
 * (S2-R50, S3-R2): not money from before; a balance to check or a statement to import.
 */
recent_paise?: number, };

export type GapCause = { txn_id: string, on: string, amount_paise: number, 
/**
 * How much of the promised money it took.
 */
took_paise: number, 
/**
 * Money tapped as moved here that the bank has not shown yet (S2-R47): `txn_id` is the tap.
 */
tapped?: boolean, 
/**
 * What of `took_paise` is your own money paid from this account: a withdrawal answered "Just
 * spending" that free money did not cover (S5-R1). The savings move of its pay period puts
 * it back.
 */
myself_paise?: number, 
/**
 * `myself_paise` is from a pay period that ended without it moving back (M-9): it is no
 * longer on its way back with this month's move, and need goals are dipped for it first.
 */
not_moved_back?: boolean, };

export type BankCheck = { at: string, expected_paise: number, bank_paise: number, diff_paise: number, };

export type Role = "spending" | "reserve" | "other";

export type CardEvidence = { transaction_count: number, purchases_paise: number, refunds_paise: number, outstanding_paise: number | null, unbilled_paise: number | null, credits_paise: number | null, principal_paise: number, installment_paise: number, projected_due: boolean, recent_paise?: number, };

export type CardOut = { card_id: string, name: string, due_now_paise: number, due_date: string | null, next_bill_est_paise: number, next_due_date: string | null, pay_from_account_id: string | null, 
/**
 * Already moved for the bill due / the next bill (never past the bill).
 */
due_covered_paise: number, next_covered_paise: number, 
/**
 * Still to move to the account that pays it.
 */
to_move_paise: number, evidence?: CardEvidence, spent_this_period_paise: number | null, last_updated: string | null, 
/**
 * The bill due now, split into its EMI part (held) and card spending (to move), S6-R1. `None`
 * without the card's statement and due days.
 */
bill_split: BillSplit | null, };

export type BillSplit = { total_due_paise: number, 
/**
 * The EMI instalments on it held in the pay-from account since payday.
 */
emi_paise: number, 
/**
 * The EMI instalments on it in a paused month: savings in the pay-from account pays them.
 */
emi_from_savings_paise: number, 
/**
 * The wants, needs and envelopes the card paid on it, held in the pay-from account.
 */
payments_held_paise: number, 
/**
 * Everything else: spent out of wants already, to move to the pay-from account.
 */
card_spending_paise: number, 
/**
 * Already moved for this bill.
 */
already_moved_paise: number, 
/**
 * Card spending still to move before the due date, never below nothing. The card's move asks
 * exactly this for the bill due now ([`CardFigures::to_move_due`]).
 */
to_move_paise: number, due_date: string, };

export type QuestionOut = { txn_id: string, account_id: string, on: string, merchant: string | null, amount_paise: number, answered_paise: number, 
/**
 * What the account had free just before it, replaying unanswered withdrawals oldest first.
 * For an answered one: what was free before it when its answer was worked out.
 */
free_before_paise: number, 
/**
 * The goal money (or other promised money) it took.
 */
took_goal_money_paise: number, 
/**
 * What its answer took out of goals and set-asides (worked out by `plan()`, S2-R13).
 */
draws: Array<DrawOut>, 
/**
 * For a reserve's "money that went before" question: its answers so far.
 */
before_answers: Array<BeforeAnswerOut>, };

export type DatesPot = { budget_paise: number, partner_paise: number, your_budget_paise: number, spent_paise: number, planned_paise: number, left_paise: number, };

export type Step = { 
/**
 * `save` | `invest` | `needs` | `wants` | `dates` | `cards` | `spend`
 */
key: string, title: string, amount_paise: number, 
/**
 * `done` (it has happened), `todo` (still to do, not late), `late` (its day has passed and the
 * bank has not shown it), `ok` (a pot with money left), `over` (a pot spent past its budget).
 */
status: string, detail: string, };

export type Upcoming = { date: string, label: string, amount_paise: number, kind: string, };

export type BillKind = "monthly" | "yearly" | "periodic" | "card_bill" | "date";

export type Action = { text: string, 
/**
 * `urgent` | `warn` | `info`
 */
severity: string, ledger: LedgerAction | null, fixed_top_up?: FixedTopUp, };

export type DateTransfer = { reserve: string, spending: string, gap_paise: number, short_paise: number, keep_for_cards_paise: number, net_paise: number, };

export type FixedTopUp = { from: string, to: string, amount_paise: number, payments_paise: number, before: string, };

export type LedgerAction = { 
/**
 * `card_bill` | `allocation` | `take_back` (M6: money taken back out of an envelope, to move
 * from the reserve to the spending account; `key` is the take back)
 */
kind: string, key: string, 
/**
 * How much to move now.
 */
amount_paise: number, from_account_id: string | null, to_account_id: string | null, 
/**
 * The part of the plan that cannot be moved right now (offered as "skip this month").
 */
skippable_paise: number, 
/**
 * When one move covers several ledger keys (a card's bill and its spends since), each one.
 */
parts: Array<LedgerPart>, };

export type LedgerPart = { key: string, amount_paise: number, };

export type Recovery = { owed_paise: number, months: number, per_month_paise: number, };

export type NextPeriod = { label: string, arrives: string, income_paise: number, committed_paise: number, left_paise: number, };

export type Planned = { total_paise: number, items: Array<PlannedItem>, };

export type PlannedItem = { 
/**
 * `date`
 */
kind: string, label: string, amount_paise: number, on: string | null, };

export type SparePlan = { account_name: string, spare_paise: number, steps: Array<SpareStep>, 
/**
 * Left in the reserve as plain savings.
 */
kept_paise: number, };

export type SpareStep = { 
/**
 * `bill` | `goal`
 */
kind: string, 
/**
 * The commitment (a bill) or the goal.
 */
id: string, 
/**
 * For a bill: the due date the money is for.
 */
due_on: string | null, title: string, amount_paise: number, why: string, };

export type Pots = { myself: PotOut, dates: PotOut | null, needs: NeedsOut, savings: SavingsOut, 
/**
 * The boxes under Myself and Dates on Today: read from figures the plan already holds.
 */
segments: SegmentsOut, };

export type PotOut = { left_paise: number, of_paise: number, 
/**
 * `left / days_left`, rounded down; with no days left, all of it (S5-R4).
 */
per_day_paise: number, days_left: number, 
/**
 * What the account holds less than the allowance left (never below 0, S5-R3).
 */
held_back_paise: number, };

export type NeedsOut = { left_paise: number, of_paise: number, 
/**
 * The payments counted above, one by one.
 */
items: Array<NeedsItem>, 
/**
 * Fixed payments paid from the same account but left out of the sums above.
 */
also_paid: Array<AlsoPaid>, };

export type NeedsItem = { label: string, left_paise: number, amount_paise: number, };

export type AlsoPaid = { label: string, kind: string, amount_paise: number, paid: boolean, };

export type SavingsOut = { gap_paise: number, 
/**
 * Taken out of goals and not yet back: those that say when they are back on track, and those
 * with no refill pace (S5-T2).
 */
dipped_paise: number, 
/**
 * The part of `dipped_paise` with no refill pace: no date can be said for it.
 */
no_refill_paise: number, 
/**
 * The first goal dipped with no refill pace, for "give <goal> a date in Goals to set one": a
 * date gives it a monthly amount, which is the pace its draws refill at (T1-c6).
 */
no_refill_goal: string | null, 
/**
 * What of `gap_paise` is this pay period's "Just spending" from the reserve (S5-R1): it goes
 * back to savings with this month's move, so it is not said as short.
 */
back_with_move_paise: number, 
/**
 * What savings are short and not on their way back: `gap + dipped − back_with_move`, never
 * below 0. The month line says this figure; `short + back_with_move = gap + dipped`.
 */
short_paise: number, 
/**
 * The latest date of the goals that have one.
 */
back_on_track_by: string | null, 
/**
 * This month up to the month before `back_on_track_by`.
 */
refill: Array<RefillMonth>, 
/**
 * The reserve.
 */
account_id: string | null, 
/**
 * When the savings the goals don't take close the reserve's gap, if the monthly move is made
 * (the funding forecast, ruling 2026-12-21-funded-money; filled on the final pass).
 */
gap_closed_by: string | null, };

export type RefillMonth = { 
/**
 * `2027-01`.
 */
month: string, paise: number, };

export type SegmentsOut = { goals: GoalsBox | null, 
/**
 * The reserve's balance (Savings).
 */
reserve_balance_paise: number | null, office_travel: FixedBox | null, donation: FixedBox | null, 
/**
 * This period's `travel` spending (never office or date travel), never below 0.
 */
travel_paise: number, 
/**
 * This period's `date_travel` spending: said inside Dates, not in Travel.
 */
date_travel_paise: number, };

export type GoalsBox = { this_month_paise: number, needs_monthly_paise: number, count: number, };

export type FixedBox = { amount_paise: number, paid_paise: number, left_paise: number, };

export type FundingOut = { accounts: Array<AccountFunding>, goals: Array<GoalFunding>, 
/**
 * One per account with money awaiting funding (worked out on the plan's final pass).
 */
recovery: Array<GapRecovery>, 
/**
 * How many pay periods ahead the forecast looks.
 */
horizon_months: number, };

export type Standing = { 
/**
 * Every account's balance, an overdrawn one counting as nothing. The parts add up to it.
 */
have_paise: number, 
/**
 * Above zero only, `Spend` always.
 */
parts: Array<StandingPart>, 
/**
 * Promised beyond what the accounts hold (each account's gap, added up).
 */
short_paise: number, 
/**
 * What that falls on and when it closes, in one or two sentences; empty when nothing is short.
 */
short_text: string, };

export type StandingKind = "spend" | "bills" | "dates" | "savings" | "moving" | "later" | "locked";

export type StandingPart = { kind: StandingKind, paise: number, };

export type AccountFunding = { account_id: string, name: string, balance_paise: number, allocated_paise: number, 
/**
 * Never more than the balance (nor below zero).
 */
funded_paise: number, 
/**
 * `allocated − funded`.
 */
awaiting_paise: number, 
/**
 * What the balance is below zero. `awaiting + overdrawn` is the account's gap.
 */
overdrawn_paise: number, 
/**
 * Free money: the balance beyond every allocation, never below zero.
 */
available_paise: number, 
/**
 * In the order they are paid.
 */
lines: Array<FundingLine>, };

export type FundingLine = { tier: FundingTier, kind: EarmarkKind, label: string, 
/**
 * The goal or commitment it is for.
 */
ref_id: string | null, allocated_paise: number, funded_paise: number, awaiting_paise: number, };

export type FundingTier = "cards" | "committed" | "emergency" | "planned" | "safety_net" | "other";

export type GoalFunding = { goal_id: string, name: string, 
/**
 * The account its money sits in (none while it holds nothing).
 */
account_id: string | null, tier: FundingTier, target_paise: number, allocated_paise: number, funded_paise: number, awaiting_paise: number, 
/**
 * Funded money usable without a named withdrawal (none for a protected goal).
 */
available_paise: number, protected: boolean, forecast: GoalForecast, };

export type GoalForecast = { outlook: GoalOutlook, 
/**
 * The first of the money month whose move makes it fully funded.
 */
funded_by: string | null, 
/**
 * The date it is meant to be ready by (moved later by its draws).
 */
deadline: string | null, 
/**
 * This month's share is below its monthly pace (`GoalStatus::Behind`): not the same as
 * missing its date.
 */
behind_this_month: boolean, 
/**
 * Plainly, one sentence.
 */
text: string, };

export type GoalOutlook = "done" | "on_time" | "late" | "open" | "unknown";

export type GapRecovery = { account_id: string, name: string, balance_paise: number, 
/**
 * What it promises: cards, bills and goals.
 */
allocated_paise: number, awaiting_paise: number, overdrawn_paise: number, 
/**
 * The first of the money month whose move closes it from monthly savings; none when savings
 * don't go to this account or it is not closed within the forecast.
 */
from_savings_by: string | null, 
/**
 * Moving this much in from elsewhere closes it now (only money you really have).
 */
transfer_paise: number, 
/**
 * Lowering these goals' saved money closes the part awaiting (their funded money stays).
 */
reduce: Array<GapReduce>, 
/**
 * Goals whose projected month differs between the three ways, in plan order.
 */
impact: Array<GapImpact>, text: string, };

export type GapImpact = { goal_id: string, name: string, 
/**
 * Closing it from monthly savings (nothing done).
 */
as_is: string | null, 
/**
 * Moving the whole gap in now.
 */
after_transfer: string | null, 
/**
 * Lowering the goals in `reduce` now.
 */
after_reduce: string | null, };

export type GapReduce = { goal_id: string, name: string, paise: number, };

export type AccountOut = { kind: string, institution: string | null, last_4_digits: string | null, 
/**
 * The words its texts call it by when they print no digits ("RWallet, IRCTC eWallet").
 */
text_names: string | null, 
/**
 * The category its debits take when nothing else names one (a wallet's fares).
 */
default_category: string | null, 
/**
 * How many amount-only moves count on top of the real figure.
 */
moves_since: number, account_id: string, name: string, role: Role, balance_paise: number, 
/**
 * When the balance was last true (R17).
 */
balance_as_of: string | null, 
/**
 * Where that balance came from: `bank_text`, `statement`, `typed`, else an estimate (S5-R11).
 */
balance_source: string | null, earmarks: Array<Earmark>, 
/**
 * What the earmarks promise: each one above zero, added up.
 */
promised_paise: number, 
/**
 * Balance less every earmark; below zero it is the gap.
 */
free: Figure, gap: Gap | null, bank_check: BankCheck | null, };

export type QuestionView = { account_name: string, 
/**
 * What is still to answer of it: the amount less what is answered (never below zero).
 */
due_paise: number, 
/**
 * "₹2,380 left Kotak on 8 Dec. What was it?"
 */
text: string, 
/**
 * The answer so far (empty when unanswered).
 */
parts: Array<AnswerPart>, 
/**
 * An answer is stored but no longer fits (after an undo, S3-R19 Minor A): the question is open
 * again, with the earlier parts to start from.
 */
reopened: boolean, 
/**
 * The bank row's category ("dates" once it was filed as Dates, O-4); empty for money from before.
 */
category: string, 
/**
 * "What was it?" ready to show (`rules::money::picker`): each pot with its words, how it is
 * finished, what it names and the exact answer it writes (for what is still due).
 */
picker: Array<PotChoice>, 
/**
 * The pot to start on: Split for a reopened answer, else the payee's guess (S5-R9).
 */
guess: PickerPot, 
/**
 * The answer so far as split rows, to pre-fill the split.
 */
start: Array<SplitPart>, 
/**
 * The answer so far in words, part by part ("From savings", "Bought Want A").
 */
said: Array<SaidPart>, txn_id: string, account_id: string, on: string, merchant: string | null, amount_paise: number, answered_paise: number, 
/**
 * What the account had free just before it, replaying unanswered withdrawals oldest first.
 * For an answered one: what was free before it when its answer was worked out.
 */
free_before_paise: number, 
/**
 * The goal money (or other promised money) it took.
 */
took_goal_money_paise: number, 
/**
 * What its answer took out of goals and set-asides (worked out by `plan()`, S2-R13).
 */
draws: Array<DrawOut>, 
/**
 * For a reserve's "money that went before" question: its answers so far.
 */
before_answers: Array<BeforeAnswerOut>, };

export type PickerPot = "savings" | "myself" | "date" | "goal" | "bill" | "saved" | "split";

export type PickFinish = "none" | "list" | "chips" | "split";

export type AnswerWrite = { txn_id: string, parts: Array<AnswerPart>, 
/**
 * "A date": spent from savings and the row filed under Dates. Sent only when true.
 */
dates?: boolean, };

export type FileWrite = { txn_id: string, category: string, };

export type EnvelopeWrite = { goal_id: string, price_paise: number, paid_from: PaidFrom, };

export type GoalWrite = { goal_id: string, };

export type PickWrite = { "route": "answer", "body": AnswerWrite } | { "route": "update", "body": FileWrite } | { "route": "envelope", "body": EnvelopeWrite } | { "route": "goal", "body": GoalWrite };

export type PickOption = { 
/**
 * `want:<id>`, `need:<id>`, `need:` (Not one in particular), `bill:<id>`, `invested`, `moved`,
 * `investments`, `transfer`: what a split row's pick is kept as.
 */
value: string, label: string, write: PickWrite, };

export type PotChoice = { pot: PickerPot, label: string, finish: PickFinish, options: Array<PickOption>, 
/**
 * What the pot writes with nothing picked: one tap on a `none` pot; Just spending on a bank
 * row (the chip's category replaces `category`); Saved or invested left on no way in the
 * split. None when something must be picked first, and for Split.
 */
write: PickWrite | null, 
/**
 * May be one part of a split (a date is one whole answer, and Split is the split).
 */
in_split: boolean, };

export type SplitPart = { pot: PickerPot, pick: string, amount_paise: number, };

export type SaidPart = { words: string, amount_paise: number, };

export type AnswerKind = "want" | "want_from_savings" | "need" | "invested" | "moved_to_spending" | "myself";

export type AnswerPart = { kind: AnswerKind, amount_paise: number, 
/**
 * The want goal (a `want`) or need goal (a `need`) it was for.
 */
goal_id: string | null, 
/**
 * The bill it was (a `need`).
 */
commitment_id: string | null, };

export type AnswerPartIn = { kind: AnswerKind, amount?: string, amount_paise?: number, goal_id?: string | null, commitment_id?: string | null, };

export type SplitTally = { due_paise: number, placed_paise: number, left_paise: number, problem: string | null, };

export type DrawOut = { goal_id: string | null, commitment_id: string | null, due_on: string | null, amount_paise: number, 
/**
 * The goal refills at this a month (0 for a set-aside).
 */
refill_monthly_paise: number, };

export type BeforeAnswerOut = { 
/**
 * It explains only money that left before this day.
 */
window_start: string, parts: Array<AnswerPart>, 
/**
 * What of it counts: never more than went before `window_start` and is not otherwise
 * explained; 0 for one that no longer holds (its goal deleted), which then asks again.
 */
applied_paise: number, draws: Array<DrawOut>, };

export type MoneyInOut = { 
/**
 * What the answer names: the credit's txn id, or `gap:<account>`.
 */
id: string, account_id: string, on: string, amount_paise: number, 
/**
 * "₹31,000 came into HDFC on 18 Dec. What was it?"
 */
text: string, };

export type MoneyInAnswer = "save" | "spend";

export type MoneyInBody = { 
/**
 * The question's id: the credit's txn id, or `gap:<account>`.
 */
id: string, answer: MoneyInAnswer, };

export type CardChoice = { card_id: string, name: string, last_4_digits: string | null, 
/**
 * What there was to pay on it when the money left.
 */
to_pay_paise: number, };

export type CardPaymentOut = { txn_id: string, on: string, amount_paise: number, 
/**
 * "₹4,997 went to CRED Club on 24 Dec. Which card was it for?"
 */
text: string, 
/**
 * Every card, the closest bill first: the first is the one suggested.
 */
cards: Array<CardChoice>, };

export type CardPaymentBody = { txn_id: string, 
/**
 * `null`: not one of my cards.
 */
card_id: string | null, };

export type CardPaymentRef = { txn_id: string, };

export type TakenOff = { txn_id: string, on: string, amount_paise: number, 
/**
 * The account it left, when the person said it was for this card (they can undo that); `null`
 * when the card's own bank reported it.
 */
paid_from: string | null, };

export type Groceries = { outstanding_paise: number, advanced_paise: number, restored_paise: number, personal: Array<string>, advances: Array<string>, repayments: Array<string>, candidates: Array<string>, unmatched: Array<string>, };

export type GroceryChoice = { txn_id: string, amount_paise: number, choice: string, };

export type RolloverOffer = { month: string, prior_left_paise: number, backed_paise: number, kept_paise: number | null, saved_paise: number | null, };

export type RolloverChoice = { expected: RolloverOffer, 
/**
 * "keep", "save", "half" or rupees to keep.
 */
keep: string, };

export type CalendarTarget = { month: string, own_income_paise: number, lifestyle_paise: number, dates_own_paise: number, partner_expected_paise: number, dates_deposit_paise: number, dates_target_paise: number, needs_paise: number, investments_paise: number, card_emi_paise: number, treat_paise: number, personal_paise: number, personal_gap_paise: number, savings_goals_paise: number, remaining_paise: number, goals: Array<GoalPlan>, };

export type Funding = { month: string, amount_paise: number, state: string, available_paise: number, can_front: boolean, };

export type Decision = { expected: Funding, decision: string, };

export type MoveRow = { move_id: string, 
/**
 * `card_bill` | `allocation`
 */
kind: string, key: string, amount_paise: number, 
/**
 * `moved` | `already_covered` | `skipped`
 */
mode: string, from_account_id: string | null, to_account_id: string | null, created_at: string, 
/**
 * `tap` ("I moved") | `bank` (made from a credit seen in the reserve)
 */
source: string, 
/**
 * The reserve's credit that shows this move happened.
 */
to_txn_id: string | null, 
/**
 * What of an "I moved" tap the bank has not shown yet ("tapped, not seen yet", S2-R20): the
 * whole tap until a bank row shows it; 0 for anything else.
 */
unseen_paise: number, 
/**
 * What of an "I moved" tap the bank has shown (0 for anything else): what "I moved less"
 * shrinks it to (S2-R50).
 */
seen_paise: number, 
/**
 * The person's own "I moved", "already there" or "skipped" for a card bill or the month's
 * move: `POST /api/moves/undo` takes it back. A move joy made from the bank's rows, or a take
 * back (its envelope has its own cancel), is not undone from the list.
 */
can_undo: boolean, };

export type AccountUnseen = { account_id: string, unseen_paise: number, };

export type UnseenOut = { accounts: Array<AccountUnseen>, };

export type AutoPosting = { occurs_on: string, label: string, account_name: string, 
/**
 * Signed: + money in, - money out.
 */
amount_paise: number, };

export type AutoPostingsOut = { enabled: boolean, items: Array<AutoPosting>, };

export type MoveId = { move_id: string, status: boolean, };

export type RecordMove = { date_offset?: boolean, 
/**
 * `card_bill` | `allocation`
 */
kind: string, 
/**
 * card_bill: `<card_id>:<bill due date>`; allocation: the pay period's start date
 */
key: string, amount_paise: number, 
/**
 * `moved` (balances are adjusted) | `already_covered` | `skipped`
 */
mode: string, from_account_id?: string, to_account_id?: string, 
/**
 * The old app's own key: sending it again answers with the first move.
 */
idempotency_key?: string, };

export type Transfer = { txn_id: string, occurred_on: string, account_name: string, amount_paise: number, 
/**
 * `savings` | `card` | `mixed` | `none` (not counted as a transfer)
 */
purpose: string, savings_paise: number, card_paise: number, 
/**
 * An "I moved" tap is linked to it (rather than joy splitting it).
 */
tapped: boolean, 
/**
 * The person said what it was for (`POST /api/moves/purpose`); the card stops asking.
 */
confirmed: boolean, };

export type GoalsOut = { goals: Array<GoalOut>, 
/**
 * The reserve's earmarks (what it holds for the goals kept there); none without a reserve.
 */
reserve: AccountEarmarks | null, 
/**
 * How each account's gap can close (none when every promise is backed).
 */
recovery: Array<GapRecovery>, summary: GoalsSummary, };

export type GoalsSummary = { 
/**
 * Emergency cover: backed emergency assets in months of essential expenses, in
 * tenths (42 = 4.2 months). None without a monthly cost.
 */
months_covered_tenths: number | null, 
/**
 * What the active goals count as saved (allocated), and their targets.
 */
saved_paise: number, 
/**
 * Of `saved_paise`, what is backed by cash once cards and bills are paid first.
 */
funded_paise: number, target_paise: number, active: number, 
/**
 * Goal ids in the order they fill: needs by priority, then wants.
 */
fill_order: Array<string>, };

export type GoalOut = { 
/**
 * emergency | custom
 */
kind: string, target_date: string | null, priority: number, 
/**
 * Comes round again every this many months once bought (a perfume every 4); none = once.
 */
repeat_months: number | null, 
/**
 * move: its money goes to the reserve with the payday move; keep: it stays in the spending
 * account, set aside there.
 */
hold: string, 
/**
 * It can be skipped (or put back) this pay period: its money has not gone to the reserve yet.
 */
can_skip: boolean, 
/**
 * A need that is part of the safety net: the treat line waits for it (Stage 4).
 */
safety_net: boolean, 
/**
 * Allocated, funded and awaiting, and when it is projected fully funded (ruling
 * 2026-12-21-funded-money).
 */
funding: GoalFunding, id: string, name: string, bucket: GoalBucket, target_paise: number, 
/**
 * Contributions less draws.
 */
saved_paise: number, 
/**
 * What this month's move puts towards it: from savings for a need, from the spending
 * allowance for a want.
 */
this_month_paise: number, 
/**
 * What it needs each month from now to make its (effective) date.
 */
needs_monthly_paise: number, months_left: number, status: GoalStatus, 
/**
 * Fully saved and something to buy: take it out of the reserve and buy it.
 */
ready: boolean, 
/**
 * For a goal projected to miss its date: the month it is projected fully funded (the funding
 * forecast fills it on the plan's final pass).
 */
reached_by: string | null, 
/**
 * For a goal that's behind or drawn on: what to do about it, plainly.
 */
fixes: Array<string>, 
/**
 * Skipped this month. Needs stay in savings and wants return to the allowance.
 */
skipped_paise: number, 
/**
 * Its money stays in the spending account (set aside there) instead of moving to the reserve.
 */
keep: boolean, 
/**
 * The account it is kept in.
 */
account_id: string | null, 
/**
 * Taken out by answered withdrawals: never more than the goal held.
 */
drawn_paise: number, 
/**
 * What withdrawals asked of this goal beyond what it held (for the plan's dip order).
 */
untaken_paise: number, 
/**
 * The date it is planned to be reached: its own date, moved later by its draws' refill months.
 */
ready_by: string | null, 
/**
 * After a draw: the first of the month it is whole again at its refill pace, while that is
 * still ahead.
 */
back_on_track_by: string | null, protected: boolean, emergency: boolean, refill_left_paise: number, };

export type GoalId = { goal_id: string, status: boolean, };

export type GoalPayload = { 
/**
 * Required for update.
 */
goal_id?: string, name: string, 
/**
 * emergency | custom (default)
 */
kind?: string, 
/**
 * The target as typed in rupees (read by `validate::paise_from_text`), or the old integer
 * paise in `target_paise`: one of them.
 */
target?: string, target_paise?: number, target_date?: string, priority?: number, account_id?: string, 
/**
 * needs (default; from savings by priority) | wants (a monthly amount from spending)
 */
bucket?: string, 
/**
 * Comes round again every this many months once bought (1-24); none = once.
 */
repeat_months?: number, 
/**
 * move (default): to the reserve with the payday move | keep: stays in the spending account.
 */
hold?: string, 
/**
 * A want's set monthly amount, 0 up to its target (F-I8); none follows its date. Needs have none.
 */
monthly_paise?: number, 
/**
 * A need that is part of the safety net (F-I15); a want can't be. None leaves it as it is.
 */
safety_net?: boolean, };

export type ArchivedGoal = { goal_id: string, name: string, target_paise: number, saved_paise: number, };

export type CommitmentOut = { commitment_id: string, label: string, amount_paise: number, day_of_month: number, account_id: string | null, category: string, 
/**
 * needs | savings | wants
 */
bucket: string, 
/**
 * monthly | yearly
 */
frequency: string, 
/**
 * 1-12, for a yearly bill.
 */
due_month: number | null, 
/**
 * 1 for a plain monthly bill; 2-11 for one due every that many months.
 */
every_months: number, 
/**
 * `2026-12`: the first month a bill every few months is due.
 */
first_month: string | null, 
/**
 * `2026-12`: the month it was first due, while it is put off.
 */
waiting_from: string | null, to_account_id: string | null, active: boolean, start_month: string | null, end_month: string | null, 
/**
 * Paid in small bits through the month by the spending account's debits of its category.
 */
spread: boolean, 
/**
 * The card that pays it (S6-R1): its money is the card's pay-from account's (`account_id`).
 */
card_id: string | null, 
/**
 * `2027-01`: paused up to and including that month.
 */
paused_until: string | null, 
/**
 * A card's EMI, the same record as on the card's page: one entry, counted once.
 */
emi: boolean, };

export type IncomeOut = { income_id: string, label: string, amount_paise: number, day_of_month: number, account_id: string | null, };

export type PlanSettings = { 
/**
 * Never post expected income to cash. Omitted by older clients.
 */
verified_income_only?: boolean, 
/**
 * Every budget runs from the 1st to the month's end, as Dates does, instead of payday to payday.
 * Left out of a save, it stays.
 */
calendar_months?: boolean, 
/**
 * Monthly spending allowance as an amount. Set this or `spending_bps`, not both.
 */
spending_paise: number | null, 
/**
 * As a share of income in basis points (2500 = 25%). Neither set: the default share.
 */
spending_bps: number | null, 
/**
 * Day of the month the savings and needs money should have reached the reserve.
 */
allocation_day: number, 
/**
 * Savings in the reserve that card bills must not eat. `null` = no floor.
 */
savings_floor_paise: number | null, 
/**
 * Pay periods over which an overspend is paid back.
 */
recovery_months: number, 
/**
 * 0 = Sunday .. 6 = Saturday. Left out of a save: Monday.
 */
week_start: number, 
/**
 * Post salary and fixed payments to balances on their dates.
 */
auto_post: boolean, 
/**
 * Money left a week at or above this is "green". Left out of a save, the stored value stays;
 * 0 puts the default back.
 */
green_per_week_paise?: number | null, 
/**
 * Pay arriving on or after this day is next month's money. Left out of a save, the stored
 * value stays; 0 puts the default back.
 */
pays_next_month_from_day?: number | null, 
/**
 * Names on the holder's own accounts, one per line (or comma-separated): money to or from them
 * is a transfer. Left out of a save, the stored value stays.
 */
holder_names?: string | null, };

export type IdOut = { id: string, status: boolean, };

export type PutOffOut = { 
/**
 * `2027-01`: the month it now falls due.
 */
first_month: string, 
/**
 * `2026-12`: the month it was first due, while it is put off. None after the last undo.
 */
waiting_from: string | null, };

export type CommitmentPayload = { 
/**
 * Required for update, ignored for create.
 */
commitment_id?: string, label: string, 
/**
 * The amount as typed in rupees (read by `validate::paise_from_text`), or the old integer
 * paise in `amount_paise`: one of them.
 */
amount?: string, amount_paise?: number, day_of_month: number, account_id?: string, category?: string, 
/**
 * Defaults from the category when left out.
 */
bucket?: string, frequency?: string, due_month?: number, 
/**
 * 1-11, with a monthly frequency: due every that many months. Left out on update, the stored
 * value stays.
 */
every_months?: number, 
/**
 * `2026-12`: required with every_months above 1 (on update, the stored one stays).
 */
first_month?: string, to_account_id?: string, active?: boolean, start_month?: string, end_month?: string, 
/**
 * Paid in small bits through the month. Monthly payments only. Left out on update, the stored
 * value stays.
 */
spread?: boolean, 
/**
 * Paid by this card (S6-R1); its money is then the card's pay-from account's, whatever
 * `account_id` says. Left out on update, the stored value stays; empty clears it.
 */
card_id?: string, 
/**
 * `2027-01`: paused up to and including that month. Left out on update, the stored value
 * stays; empty clears it.
 */
paused_until?: string, };

export type IncomePayload = { 
/**
 * Required for update, ignored for create.
 */
income_id?: string, label: string, 
/**
 * The amount as typed in rupees, or the old integer paise in `amount_paise`: one of them.
 */
amount?: string, amount_paise?: number, day_of_month: number, account_id?: string, };

export type SettingsBody = { spending?: string, savings_floor?: string, green_per_week?: string, 
/**
 * Never post expected income to cash. Omitted by older clients.
 */
verified_income_only?: boolean, 
/**
 * Every budget runs from the 1st to the month's end, as Dates does, instead of payday to payday.
 * Left out of a save, it stays.
 */
calendar_months?: boolean, 
/**
 * Monthly spending allowance as an amount. Set this or `spending_bps`, not both.
 */
spending_paise: number | null, 
/**
 * As a share of income in basis points (2500 = 25%). Neither set: the default share.
 */
spending_bps: number | null, 
/**
 * Day of the month the savings and needs money should have reached the reserve.
 */
allocation_day: number, 
/**
 * Savings in the reserve that card bills must not eat. `null` = no floor.
 */
savings_floor_paise: number | null, 
/**
 * Pay periods over which an overspend is paid back.
 */
recovery_months: number, 
/**
 * 0 = Sunday .. 6 = Saturday. Left out of a save: Monday.
 */
week_start: number, 
/**
 * Post salary and fixed payments to balances on their dates.
 */
auto_post: boolean, 
/**
 * Money left a week at or above this is "green". Left out of a save, the stored value stays;
 * 0 puts the default back.
 */
green_per_week_paise?: number | null, 
/**
 * Pay arriving on or after this day is next month's money. Left out of a save, the stored
 * value stays; 0 puts the default back.
 */
pays_next_month_from_day?: number | null, 
/**
 * Names on the holder's own accounts, one per line (or comma-separated): money to or from them
 * is a transfer. Left out of a save, the stored value stays.
 */
holder_names?: string | null, };

export type SurplusOut = { reserve: SparePlan, };

export type CardId = { card_id: string, status: boolean, };

export type CardPayload = { 
/**
 * Required for update.
 */
card_id?: string, card_name: string, card_bank: string, card_primary_color: [number, number, number], card_secondary_color: [number, number, number], last_4_digits?: string, statement_day?: number, due_day?: number, credit_limit_paise?: number, credit_limit?: string, pay_from_account_id?: string, };

export type PendingPayload = { card_id: string, label: string, amount_paise?: number, amount?: string, };

export type CardList = { cards: Array<CardListItem>, 
/**
 * What is due across every card: each card's latest outstanding added up.
 */
total_due_paise: number, };

export type CardArt = { name: string, width: number, height: number, moment: number, turn: number, still: string, pack: string, };

export type CardListItem = { card_id: string, card_name: string, card_bank: string, card_primary_color: number, card_secondary_color: number, last_total_due_paise: number, last_delta_paise: number, last_4_digits: string | null, 
/**
 * So the list can show the limit used without a read per card.
 */
credit_limit_paise: number | null, 
/**
 * Its 3D pictures, when some were made.
 */
art: CardArt | null, };

export type CardDetail = { card_id: string, card_name: string, card_bank: string, card_primary_color: [number, number, number], card_secondary_color: [number, number, number], last_4_digits: string | null, last_total_due_paise: number, last_delta_paise: number, statement_day: number | null, due_day: number | null, credit_limit_paise: number | null, pay_from_account_id: string | null, };

export type SnapshotPayload = { card_id: string, total_due?: string, outstanding?: string, unbilled_spent?: string, unbilled_credit?: string, total_due_paise?: number, outstanding_paise?: number, unbilled_spent_paise?: number, unbilled_credit_paise?: number, 
/**
 * For a card's first snapshot: true (default) = owed before tracking began, not new spending.
 */
starting_balance?: boolean, };

export type SnapshotOut = { snapshot_id: string, 
/**
 * The history entry's id: the snapshot's own (the old app's `card_events` mirror is gone).
 */
transaction_id: string, status: boolean, };

export type CardBreakdownOut = { 
/**
 * The old breakdown's name for the card.
 */
card_name: string, next_statement_date: string | null, loan_not_due_paise: number, 
/**
 * Bank-reported unbilled spent less unbilled credit, when the snapshot has them.
 */
unbilled_net_paise: number | null, 
/**
 * When the snapshot behind these numbers was entered (`…Z`).
 */
snapshot_at: string | null, emis: Array<EmiRow>, pending_charges: Array<PendingRow>, 
/**
 * The stale pending charges, which the estimate leaves out.
 */
stale_pending_paise: number, 
/**
 * Payments since the figures were read, already off what is owed.
 */
payments: Array<TakenOff>, card_id: string, name: string, due_now_paise: number, due_date: string | null, next_bill_est_paise: number, next_due_date: string | null, pay_from_account_id: string | null, 
/**
 * Already moved for the bill due / the next bill (never past the bill).
 */
due_covered_paise: number, next_covered_paise: number, 
/**
 * Still to move to the account that pays it.
 */
to_move_paise: number, evidence?: CardEvidence, spent_this_period_paise: number | null, last_updated: string | null, 
/**
 * The bill due now, split into its EMI part (held) and card spending (to move), S6-R1. `None`
 * without the card's statement and due days.
 */
bill_split: BillSplit | null, };

export type EmiRow = { emi_id: string, label: string, 
/**
 * A finished EMI keeps its monthly amount (so it can be recognised and removed) with 0 months left.
 */
monthly_paise: number, remaining_principal_paise: number, months_left: number, };

export type PendingRow = { charge_id: string, label: string, amount_paise: number, 
/**
 * Older than [`PENDING_DAYS`]: no longer counted in the next bill, still listed so it can be cleared.
 */
stale: boolean, };

export type HistoryOut = { histories: Array<HistoryItem>, };

export type HistoryItem = { transaction_id: string, total_due_input_paise: number, timestamp: string, };

export type Bill = { date: string, label: string, amount_paise: number, kind: BillKind, 
/**
 * Account it's paid from (card bills: the card's pay-from account).
 */
account_id: string | null, 
/**
 * Already covered: for a card bill, what was moved to the reserve for it; for a fixed payment,
 * what answered reserve withdrawals paid toward this due date (S2-R16). A paid due stays listed
 * with `covered_paise == amount_paise`: what is still to pay is `amount_paise - covered_paise`.
 */
covered_paise: number, 
/**
 * The fixed payment this is (None for card bills and dates), so it can be put off.
 */
commitment_id: string | null, };

export type BillsOverview = { 
/**
 * Left to pay in the next 30 days.
 */
due_paise: number, 
/**
 * "3 bills across 2 weeks".
 */
due_note: string, 
/**
 * Left to pay this week (days 0-6).
 */
week_paise: number, 
/**
 * "Rent on 10 Nov and 2 more", "Nothing due this week".
 */
week_note: string, 
/**
 * What the yearly and every-few-months bills come to, and what is set aside for them.
 */
saving_paise: number, saved_paise: number, saving_pct: number, 
/**
 * "2 irregular bills · ₹8,000 set aside".
 */
saving_note: string, weeks: Array<BillWeek>, funds: Array<FundLine>, };

export type SoonState = "unseen" | "overdue" | "today" | "upcoming";

export type Soon = { date: string, label: string, 
/**
 * What is still to pay (a card bill: the whole bill, money moved for it has not paid it).
 */
amount_paise: number, kind: BillKind, state: SoonState, };

export type BillWeek = { 
/**
 * "This week", "Next week", "Week of 29 Nov".
 */
label: string, start: string, left_paise: number, bills: Array<BillLine>, };

export type BillLine = { bill: Bill, 
/**
 * `amount_paise - covered_paise`: what every total on the page adds up.
 */
left_paise: number, 
/**
 * Days from today (0 is today).
 */
days_away: number, 
/**
 * "₹10,000 of ₹24,000 moved" (a card bill), "₹500 of ₹1,000 paid" (a fixed payment), "Paid".
 */
covered_line: string | null, 
/**
 * "Not in December": set when this payment every few months can be put off a month
 * (`POST /api/plan/commitment/put-off` with its `commitment_id`).
 */
put_off: string | null, };

export type FundLine = { fund: SinkingFund, 
/**
 * Saved of its amount, 0-100.
 */
pct: number, };

export type SinkingFund = { label: string, amount_paise: number, due: string, 
/**
 * What its monthly share has put aside by today since it was last paid, plus money put
 * toward this due date ahead of the calendar (never past the bill).
 */
saved_paise: number, };

export type Suggestions = { 
/**
 * Biggest first.
 */
spotted: Array<Recurring>, 
/**
 * How many were said to be "not a subscription" (what restore brings back).
 */
dismissed: number, };

export type Recurring = { 
/**
 * Normalised: what a dismissal and an add name it by.
 */
merchant: string, label: string, every: Every, 
/**
 * The latest amount.
 */
amount_paise: number, 
/**
 * Day of the month it usually comes out.
 */
day: number, 
/**
 * For yearly ones, the month (1-12).
 */
month: number | null, last_on: string, times: number, 
/**
 * The amount before the latest one, when the latest is more than 2% higher.
 */
was_paise: number | null, 
/**
 * "₹649 every month, seen 3 times · went up from ₹599".
 */
note: string, 
/**
 * The category it would be filed under: the latest debit's, or `bills` when that
 * says nothing (so a card's paydown, which matches by category, lines up).
 */
category: string, 
/**
 * Every payment in the chain was on this card and it is monthly: the fixed payment is paid
 * by the card (S6-R1), so the swipes are not counted again as spending.
 */
card_id: string | null, 
/**
 * Why it can't be added with one tap (a yearly card charge, or more than one card or
 * account): add it by hand. None: "Add as fixed payment" is offered.
 */
by_hand: string | null, };

export type Every = "monthly" | "yearly";

export type LinkOut = { url: string, };

export type WeekOut = { this: WeekView, last: WeekView, 
/**
 * Good weeks in a row, ending with the latest good week (this week counts once it is good).
 */
run: number, best_run: number, food: Array<FoodNudge>, 
/**
 * "Eating out ₹2,500 of your ₹4,000 this month", with a cap set.
 */
cap: string | null, 
/**
 * Last week's end-of-week words; `None` when last week was never ticked.
 */
ended: string | null, gym_target: number, healthy_target: number, };

export type WeekView = { start: string, end: string, days: Array<DayView>, gym_days: number, healthy_days: number, spent_paise: number, share_paise: number, 
/**
 * False with no income and no spending account (S4-R14): within means then reads "not
 * tracked" and is not met, so the week can't be good.
 */
money_tracked: boolean, within_means: boolean, met: number, good: boolean, 
/**
 * The week has ended (its verdict can still change until it is frozen, 14 days after it starts).
 */
decided: boolean, };

export type DayView = { day: string, 
/**
 * `None`: not answered.
 */
gym: boolean | null, healthy: boolean | null, 
/**
 * This week or last, and not in the future.
 */
can_change: boolean, 
/**
 * An eating-out debit that day.
 */
eating_out: boolean, };

export type FoodNudge = { day: string, text: string, 
/**
 * Eating-out debits that day.
 */
orders: number, };

export type Practice = { today: string, months: Array<PracticeMonth>, days: Array<PracticeDay>, };

export type HabitOuting = { id: number, day: string, title: string, confirmed: boolean, at_min: number, minutes: number, linked: Array<string>, };

export type HabitHours = { weekdays: number, office: number, start_min: number, end_min: number, commute: number, };

export type HabitSchedule = { preferred: number, at_min: number, minutes: number, minimum: string, };

export type HabitChoice = { day: string, kind: string, destination: string | null, };

export type HabitHistory = { name: string, target: number, paused: boolean, days: Array<string>, };

export type PersonalHabit = { habit_id: string, name: string, target: number, from_dates: boolean, paused: boolean, schedule: HabitSchedule, days: Array<string>, manual: Array<string>, choices: Array<HabitChoice>, previous: HabitHistory | null, due: boolean, conflict: string | null, alternatives: Array<string>, };

export type HabitBoard = { today: string, week: Array<string>, habits: Array<PersonalHabit>, outings: Array<HabitOuting>, hours: HabitHours | null, low_energy: boolean, };

export type HabitAction = { "action": "create", name: string, target: number, from_dates: boolean, schedule?: HabitSchedule, } | { "action": "edit", habit_id: string, name: string, target: number, schedule?: HabitSchedule, } | { "action": "pause", habit_id: string, paused: boolean, } | { "action": "check", habit_id: string, day: string, done: boolean, } | { "action": "link", habit_id: string, history_id: number, day: string, linked: boolean, } | { "action": "choose", habit_id: string, day: string, kind: string, destination: string | null, } | { "action": "hours", hours: HabitHours, } | { "action": "energy", day: string, low: boolean, };

export type PracticeMonth = { month: string, focus: string, cue: string, reward: string, paused: boolean, enjoyed: number, days: number, ready: number, };

export type PracticeDay = { day: string, small: boolean, };

export type PracticeAction = { "action": "plan", month: string, focus: string, cue: string, reward: string, } | { "action": "pause", month: string, paused: boolean, } | { "action": "check", day: string, focus: string, small: boolean | null, } | { "action": "enjoy", month: string, expected: number, undo: boolean, };

export type TickBody = { 
/**
 * `YYYY-MM-DD`.
 */
day: string, habit: "gym" | "healthy", done: boolean, };

export type FoodBody = { 
/**
 * `YYYY-MM-DD`.
 */
day: string, healthy: boolean, };

export type TargetsBody = { gym_days: number, healthy_days: number, 
/**
 * Rupees as typed ("4000", "₹4,000"); `""` means no limit; left out keeps the current one.
 */
eating_out_cap?: string, };

export type WeekSettingsOut = { gym_days: number, healthy_days: number, eating_out_cap_paise: number | null, };

export type HabitDay = { 
/**
 * `YYYY-MM-DD`.
 */
day: string, gym: boolean | null, healthy: boolean | null, dates: boolean, 
/**
 * Both of you did it, when both of you share your ticks.
 */
both_gym: boolean, both_healthy: boolean, };

export type Sharing = { mine: boolean, theirs: boolean, };

export type ShareBody = { on: boolean, };

export type HabitYear = { year: number, 
/**
 * The first year with an answer or a date, to page back to.
 */
first_year: number, today: string, 
/**
 * `None` without a partner.
 */
sharing: Sharing | null, days: Array<HabitDay>, };

export type CalendarDate = { 
/**
 * `YYYY-MM-DD`, the local day.
 */
day: string, title: string, 
/**
 * `planned` (still to come), `kept`, or `night` (a regular's night out).
 */
state: "planned" | "kept" | "night", 
/**
 * What it cost, or the guess while it is to come: "₹1,500". Empty when unknown.
 */
cost: string, 
/**
 * 0 when not rated.
 */
rating: number, 
/**
 * SPA path.
 */
href: string, };

export type CalendarOut = { 
/**
 * `YYYY-MM`.
 */
month: string, today: string, 
/**
 * The month's dates, by day.
 */
dates: Array<CalendarDate>, 
/**
 * The next dates still to come, soonest first, whatever their month.
 */
coming: Array<CalendarDate>, };

export type TreatJarOut = { 
/**
 * The jar is enabled and has started.
 */
on: boolean, 
/**
 * This period's line (the budget it was frozen at, else today's).
 */
budget_paise: number, 
/**
 * What the savings split gives it this month.
 */
line_paise: number, 
/**
 * Fills less sweeps, treats and draws: the reserve's `treat_jar` earmark plus treats still to
 * move.
 */
balance_paise: number, unlocked_paise: number, 
/**
 * `balance − unlocked` (F-I1).
 */
locked_paise: number, 
/**
 * The most unlocked money that carries (three months' budget).
 */
cap_paise: number, good_weeks_this_period: number, sweeps_due: Array<SweepDue>, proposal: TreatProposal | null, how: How, };

export type SweepDue = { period_key: string, amount_paise: number, parts: Array<SweepPart>, };

export type SweepPart = { goal_id: string, amount_paise: number, };

export type TreatProposal = { paise: number, 
/**
 * "January money".
 */
from_label: string, text: string, };

export type TreatKind = "money" | "free";

export type TreatsOut = { available_paise: number, shortfall_paise: number, earned_percent: number, filled_paise: number, starts_on: string | null, next_period: string, jar: TreatJarOut, treats: Array<TreatOut>, open: Array<OpenTreat>, };

export type TreatOut = { id: string, name: string, kind: TreatKind, cost_paise: number | null, unlock_weeks: number | null, unlock_jar_paise: number | null, state: TreatState, last_enjoyed: string | null, };

export type OpenTreat = { claim_id: string, treat_id: string, name: string, on: string, take_back_id: string | null, 
/**
 * What waits to move (0 for a free treat).
 */
amount_paise: number, 
/**
 * "Move ₹250 from Kotak to HDFC", for a money treat still to move.
 */
move_text: string | null, };

export type TreatState = "unlocked" | { "locked": string };

export type TreatBody = { treat_id: string | null, name: string, kind: "money" | "free", cost_paise: number | null, unlock_weeks: number | null, unlock_jar_paise: number | null, };

export type TreatIdBody = { treat_id: string, };

export type EnjoyBody = { treat_id: string, expect_unlocked_paise: number, };

export type ClaimBody = { claim_id: string, };

export type TreatMovedBody = { take_back_id: string, };

export type TreatBudgetBody = { answer: "approve" | "decline", paise: number, };

export type TreatSettingsBody = { on: boolean, };

export type PushStatus = { 
/**
 * What the browser needs to subscribe; none when the server has no VAPID key.
 */
public_key: string | null, subscribed: boolean, };

export type SubscribeBody = { endpoint: string, p256dh: string, auth: string, };

export type UnsubscribeBody = { endpoint: string, };

export type PeopleOut = { people: Array<PersonRow>, 
/**
 * Dates in the next 60 days, soonest first.
 */
upcoming: Array<DateRow>, 
/**
 * Most pressing first: follow-ups due, catch-ups overdue, dates within their reminder.
 */
nudges: Array<PeopleNudge>, 
/**
 * The first nudge: Today's one People line.
 */
nudge: PeopleNudge | null, counts: PeopleCounts, };

export type PersonOut = { person: PersonRow, dates: Array<DateRow>, facts: Array<FactRow>, followups: Array<FollowupRow>, 
/**
 * The last ten, newest first.
 */
catch_ups: Array<CatchUpRow>, };

export type PersonRow = { person_id: string, name: string, every_days: number | null, last_contact_on: string | null, next_due_on: string | null, 
/**
 * Days until the next catch-up; negative when overdue. `None` without a cadence.
 */
due_in_days: number | null, status: Due | null, archived: boolean, 
/**
 * `family`, `close` (close friends), `friend`, `work` or `other`: the list groups by it.
 */
circle: string, note: string, };

export type DateRow = { date_id: string, person_id: string, name: string, kind: DateKind, label: string, month: number, day: number, year: number | null, remind_days: number, next_on: string, days_away: number, turns: number | null, };

export type DateKind = "birthday" | "anniversary" | "remembrance" | "other";

export type Due = "overdue" | "soon" | "ok";

export type NudgeKind = "followup" | "catch_up" | "date";

export type PeopleNudge = { kind: NudgeKind, person_id: string, text: string, };

export type PeopleCounts = { catch_ups_due: number, followups_due: number, dates_soon: number, };

export type FactRow = { fact_id: string, text: string, };

export type FollowupRow = { followup_id: string, text: string, due_on: string | null, done_on: string | null, };

export type CatchUpRow = { catch_up_id: string, on_day: string, 
/**
 * How: `call`, `message`, `met`, `visit`, `meal` or `other`; `None` for a one-tap catch-up.
 */
kind: string | null, cost_paise: number | null, note: string, };

export type PersonBody = { name: string, every_days: number | null, 
/**
 * `family`, `close`, `friend`, `work` or `other` (the default).
 */
circle?: string, note?: string, };

export type PersonUpdateBody = { person_id: string, name: string, every_days: number | null, 
/**
 * Left out: the person keeps their circle.
 */
circle?: string, 
/**
 * Left out: the person keeps their note.
 */
note?: string, };

export type PersonIdBody = { person_id: string, };

export type CaughtUpBody = { person_id: string, 
/**
 * `YYYY-MM-DD`, today when left out; never in the future.
 */
on: string | null, 
/**
 * How: `call`, `message`, `met`, `visit`, `meal` (coffee or a meal) or `other`.
 */
kind?: string, 
/**
 * Rupees as typed ("450", "₹1,200.50"): the server turns them into paise.
 */
cost?: string, note?: string, };

export type UndoCatchUpBody = { catch_up_id: string, };

export type DateBody = { person_id: string, kind: string, label: string | null, month: number, day: number, year: number | null, remind_days: number | null, };

export type DateUpdateBody = { date_id: string, kind: string, label: string | null, month: number, day: number, year: number | null, remind_days: number | null, };

export type DateIdBody = { date_id: string, };

export type FactBody = { person_id: string, text: string, };

export type FactIdBody = { fact_id: string, };

export type FollowupBody = { person_id: string, text: string, 
/**
 * `YYYY-MM-DD`.
 */
due_on: string | null, };

export type FollowupIdBody = { followup_id: string, };

export type HealthOut = { 
/**
 * Oldest first.
 */
weight: Array<Point>, waist: Array<Point>, last_checkup: string | null, due: string | null, 
/**
 * When the next weight and waist are due; `None` while either has never been taken.
 */
next_due: string | null, };

export type Point = { 
/**
 * The reading's id, for `POST /api/health/delete`.
 */
mark_id: string, on: string, value_x10: number, };

export type AddBody = { kind: "weight" | "waist" | "checkup", 
/**
 * `YYYY-MM-DD`, not in the future.
 */
measured_on: string, 
/**
 * As typed: "70.5".
 */
value: string | null, note: string | null, };

export type DeleteBody = { mark_id: string, };

/** Every category, in the pickers' order (`rules::categories::ALL`). */
export const CATEGORIES: readonly Category[] = [
  {"key":"food","label":"Eating out","group":"food","spending":true},
  {"key":"groceries","label":"Groceries","group":"food","spending":true},
  {"key":"office_travel","label":"Office travel","group":"travel","spending":true},
  {"key":"travel","label":"My travel","group":"travel","spending":true},
  {"key":"dates","label":"Dates","group":"dates","spending":true},
  {"key":"date_travel","label":"Date travel","group":"dates","spending":true},
  {"key":"bills","label":"Bills","group":"home","spending":true},
  {"key":"rent","label":"Rent","group":"home","spending":true},
  {"key":"household","label":"Household","group":"home","spending":true},
  {"key":"shopping","label":"Shopping","group":"me","spending":true},
  {"key":"personal_care","label":"Personal care","group":"me","spending":true},
  {"key":"entertainment","label":"Fun","group":"me","spending":true},
  {"key":"health","label":"Health","group":"me","spending":true},
  {"key":"people","label":"People","group":"people","spending":true},
  {"key":"gifts","label":"Gifts","group":"people","spending":true},
  {"key":"donation","label":"Donation","group":"people","spending":true},
  {"key":"other","label":"Other","group":"other","spending":true},
  {"key":"fees","label":"Fees","group":"other","spending":true},
  {"key":"cash","label":"Cash","group":"other","spending":true},
  {"key":"transfer","label":"Transfer","group":null,"spending":false},
  {"key":"income","label":"Income","group":null,"spending":false},
  {"key":"investments","label":"Investments","group":null,"spending":false},
  {"key":"refund","label":"Refund","group":null,"spending":false},
  {"key":"emi","label":"EMI","group":null,"spending":true},
  {"key":"emi_purchase","label":"Bought on EMI","group":null,"spending":false},
  {"key":"lent","label":"Lent","group":null,"spending":false},
  {"key":"money_in_save","label":"Money in, saved","group":null,"spending":false},
  {"key":"money_in_spend","label":"Money in, to spend","group":null,"spending":false},
  {"key":"uncategorized","label":"Uncategorised","group":null,"spending":true},
];

/** The groups, in order, with their labels (`rules::categories::Group`). */
export const CATEGORY_GROUPS: readonly { key: Group; label: string }[] = [
  { key: "food", label: "Food" },
  { key: "travel", label: "Travel" },
  { key: "dates", label: "Dates" },
  { key: "home", label: "Home & bills" },
  { key: "me", label: "Me" },
  { key: "people", label: "People & giving" },
  { key: "other", label: "Other" },
];
