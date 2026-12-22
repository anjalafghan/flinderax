//! Dates (Joy) as a JSON API: the date jar for a couple. Each handler returns a `Serialize` view
//! struct, takes a JSON body, and answers a form post with `{"ok": true, "to": "/joy/..."}` (the
//! SPA path to go to next).
//!
//! One file per area:
//! - `decide`: the jar page and the draw (pick, match counts, "it's a date"); also `JarData`, the
//!   one place that says what can be drawn right now.
//! - `middle`: "meet in the middle", each partner's private answer for tonight.
//! - `wishlist`: slips (list, add/edit form, archive, delete, plan straight to a day).
//! - `history`: kept dates (the list, "did it happen?", reveal, photos, the signed invite and photo).
//! - `dayplan`: the day-of plan for a kept date (timeline, Plan B, jobs).
//! - `envelope`: the public, token-addressed page a date is sent as.
//! - `regular`: standing dates ("Blue Tokai, Tue and Thu") and their nights.
//! - `year`, `month`: the year in review, read-only.
//!
//! This file holds what they share: [`Joy`] (the caller's couple, slot and settings), the doors to
//! a slip by id ([`unsealed`], [`slip`]; see also `db::visible_get` and `db::drawable_get`), the
//! date and budget labels, and the shared names in `crate::jar::names`. SQL lives in `joy::db`,
//! the pure draw in `joy::picker`.
//!
//! Signed links this module builds (all signed with `DATES_URL_KEY`):
//! - envelope link (what goes to WhatsApp): `{PUBLIC_URL}/joy/e/{token}`; the SPA page reads
//!   `GET /api/public/dates/e/{token}`.
//! - calendar invite: signed `GET /api/dates/history/{id}/invite.ics?who=N&exp=..&sig=..`
//!   (see [`dayplan::ics_url`]).
//! - a regular's night photo: signed over `/api/dates/nights/{id}/photo?v=..` and served, public,
//!   at `GET /api/public/dates/nights/{id}/photo?v=..&exp=..&sig=..` (see [`regular::public_link`]).

pub mod calendar;
pub mod dayplan;
pub mod decide;
pub mod envelope;
pub mod groups;
pub mod history;
pub mod middle;
pub mod month;
pub mod regular;
pub mod wishlist;
pub mod year;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::Json;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::{
    jar::{
        common::AppError,
        couple::require_couple,
        ctx::{self, Ctx},
        db::Activity,
        picker,
        weather::{self, Weather},
    },
    state::AppState,
};

/// Everything a Dates request needs to know about who is asking.
pub struct Joy {
    pub couple: String,
    /// The caller's slot in the couple (0/1): what Joy's "who is holding the phone" cookie was.
    pub who: usize,
    pub ctx: Ctx,
}

/// 404 when `id` is a surprise still sealed from `who` (the partner it is being planned for): a
/// slip like that can't be opened, drawn, kept or even confirmed to exist. (A 403 would
/// give the surprise away.) Every handler that looks a slip up by a client-sent id calls this, or
/// `db::visible_get`; every list of a couple's slips uses `db::visible_list`.
pub async fn unsealed(db: &SqlitePool, couple: &str, who: usize, id: i64) -> Result<(), AppError> {
    if crate::jar::db::sealed_from(db, couple, who).await?.contains(&id) {
        return Err(crate::jar::common::not_found("No such slip"));
    }
    Ok(())
}

/// The slip `id` as `who` may see it, or a 404 (the same for one that is sealed from them as for one
/// that doesn't exist). Use this instead of `unsealed` followed by a raw fetch.
pub async fn slip(db: &SqlitePool, couple: &str, who: usize, id: i64) -> Result<crate::jar::db::Activity, AppError> {
    crate::jar::db::visible_get(db, couple, who, id).await?.ok_or_else(|| crate::jar::common::not_found("No such slip"))
}

/// The caller's couple, slot and settings. A 403 for someone who hasn't started or joined one.
pub async fn joy(state: &AppState, user_id: &str) -> Result<Joy, AppError> {
    let (couple, who) = require_couple(&state.db, user_id).await?;
    let ctx = load_ctx(state, &couple).await?;
    Ok(Joy { couple, who, ctx })
}

/// The Joy context as a handler argument: the signed-in person's couple, slot and settings, or the
/// same 403 [`joy`] gives someone who hasn't started or joined one.
impl axum::extract::FromRequestParts<AppState> for Joy {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, state: &AppState) -> Result<Self, AppError> {
        let Some((user_id, _)) = parts.extensions.get::<(String, String)>() else {
            return Err(AppError(axum::http::StatusCode::UNAUTHORIZED, "Please sign in again.".into()));
        };
        joy(state, &user_id.clone()).await
    }
}

/// A couple's settings with the state's public URL, photo root, weather setting and today.
pub async fn load_ctx(state: &AppState, couple: &str) -> Result<Ctx, AppError> {
    let env = ctx::Env { public_url: &state.public_url, photos_root: &state.photos_dir, today: state.today(), now: state.now(), offset_minutes: state.utc_offset_minutes, weather_fake: state.weather_fake_percent };
    Ok(ctx::load(&state.db, couple, &env).await?)
}

pub use crate::jar::common::internal;

/// `{"ok": true, "to": "/joy/slips"}`: what a Joy redirect became.
#[derive(Debug, Serialize)]
pub struct Go {
    pub ok: bool,
    pub to: String,
}

pub fn go(to: impl Into<String>) -> Json<Go> {
    Json(Go { ok: true, to: to.into() })
}

// ── lenient JSON fields ───────────────────────────────────────────────────
//
// Joy's forms were all strings. A JSON client may send a number, a bool or null instead; these
// turn any of them back into the string Joy's logic expects ("" for null/false, "1" for true).

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Flex {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Null(()),
}

fn flex_text(v: Flex) -> String {
    match v {
        Flex::Str(s) => s,
        Flex::Int(i) => i.to_string(),
        Flex::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => (f as i64).to_string(),
        Flex::Float(f) => f.to_string(),
        Flex::Bool(true) => "1".into(),
        Flex::Bool(false) | Flex::Null(()) => String::new(),
    }
}

