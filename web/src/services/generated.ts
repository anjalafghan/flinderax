// Generated from the Rust structs by `src/ts_bindings.rs`. Do not edit:
// change the struct, then run `UPDATE_GOLDEN=1 cargo test ts_bindings`.

export type PlanSettings = { 
/**
 * Monthly spending allowance as an amount. Set this or `spending_bps`, not both.
 */
spending_paise: number | null, 
/**
 * Monthly spending allowance as a share of income in basis points (2500 = 25%).
 * Neither set = 20% of income.
 */
spending_bps: number | null, 
/**
 * Day of the month the savings and needs money should have reached the reserve account.
 */
allocation_day: number, 
/**
 * Savings in the reserve account that card bills must not eat. `null` = no floor.
 */
savings_floor_paise: number | null, 
/**
 * Pay periods over which an overspend is paid back.
 */
recovery_months: number, 
/**
 * 0 = Sunday .. 6 = Saturday
 */
week_start: number, 
/**
 * Post salary and fixed payments to balances on their dates (see `handlers::autopost`).
 */
auto_post: boolean, 
/**
 * Money left a week at or above this is "green". `null` = the default (₹2,000). Left out of a
 * save, the stored value stays; 0 puts the default back.
 */
green_per_week_paise?: number | null, 
/**
 * Pay arriving on or after this day is next month's money. `null` = the default (the 20th).
 * Left out of a save, the stored value stays; 0 puts the default back.
 */
pays_next_month_from_day?: number | null, };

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