/// A string, number, bool or null, as a string. For `#[serde(default, deserialize_with = ...)]`.
pub fn flex<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(flex_text(<Flex as serde::Deserialize>::deserialize(d)?))
}

/// A list of ids as `"1,2,3"`: accepts that string or an array of numbers/strings.
pub fn flex_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum List {
        Many(Vec<Flex>),
        One(Flex),
    }
    Ok(match <List as serde::Deserialize>::deserialize(d)? {
        List::Many(v) => v.into_iter().map(flex_text).collect::<Vec<_>>().join(","),
        List::One(v) => flex_text(v),
    })
}

// ── weather ───────────────────────────────────────────────────────────────

/// One forecast cache per spot on the map (the middle of a couple's homes), shared by the process.
pub fn weather_for(ctx: &Ctx) -> Arc<Weather> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Weather>>>> = OnceLock::new();
    let at = weather::midpoint([ctx.people[0].1, ctx.people[1].1]);
    let key = format!("{at:?}");
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    map.entry(key)
        .or_insert_with(|| {
            Arc::new(Weather::new(at, ctx.weather_fake))
        })
        .clone()
}

// ── shared view pieces (Joy's routes/mod.rs) ──────────────────────────────

/// A <select>/<checkbox> option with its selected state precomputed.
#[derive(Debug, Serialize)]
pub struct Opt {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

impl Opt {
    pub fn list<'a>(items: impl IntoIterator<Item = (&'a str, &'a str)>, selected: &[String]) -> Vec<Opt> {
        items
            .into_iter()
            .map(|(v, l)| Opt { value: v.into(), label: l.into(), selected: selected.iter().any(|s| s == v) })
            .collect()
    }
}

pub fn duration_opts(selected: &str) -> Vec<Opt> {
    Opt::list(picker::Duration::ALL.iter().map(|d| (d.key(), d.label())), &[selected.into()])
}

/// An activity ready for display.
#[derive(Debug, Serialize)]
pub struct ActivityView {
    pub id: i64,
    pub title: String,
    pub notes: String,
    pub place: String,
    pub cost: String,
    pub duration: String,
    pub setting: String,
    /// home | apart | local | day_trip | travel: for per-setting colour.
    pub setting_key: String,
    pub tags: Vec<String>,
    pub distances: Vec<String>,
    /// Kilometres from the nearer of your homes, rounded up; `None` when it can't be told.
    pub km: Option<i64>,
    pub maps_url: Option<String>,
    pub times_done: i64,
    /// Suggested by the app ("generated for you").
    pub generated: bool,
    /// Titles of slips this pairs with (filled in where shown).
    pub pairs: Vec<String>,
    /// One-way cab and train estimates from each of our homes (empty when we can't tell).
    pub travel: Vec<TravelLine>,
    /// "calibrated from 4 real rides", when cab estimates have learned from us.
    pub travel_note: String,
    /// Why `cost` differs from the slip's own estimate, if it does.
    pub cost_note: String,
    /// "Closed Mondays · Nov–May only", or empty.
    pub closed_label: String,
    /// Opens Uber with this place as the drop-off, to see the real fare.
    pub uber_url: Option<String>,
    /// "about 6 h 30 min door to door", when getting there takes a while.
    pub door: String,
    /// The slip's own link (booking page, menu), or empty.
    pub url: String,
    /// "Checked 8 months ago": how old its hours and cost might be. Empty for slips nobody has saved.
    pub checked: String,
}

/// How long ago a person last saved a slip, in plain words.
pub fn checked_label(verified_at: Option<i64>, now: i64) -> String {
    let Some(at) = verified_at else { return String::new() };
    let months = (now - at).max(0) / (30 * 86_400);
    match months {
        0 => "Checked this month".into(),
        1 => "Checked last month".into(),
        n => format!("Checked {n} months ago"),
    }
}

#[cfg(test)]
mod checked_tests {
    use super::checked_label;

    #[test]
    fn says_how_old_the_details_are() {
        let day = 86_400;
        assert_eq!(checked_label(None, 1_000_000), "");
        assert_eq!(checked_label(Some(1_000_000), 1_000_000 + 3 * day), "Checked this month");
        assert_eq!(checked_label(Some(1_000_000), 1_000_000 + 40 * day), "Checked last month");
        assert_eq!(checked_label(Some(1_000_000), 1_000_000 + 240 * day), "Checked 8 months ago");
        assert_eq!(checked_label(Some(2_000_000), 1_000_000), "Checked this month", "a clock a little behind is not a negative age");
    }
}

#[derive(Debug, Serialize)]
pub struct TravelLine {
    /// "Rohit"
    pub name: String,
    /// "~₹380"
    pub cab: String,
    /// "35 min"
    pub cab_time: String,
    pub train: String,
    pub train_time: String,
}

impl ActivityView {
    pub fn new(ctx: &Ctx, a: &Activity, learned: &Learned) -> Self {
        let km_from_home = ctx.distances(a.latlng());
        let cost = a.effective_cost(learned.cost);
        let distances = km_from_home
            .iter()
            .zip(&ctx.people)
            .filter_map(|(d, (name, _))| d.map(|km| format!("{name} ~{} km", km.round())))
            .collect();
        let place = [a.venue.as_str(), a.area.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        Self {
            id: a.id,
            title: ctx.personalize(&a.title),
            notes: ctx.personalize(&a.notes),
            place,
            cost: ctx.money(cost),
            cost_note: match learned.cost {
                Some(_) if !a.est_from_actual && cost != a.est_cost => {
                    format!("slip says {}; adjusted for how your dates usually go", ctx.money(a.est_cost))
                }
                _ if a.est_from_actual => "from what it really cost last time".into(),
                _ => String::new(),
            },
            closed_label: closed_label(a),
            duration: a.duration().label().into(),
            setting: picker::setting_label(&a.setting).into(),
            setting_key: a.setting.clone(),
            tags: a.tag_list(),
            distances,
            km: km_from_home.iter().flatten().copied().reduce(f64::min).map(|km| km.ceil() as i64),
            maps_url: maps_link(&slip_place(&a.venue, &a.area), a.latlng()),
            times_done: a.times_done,
            generated: a.generated,
            pairs: vec![],
            travel_note: learned
                .cab
                .map(|_| format!("calibrated from {} real ride{}", learned.rides, if learned.rides == 1 { "" } else { "s" }))
                .unwrap_or_default(),
            travel: km_from_home
                .iter()
                .zip(&ctx.people)
                .filter_map(|(d, (name, _))| {
                    let km = (*d)?;
                    let mut cab = crate::jar::travel::cab(km);
                    if let Some(f) = learned.cab {
                        cab.paise = ((cab.paise as f64 * f) / 1_000.0).round() as i64 * 1_000;
                    }
                    let train = crate::jar::travel::train(km);
                    Some(TravelLine {
                        name: name.clone(),
                        cab: format!("~{}", ctx.money(cab.paise)),
                        cab_time: crate::jar::travel::duration_label(cab.minutes),
                        train: format!("~{}", ctx.money(train.paise)),
                        train_time: crate::jar::travel::duration_label(train.minutes),
                    })
                })
                .collect(),
            door: match door_minutes(ctx, a) {
                Some(m) if m >= a.minutes() + 30 => {
                    format!("about {} door to door", crate::jar::travel::duration_label((m + 15) / 30 * 30))
                }
                _ => String::new(),
            },
            url: a.url.clone(),
            checked: checked_label(a.verified_at, unix_now()),
            uber_url: a.latlng().map(|(lat, lng)| {
                format!(
                    "https://m.uber.com/ul/?action=setPickup&pickup=my_location\
                     &dropoff%5Blatitude%5D={lat}&dropoff%5Blongitude%5D={lng}&dropoff%5Bnickname%5D={}",
                    url_encode(if a.venue.is_empty() { &a.title } else { &a.venue })
                )
            }),
        }
    }
}

/// How long each of us travels one way to get there, in minutes: by our usual train or metro
/// (calibrated to our real commutes when the schedule knows them). At home together, one of
/// us comes over; long distance, nobody travels.
pub fn travel_minutes(ctx: &Ctx, a: &Activity) -> [Option<i64>; 2] {
    let leg = |who: usize, place: (f64, f64)| -> Option<i64> {
        match &ctx.schedule {
            Some(sched) => sched.home_leg(ctx, who, place).map(|l| l.minutes),
            None => Some(crate::jar::travel::train(ctx::road_km(ctx.people[who].1?, place)).minutes),
        }
    };
    match a.setting.as_str() {
        "apart" => [None, None],
        // Whoever has the shorter trip comes over; the other stays put.
        "home" => match (ctx.people[0].1, ctx.people[1].1) {
            (Some(h0), Some(h1)) => {
                let (m0, m1) = (leg(0, h1), leg(1, h0));
                if m0.unwrap_or(i64::MAX) <= m1.unwrap_or(i64::MAX) { [m0, Some(0)] } else { [Some(0), m1] }
            }
            _ => [None, None],
        },
        _ => match a.latlng() {
            Some(p) => [leg(0, p), leg(1, p)],
            None => [None, None],
        },
    }
}

/// The whole date for whichever of us travels longest: there, the date itself, and back.
/// None when nobody travels (or we can't tell).
pub fn door_minutes(ctx: &Ctx, a: &Activity) -> Option<i64> {
    let longest = travel_minutes(ctx, a).into_iter().flatten().max()?;
    Some(a.minutes() + 2 * longest)
}

/// Distance the "how far" filter compares against: from one person's home,
/// or (`None`) whichever of us is farther.
pub fn distance_from(ctx: &Ctx, a: &Activity, from: Option<usize>) -> Option<f64> {
    let d = ctx.distances(a.latlng());
    match from {
        Some(i) => d.get(i).copied().flatten(),
        None => d.into_iter().flatten().reduce(f64::max),
    }
}

/// Which of us is asking, with names for display.
#[derive(Debug, Serialize)]
pub struct Me {
    pub who: Option<usize>,
    /// "Rohit", or empty when we don't know yet.
    pub name: String,
    /// The other one of us ("Neha"), or "your partner" when unknown.
    pub partner: String,
}

impl Me {
    pub fn new(ctx: &Ctx, who: Option<usize>) -> Self {
        Self {
            who,
            name: who.map(|i| ctx.people[i].0.clone()).unwrap_or_default(),
            partner: who.map(|i| ctx.people[1 - i].0.clone()).unwrap_or_else(|| "your partner".into()),
        }
    }
}

/// "₹4,200 of ₹6,000 this month".
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct BudgetView {
    pub spent: String,
    /// This month's budget, including anything rolled over. Empty when none is set.
    pub budget: String,
    /// Raw standing amount for the edit field ("6000" or "").
    pub budget_raw: String,
    /// 0–100, for a progress bar.
    pub pct: u8,
    pub over: bool,
    /// What is left of this month's budget, never below zero ("₹15,370"). Empty when none is set.
    pub left: String,
    /// "includes ₹1,800 from last month", or empty.
    pub carry_note: String,
    /// Last month's leftover, offered until we choose to roll it over or start fresh.
    pub rollover: Option<Rollover>,
    /// The same figures as data, for the page to format (G3): the couple's currency symbol,
    /// spent, the budget with anything rolled over (None when none is set), what is left of it
    /// (never below zero), and what was rolled over.
    pub currency: String,
    pub spent_paise: i64,
    pub budget_paise: Option<i64>,
    pub left_paise: Option<i64>,
    pub carry_paise: i64,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct Rollover {
    /// "October".
    pub month: String,
    pub spent: String,
    pub budget: String,
    pub left: String,
    pub spent_paise: i64,
    pub budget_paise: i64,
    pub left_paise: i64,
}

/// A finished month in the "Past months" list.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct PastMonth {
    pub label: String,
    pub spent: String,
    /// Empty when no budget was set.
    pub budget: String,
    pub spent_paise: i64,
    pub budget_paise: Option<i64>,
}

use crate::jar::names::MONTHS_LONG as MONTHS;

/// "2026-10" → "October" (plus the year when it isn't this one).
pub fn month_name(ym: &str, this_year: &str) -> String {
    let (y, m) = ym.split_once('-').unwrap_or_default();
    let name = m.parse::<usize>().ok().and_then(|m| MONTHS.get(m.wrapping_sub(1))).copied().unwrap_or_default();
    if y == this_year { name.into() } else { format!("{name} {y}") }
}

pub fn standing_budget(v: Option<String>) -> Option<i64> {
    v.and_then(|v| v.parse().ok()).filter(|b| *b > 0)
}

/// What last month left over, if it's still ours to roll over: not yet decided this month,
/// a budget is set, and last month came in under it.
pub async fn pending_rollover(db: &SqlitePool, couple: &str, standing: Option<i64>, today: time::Date, offset_minutes: i64) -> Result<Option<(String, i64, i64, i64)>, AppError> {
    use crate::jar::db;
    let Some(standing) = standing else { return Ok(None) };
    let (this, prev) = (db::month_offset(today, 0), db::month_offset(today, 1));
    if db::month_budget(db, couple, &this).await?.is_some() {
        return Ok(None);
    }
    let spent = db::spent_in_month(db, couple, &prev, offset_minutes).await?;
    let prev_row = db::month_budget(db, couple, &prev).await?;
    if spent == 0 && prev_row.is_none() {
        return Ok(None);
    }
    let budget = prev_row.map(|(b, c)| b + c).unwrap_or(standing);
    Ok(Some((prev, spent, budget, (budget - spent).max(0))).filter(|r| r.3 > 0))
}

/// The standing monthly budget, this month ("2026-10") and what was rolled into it.
async fn this_month_budget(db: &SqlitePool, couple: &str, today: time::Date) -> Result<(Option<i64>, String, i64), AppError> {
    use crate::jar::db;
    let standing = standing_budget(db::setting(db, couple, "monthly_budget").await?);
    let this = db::month_offset(today, 0);
    let carry = db::month_budget(db, couple, &this).await?.map(|(_, c)| c).unwrap_or(0);
    Ok((standing, this, carry))
}

pub async fn budget_view(db: &SqlitePool, couple: &str, ctx: &Ctx) -> Result<BudgetView, AppError> {
    let spent = crate::jar::db::spent_this_month(db, couple, ctx.today, ctx.offset_minutes).await?;
    let (standing, this, carry) = this_month_budget(db, couple, ctx.today).await?;
    let budget = standing.map(|b| b + carry);
    let year = this.get(..4).unwrap_or_default();
    let rollover = pending_rollover(db, couple, standing, ctx.today, ctx.offset_minutes).await?.map(|(prev, spent, budget, left)| Rollover {
        month: month_name(&prev, year),
        spent: ctx.money(spent),
        budget: ctx.money(budget),
        left: ctx.money(left),
        spent_paise: spent,
        budget_paise: budget,
        left_paise: left,
    });
    Ok(BudgetView {
        spent: if spent == 0 { format!("{}0", ctx.currency) } else { ctx.money(spent) },
        budget: budget.map(|b| ctx.money(b)).unwrap_or_default(),
        budget_raw: standing.map(crate::validate::plain_rupees).unwrap_or_default(),
        pct: budget.map(|b| ((spent * 100) / b).clamp(0, 100) as u8).unwrap_or(0),
        over: budget.is_some_and(|b| spent > b),
        left: budget.map(|b| ctx.money((b - spent).max(0))).unwrap_or_default(),
        carry_note: if carry > 0 && standing.is_some() { format!("includes {} rolled over", ctx.money(carry)) } else { String::new() },
        rollover,
        currency: ctx.currency.clone(),
        spent_paise: spent,
        budget_paise: budget,
        left_paise: budget.map(|b| (b - spent).max(0)),
        carry_paise: if standing.is_some() { carry } else { 0 },
    })
}

/// What is left of this month's date budget (can be negative), or None when no budget is set.
pub async fn budget_left(db: &SqlitePool, couple: &str, today: time::Date, offset_minutes: i64) -> Result<Option<i64>, AppError> {
    let spent = crate::jar::db::spent_this_month(db, couple, today, offset_minutes).await?;
    let (standing, _, carry) = this_month_budget(db, couple, today).await?;
    Ok(standing.map(|b| b + carry - spent))
}

/// The line on a pick card about the date budget: what is left, or by how much this one would go over.
pub fn budget_note(left: Option<i64>, cost: i64, money: impl Fn(i64) -> String) -> String {
    match left {
        None => String::new(),
        Some(left) if cost > left => format!("This one would take you {} over this month's date budget", money(cost - left.max(0))),
        Some(left) => format!("{} left for dates this month", money(left)),
    }
}

#[cfg(test)]
mod budget_note_tests {
    use super::budget_note;

    fn m(n: i64) -> String {
        format!("₹{n}")
    }

    #[test]
    fn says_what_is_left_or_how_far_over() {
        assert_eq!(budget_note(None, 500, m), "", "no budget, no note");
        assert_eq!(budget_note(Some(2300), 500, m), "₹2300 left for dates this month");
        assert_eq!(budget_note(Some(500), 500, m), "₹500 left for dates this month", "exactly fits");
        assert_eq!(budget_note(Some(300), 500, m), "This one would take you ₹200 over this month's date budget");
        assert_eq!(budget_note(Some(-100), 500, m), "This one would take you ₹500 over this month's date budget", "already over: all of it");
    }
}

/// Finished months, newest first, each against the budget it had (or today's, if we never decided).
pub async fn past_months(db: &SqlitePool, couple: &str, ctx: &Ctx) -> Result<Vec<PastMonth>, AppError> {
    use crate::jar::db as jdb;
    let standing = standing_budget(jdb::setting(db, couple, "monthly_budget").await?);
    let this = jdb::month_offset(ctx.today, 0);
    let year = this.get(..4).unwrap_or_default();
    let mut out = vec![];
    let settled = jdb::month_budgets(db, couple).await?;
    for (month, spent) in jdb::past_months(db, couple, ctx.today, ctx.offset_minutes).await? {
        let budget = settled.get(&month).map(|(b, c)| b + c).or(standing);
        out.push(PastMonth {
            label: month_name(&month, year),
            spent: ctx.money(spent),
            budget: budget.map(|b| ctx.money(b)).unwrap_or_default(),
            spent_paise: spent,
            budget_paise: budget,
        });
    }
    Ok(out)
}

/// What to do with last month's leftover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leftover {
    /// Add it to this month's budget.
    Roll,
    /// Let it go.
    Fresh,
}

/// Settle this month's start with last month's leftover. Does nothing if already decided.
pub async fn settle_month(db: &SqlitePool, couple: &str, choice: Leftover, today: time::Date, offset_minutes: i64) -> Result<(), AppError> {
    use crate::jar::db as jdb;
    let standing = standing_budget(jdb::setting(db, couple, "monthly_budget").await?);
    let Some(base) = standing else { return Ok(()) };
    let this = jdb::month_offset(today, 0);
    let pending = pending_rollover(db, couple, standing, today, offset_minutes).await?;
    let carry = match pending {
        Some((_, _, _, left)) if choice == Leftover::Roll => left,
        _ => 0,
    };
    jdb::decide_month(db, couple, &this, base, carry).await?;
    Ok(())
}

use crate::jar::names::{DAYS_SHORT as WEEKDAYS, MONTHS_SHORT as MON};

/// "YYYY-MM-DD HH:MM W" (from SQLite) → "Sat 18 Oct, 7:00 pm".
pub fn planned_label(local: &str) -> String {
    let parse = || -> Option<String> {
        let (date, rest) = local.split_once(' ')?;
        let (hm, wd) = rest.split_once(' ')?;
        let mut d = date.split('-').skip(1);
        let (m, day): (usize, u32) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?);
        let (h, min): (u32, u32) = {
            let (h, m) = hm.split_once(':')?;
            (h.parse().ok()?, m.parse().ok()?)
        };
        let (h12, ampm) = match h {
            0 => (12, "am"),
            1..=11 => (h, "am"),
            12 => (12, "pm"),
            _ => (h - 12, "pm"),
        };
        Some(format!("{} {day} {}, {h12}:{min:02} {ampm}", WEEKDAYS.get(wd.parse::<usize>().ok()?)?, MON.get(m.checked_sub(1)?)?))
    };
    parse().unwrap_or_default()
}

/// "YYYY-MM-DD HH:MM W" → the value a `<input type="datetime-local">` expects.
pub fn planned_input(local: &str) -> String {
    local.get(..16).map(|s| s.replacen(' ', "T", 1)).unwrap_or_default()
}

/// `<input type="datetime-local">` text ("2026-11-02T19:00") → "2026-11-02 19:00", or None if it
/// isn't one. (Joy's `history::parse_local`.)
pub fn parse_local(at: &str) -> Option<String> {
    let at = at.trim();
    let ok = at.len() >= 16
        && at.is_char_boundary(16)
        && at.as_bytes()[4] == b'-'
        && at.as_bytes()[7] == b'-'
        && matches!(at.as_bytes()[10], b'T' | b' ')
        && at.as_bytes()[13] == b':'
        && at[..16].chars().enumerate().all(|(i, c)| [4, 7, 10, 13].contains(&i) || c.is_ascii_digit());
    ok.then(|| format!("{} {}", &at[..10], &at[11..16]))
}

/// "Seasonal Tastes, The Westin, Goregaon East": the venue with its area, so a search finds the place itself.
fn slip_place(venue: &str, area: &str) -> String {
    let (venue, area) = (venue.trim(), area.trim());
    match (venue.is_empty(), area.is_empty() || venue.contains(area)) {
        (true, _) => area.to_string(),
        (false, true) => venue.to_string(),
        (false, false) => format!("{venue}, {area}"),
    }
}

/// A Google Maps link. A name search opens the place's own page (reviews, hours, photos); bare
/// coordinates only drop a pin, so they are the fallback for slips without a venue name.
pub fn maps_link(place: &str, latlng: Option<(f64, f64)>) -> Option<String> {
    let place = place.trim();
    if !place.is_empty() {
        return Some(format!("https://www.google.com/maps/search/?api=1&query={}", url_encode(place)));
    }
    latlng.map(|(lat, lng)| format!("https://www.google.com/maps/search/?api=1&query={lat},{lng}"))
}

/// Minimal percent-encoding for a URL query value.
pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// What the jar has learned from real costs. Worked out per request (a couple of tiny queries).
#[derive(Debug, Clone, Default)]
pub struct Learned {
    /// Multiply plan estimates by this (None until there are enough real costs).
    pub cost: Option<f64>,
    /// Real ÷ estimated over all dates with a real cost, and how many there are.
    pub cost_ratio: f64,
    pub cost_samples: i64,
    /// Multiply cab estimates by this (None until there are enough real rides).
    pub cab: Option<f64>,
    pub rides: i64,
    /// How much this couple tends to enjoy each kind of date (nudges the draw).
    pub taste: crate::jar::taste::PartnerTaste,
}

/// Learned factors are clamped so one odd night can't wreck every estimate.
const FACTOR_RANGE: (f64, f64) = (0.5, 3.0);

pub async fn learned(db: &SqlitePool, couple: &str) -> Result<Learned, AppError> {
    use crate::jar::db;
    let (ratio, n) = db::cost_ratio(db, couple).await?;
    let (cab_ratio, rides) = db::cab_ratio(db, couple).await?;
    let usable = |r: f64, n: i64| (n >= db::MIN_SAMPLES).then(|| r.clamp(FACTOR_RANGE.0, FACTOR_RANGE.1));
    // Every outing that has happened, with what kind it was and how long ago.
    type Row = (String, String, String, i64, String, Option<i64>, i64, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT a.tags, a.setting, a.energy, a.est_cost, h.outcome, h.rating,
                (unixepoch() - COALESCE(h.planned_at, h.picked_at)) / 86400, a.duration
         FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id
         WHERE h.couple_id = ? AND COALESCE(h.planned_at, h.picked_at) <= unixepoch()",
    )
    .bind(couple)
    .fetch_all(db)
    .await?;
    // A put-back counts against a slip only when it was "not my thing"; it is that partner's mark.
    type Marked = (Row, Option<i64>);
    let passed: Vec<Marked> = sqlx::query_as(
        "SELECT a.tags, a.setting, a.energy, a.est_cost, 'skipped', NULL, (unixepoch() - p.at) / 86400, a.duration, p.who
         FROM joy_peeks p JOIN joy_activities a ON a.id = p.activity_id WHERE p.couple_id = ? AND p.reason = 'not_my_thing'",
    )
    .bind(couple)
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|(a, b, c, d, e, f, g, h, who): (String, String, String, i64, String, Option<i64>, i64, String, Option<i64>)| ((a, b, c, d, e, f, g, h), who))
    .collect();
    // Effort and time moods are implied by energy and duration, so past outings teach them too.
    let tag_row = |(tags, _, energy, _, _, _, _, dur): &Row| {
        let own = crate::jar::tags::split(tags);
        crate::jar::tags::with_implied(own, crate::jar::picker::Duration::parse(dur).unwrap_or(crate::jar::picker::Duration::Short), energy).join(",")
    };
    let history_tags: Vec<String> = rows.iter().map(tag_row).collect();
    let marked: Vec<&Marked> = passed.iter().collect();
    let marked_tags: Vec<String> = marked.iter().map(|(r, _)| tag_row(r)).collect();
    fn event<'a>(r: &'a Row, tags: &'a str) -> crate::jar::taste::Event<'a> {
        crate::jar::taste::Event { tags, setting: &r.1, energy: &r.2, cost: r.3, outcome: &r.4, rating: r.5, age_days: r.6 }
    }
    // A mark with no partner recorded is the household's; the rest are that partner's own.
    let household = rows.iter().zip(&history_tags).map(|(r, t)| event(r, t)).chain(marked.iter().zip(&marked_tags).filter(|((_, who), _)| !matches!(who, Some(0 | 1))).map(|((r, _), t)| event(r, t)));
    let partner = marked.iter().zip(&marked_tags).filter_map(|((r, who), t)| match who {
        Some(w @ (0 | 1)) => Some(crate::jar::taste::PartnerEvent { who: *w as usize, event: event(r, t) }),
        _ => None,
    });
    let taste = crate::jar::taste::PartnerTaste::new(household, partner);
    Ok(Learned { cost: usable(ratio, n), cost_ratio: ratio, cost_samples: n, cab: usable(cab_ratio, rides), rides, taste })
}

/// "Closed Mondays & Wednesdays · Nov–May only".
pub fn closed_label(a: &Activity) -> String {
    let days: Vec<&str> = picker::parse_closed(&a.closed_days)
        .into_iter()
        .filter_map(|d| picker::WEEKDAYS.get(d as usize).map(|(_, n)| *n))
        .collect();
    let mut parts = vec![];
    if !days.is_empty() {
        let days: Vec<String> = days.iter().map(|d| format!("{d}s")).collect();
        let list = match days.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} & {last}", rest.join(", ")),
            _ => days.join(""),
        };
        parts.push(format!("Closed {list}"));
    }
    if let Some((from, to)) = a.season() {
        parts.push(format!("{} only", picker::season_label(from, to)));
    }
    parts.join(" · ")
}

// ── signed URLs ───────────────────────────────────────────────────────────
//
// An `<img>` or a `.ics` download can't carry a bearer header, so the API hands out URLs that
// carry their own proof: `path?exp=<unix>&sig=<hex HMAC-SHA256 of "path\nexp">`. Anything that
// depends on who is looking (a sealed surprise) must put that in the signed path itself
// (e.g. `?who=1`), so the viewer can't be swapped by editing the URL.

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The signing key from the two secrets: `DATES_URL_KEY` as it is, else SHA-256 of `PASETO_KEY`
/// (so rotating the login key breaks every link unless `DATES_URL_KEY` is set). Blank counts as unset.
///
/// `DATES_URL_KEY=hex:<64 hex digits>` gives the raw key bytes. That pins today's derived key
/// (`hex:` + sha256 of `PASETO_KEY`), so links already sent keep working after the login key rotates.
pub fn key_from(dates_url_key: Option<String>, paseto_key: Option<String>) -> Option<Vec<u8>> {
    if let Some(k) = dates_url_key.filter(|k| !k.is_empty()) {
        if let Some(hex) = k.strip_prefix("hex:") {
            if let Some(bytes) = decode_hex(hex.trim()) {
                return Some(bytes);
            }
            tracing::error!("DATES_URL_KEY starts with hex: but is not valid hex; using it as plain text");
        }
        return Some(k.into_bytes());
    }
    paseto_key.filter(|k| !k.is_empty()).map(|k| Sha256::digest(k.as_bytes()).to_vec())
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The key the server signs with, from `AppState::url_key` (see [`install_url_key`]).
static INSTALLED_KEY: OnceLock<Arc<[u8]>> = OnceLock::new();

/// Signs and verifies with `key` from now on: the router calls this with `AppState::url_key`
/// when it mounts the Jar. The key is process-wide, as it was in the old app (one server, one
/// key); a second, different key is refused with an error in the log, never silently swapped in.
pub fn install_url_key(key: Arc<[u8]>) {
    let current = INSTALLED_KEY.get_or_init(|| key.clone());
    if *current != key {
        tracing::error!("a second, different link signing key was offered; keeping the first");
    }
}

/// The signing key: the installed one, else (unit tests that never mount the router) [`key_from`]
/// over the environment, else a random per-process key (links then stop working on restart,
/// which beats having no key).
fn url_key() -> &'static [u8] {
    if let Some(k) = INSTALLED_KEY.get() {
        return k;
    }
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    KEY.get_or_init(|| {
        key_from(std::env::var("DATES_URL_KEY").ok(), std::env::var("PASETO_KEY").ok()).unwrap_or_else(|| {
            tracing::warn!("neither DATES_URL_KEY nor PASETO_KEY is set: signed Dates links use a random key");
            let mut k = vec![0u8; 32];
            rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut k);
            k
        })
    })
}

/// HMAC-SHA256 (RFC 2104) built from plain SHA-256.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 {
        ipad[i] ^= block[i];
        opad[i] ^= block[i];
    }
    let inner = Sha256::new().chain_update(ipad).chain_update(msg).finalize();
    Sha256::new().chain_update(opad).chain_update(inner).finalize().into()
}

use crate::jar::common::hex;

fn mac(key: &[u8], path: &str, exp: i64) -> String {
    hex(&hmac_sha256(key, format!("{path}\n{exp}").as_bytes()))
}

fn sign_with(key: &[u8], path: &str, exp: i64) -> String {
    let sep = if path.contains('?') { '&' } else { '?' };
    format!("{path}{sep}exp={exp}&sig={}", mac(key, path, exp))
}

fn verify_with(key: &[u8], path: &str, exp: i64, sig: &str, now: i64) -> bool {
    now <= exp && crate::jar::common::same(mac(key, path, exp).as_bytes(), sig.as_bytes())
}

/// `path?exp=..&sig=..`, good for `ttl_secs`. `path` may already carry a query (`?who=1`), in
/// which case `exp` and `sig` are appended with `&` and the query is part of what's signed.
pub fn sign(path: &str, ttl_secs: i64) -> String {
    sign_with(url_key(), path, unix_now() + ttl_secs)
}

/// When a link asked for now, good for at least `ttl` seconds, ends: the same moment for everyone who asks within the same step
/// (half its life, a day at most).
fn steady_end(now: i64, ttl: i64) -> i64 {
    let step = (ttl / 2).clamp(1, 24 * 3600);
    let end = now + ttl;
    end + (step - end.rem_euclid(step)) % step
}

/// Like [`sign`], for pictures: the link does not change with every second it is asked for, so a page that refreshes keeps the
/// photos the browser already has instead of fetching every one again. It lives up to a step longer than `ttl_secs`.
pub fn sign_steady(path: &str, ttl_secs: i64) -> String {
    sign_with(url_key(), path, steady_end(unix_now(), ttl_secs))
}

/// Is `sig` the signature [`sign`] made for exactly this `path` and `exp`, and not yet expired?
/// Pass the same `path` (including any query that was signed) that was given to `sign`.
pub fn verify(path: &str, exp: i64, sig: &str) -> bool {
    verify_with(url_key(), path, exp, sig, unix_now())
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_url_key_wins_and_rotating_the_login_key_leaves_it_alone() {
        let with_dates = key_from(Some("links-secret".into()), Some("login-secret".into())).unwrap();
        assert_eq!(with_dates, b"links-secret");
        // Rotating the login key must not touch links signed with the dedicated key.
        assert_eq!(key_from(Some("links-secret".into()), Some("another-login-secret".into())).unwrap(), with_dates);
    }

    #[test]
    fn a_picture_link_keeps_its_end_for_a_step_and_never_lives_shorter_than_asked() {
        const DAY: i64 = 24 * 3600;
        for (ttl, step) in [(7 * DAY, DAY), (3600, 1800)] {
            let start = 1_797_955_200 / step * step;
            let ends: std::collections::BTreeSet<i64> = (1..=step).step_by(97).map(|s| super::steady_end(start + s, ttl)).collect();
            assert_eq!(ends.len(), 1, "one link for the whole step");
            for now in [start, start + 1, start + step - 1, start + step] {
                let left = super::steady_end(now, ttl) - now;
                assert!((ttl..ttl + step).contains(&left), "{left} of {ttl}");
            }
        }
    }

    #[test]
    fn without_a_dates_key_it_derives_from_the_login_key_so_rotating_that_breaks_links() {
        let a = key_from(None, Some("login-secret".into())).unwrap();
        let b = key_from(None, Some("another-login-secret".into())).unwrap();
        assert_eq!(a, Sha256::digest(b"login-secret").to_vec());
        assert_ne!(a, b);
        assert_ne!(a, b"login-secret", "the login key itself is never used as the signing key");
    }

    #[test]
    fn a_hex_dates_key_pins_the_key_derived_from_the_login_key() {
        let derived = key_from(None, Some("login-secret".into())).unwrap();
        let hex: String = hex(&derived);
        let pinned = key_from(Some(format!("hex:{hex}")), Some("rotated-login-secret".into())).unwrap();
        assert_eq!(pinned, derived, "links signed before the rotation still verify");
        // Not valid hex: used as plain text rather than silently becoming no key.
        assert_eq!(key_from(Some("hex:zz".into()), None).unwrap(), b"hex:zz");
    }

    #[test]
    fn blank_keys_count_as_unset_and_no_key_at_all_is_none() {
        assert_eq!(key_from(Some(String::new()), Some("login-secret".into())).unwrap(), Sha256::digest(b"login-secret").to_vec());
        assert!(key_from(Some(String::new()), Some(String::new())).is_none());
        assert!(key_from(None, None).is_none());
    }

    use super::*;
    use crate::jar::picker::Duration;

    #[test]
    fn maps_links_search_by_name_and_fall_back_to_coordinates() {
        let place = slip_place("Seasonal Tastes, The Westin Mumbai Garden City", "Goregaon East");
        assert_eq!(
            maps_link(&place, Some((19.1706, 72.8598))).unwrap(),
            "https://www.google.com/maps/search/?api=1&query=Seasonal%20Tastes%2C%20The%20Westin%20Mumbai%20Garden%20City%2C%20Goregaon%20East"
        );
        // An area already in the venue text isn't repeated; an area alone still works.
        assert_eq!(slip_place("Blue Tokai, Goregaon East", "Goregaon East"), "Blue Tokai, Goregaon East");
        assert_eq!(slip_place("", "Fort"), "Fort");
        // No name at all: the pin is all there is. Nothing at all: no link.
        assert_eq!(maps_link("", Some((19.1, 72.8))).unwrap(), "https://www.google.com/maps/search/?api=1&query=19.1,72.8");
        assert_eq!(maps_link("", None), None);
    }

    #[test]
    fn a_date_far_from_both_of_us_takes_most_of_the_day() {
        let mut cfg = Ctx::for_tests();
        cfg.people = [("Asha".into(), Some((19.0, 73.05))), ("Mira".into(), Some((19.28, 72.87)))];
        let a = Activity { setting: "local".into(), lat: Some(19.136), lng: Some(72.83), duration: "short".into(), ..Default::default() };
        let [ulwe, mira] = travel_minutes(&cfg, &a);
        assert!(ulwe.unwrap() > 60 && mira.unwrap() > 30, "{ulwe:?} {mira:?}");
        let door = door_minutes(&cfg, &a).unwrap();
        assert_eq!(door, a.minutes() + 2 * ulwe.unwrap().max(mira.unwrap()));
        assert!(Duration::of_minutes(door) > Duration::Short, "two hours in Andheri isn't a couple of hours: {door}");
        // At home together, one of us comes over; long distance, nobody travels.
        let home = Activity { setting: "home".into(), ..a.clone() };
        assert!(travel_minutes(&cfg, &home).contains(&Some(0)));
        let apart = Activity { setting: "apart".into(), ..a };
        assert_eq!(door_minutes(&cfg, &apart), None);
    }

    #[test]
    fn labels_planned_times() {
        assert_eq!(planned_label("2026-10-18 19:00 0"), "Sun 18 Oct, 7:00 pm");
        assert_eq!(planned_label("2026-01-03 00:05 6"), "Sat 3 Jan, 12:05 am");
        assert_eq!(planned_label("garbage"), "");
        assert_eq!(planned_input("2026-10-18 19:00 0"), "2026-10-18T19:00");
    }

    #[test]
    fn encodes_for_whatsapp_links() {
        assert_eq!(url_encode("Cat café & chai\n"), "Cat%20caf%C3%A9%20%26%20chai%0A");
    }

    #[test]
    fn parses_datetime_local() {
        assert_eq!(parse_local("2026-11-02T19:00").as_deref(), Some("2026-11-02 19:00"));
        assert_eq!(parse_local(" 2026-11-02 19:00:00 ").as_deref(), Some("2026-11-02 19:00"));
        assert_eq!(parse_local(""), None);
        assert_eq!(parse_local("2026-11-02"), None);
        assert_eq!(parse_local("2026/11/02T19:00"), None);
        assert_eq!(parse_local("2026-11-02T1é:00"), None);
    }

    #[test]
    fn hmac_matches_the_rfc_4231_vectors() {
        // Test case 1.
        assert_eq!(
            hex(&hmac_sha256(&[0x0b; 20], b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // Test case 6: a key longer than the block size is hashed first.
        assert_eq!(
            hex(&hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn signed_links_verify_until_they_expire() {
        let key = b"test key";
        let url = sign_with(key, "/api/dates/history/5/invite.ics?who=1", 2_000);
        assert!(url.starts_with("/api/dates/history/5/invite.ics?who=1&exp=2000&sig="), "{url}");
        let sig = url.rsplit("sig=").next().unwrap();
        assert!(verify_with(key, "/api/dates/history/5/invite.ics?who=1", 2_000, sig, 1_999));
        assert!(verify_with(key, "/api/dates/history/5/invite.ics?who=1", 2_000, sig, 2_000));
        assert!(!verify_with(key, "/api/dates/history/5/invite.ics?who=1", 2_000, sig, 2_001), "expired");
        // Without a query the first separator is `?`.
        assert!(sign_with(key, "/p", 1).starts_with("/p?exp=1&sig="));
    }

    #[test]
    fn tampering_breaks_the_signature() {
        let key = b"test key";
        let path = "/api/dates/history/5/invite.ics?who=1";
        let sig = mac(key, path, 2_000);
        assert!(verify_with(key, path, 2_000, &sig, 0));
        assert!(!verify_with(key, "/api/dates/history/6/invite.ics?who=1", 2_000, &sig, 0), "other path");
        assert!(!verify_with(key, "/api/dates/history/5/invite.ics?who=0", 2_000, &sig, 0), "other viewer");
        assert!(!verify_with(key, path, 9_999, &sig, 0), "longer life");
        assert!(!verify_with(b"other key", path, 2_000, &sig, 0), "other key");
        let mut bad = sig.clone();
        bad.replace_range(..1, if sig.starts_with('0') { "1" } else { "0" });
        assert!(!verify_with(key, path, 2_000, &bad, 0), "flipped digit");
        assert!(!verify_with(key, path, 2_000, &sig[..sig.len() - 1], 0), "truncated");
        assert!(!verify_with(key, path, 2_000, "", 0), "empty");
        assert!(!verify_with(key, path, 2_000, &format!("{sig}00"), 0), "padded");
        assert!(!verify_with(key, "/a\n1", 1, &mac(key, "/a", 11), 0), "exp can't be smuggled into the path");
    }

    #[test]
    fn the_process_key_signs_and_verifies() {
        let url = sign("/api/dates/nights/3/photo?v=7", 60);
        let (path, rest) = url.split_once("&exp=").unwrap();
        let (exp, sig) = rest.split_once("&sig=").unwrap();
        assert!(verify(path, exp.parse().unwrap(), sig));
        assert!(!verify(path, exp.parse::<i64>().unwrap() + 1, sig));
        let past = sign("/x", -5);
        let (exp, sig) = past.split_once("?exp=").unwrap().1.split_once("&sig=").unwrap();
        assert!(!verify("/x", exp.parse().unwrap(), sig), "already expired");
    }
}
