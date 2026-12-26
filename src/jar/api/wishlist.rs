//! Slips: the wishlist page, the add/edit form, archive/restore/delete, "Not for me" undone, and
//! planning a slip straight to a day. A slip that isn't ours is a 404 everywhere.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use super::{
    dayplan, duration_opts, envelope, flex, go, joy, learned, parse_local, planned_label, ActivityView, AppError, Go, Joy,
    Me, Opt,
};
use crate::{
    jar::common::not_found,
    jar::{
        ctx::{parse_latlng, Ctx},
        db::{self, Activity, ActivityInput},
        hours::Hours,
        picker::{self, Duration, ENERGIES, SETTINGS},
    },
    state::AppState,
};

use crate::jar::common::User;

/// Where Joy's `/wishlist` went.
const SLIPS: &str = "/joy/slips";

#[derive(Debug, Serialize)]
pub struct Group {
    pub key: String,
    pub label: String,
    pub items: Vec<ActivityView>,
}

/// `GET /slips`
#[derive(Debug, Serialize)]
pub struct WishlistView {
    pub me_name: String,
    pub groups: Vec<Group>,
    pub archived: Vec<ActivityView>,
    pub total: usize,
}

pub async fn page(State(s): State<AppState>, j: Joy) -> Result<Json<WishlistView>, AppError> {
    let (db, couple, ctx) = (&s.db, j.couple.as_str(), &j.ctx);
    // A slip with a surprise still sealed from us is not ours to see yet.
    let sealed = db::sealed_ids(db, couple, Some(j.who)).await?;
    let mut active = db::list(db, couple, false).await?;
    active.retain(|a| !sealed.contains(&a.id));
    let pairs = db::pairs(db, couple).await?;
    let learned = learned(db, couple).await?;
    let view = |a: &Activity| {
        let mut v = ActivityView::new(ctx, a, &learned);
        v.pairs = pairs
            .iter()
            .filter_map(|&(x, y)| if x == a.id { Some(y) } else if y == a.id { Some(x) } else { None })
            .filter_map(|other| active.iter().find(|o| o.id == other))
            .map(|o| ctx.personalize(&o.title))
            .collect();
        v
    };
    let groups = SETTINGS
        .iter()
        .map(|(key, label)| Group {
            key: (*key).into(),
            label: (*label).into(),
            items: active.iter().filter(|a| a.setting == *key).map(view).collect(),
        })
        .filter(|g| !g.items.is_empty())
        .collect();
    let archived = db::list(db, couple, true)
        .await?
        .iter()
        .filter(|a| !sealed.contains(&a.id))
        .map(|a| ActivityView::new(ctx, a, &learned))
        .collect();
    Ok(Json(WishlistView { me_name: me_name(&j), groups, archived, total: active.len() }))
}

// ── plan it straight from a slip ───────────────────────────────────────────

/// What `POST /slips/{id}/plan` answers with.
#[derive(Debug, Serialize)]
pub struct SlipPlanned {
    pub title: String,
    /// "Mon 2 Nov, 7:00 pm".
    pub label: String,
    /// Signed link to the calendar invite.
    pub ics_url: String,
    /// The other one of us ("Mira").
    pub partner: String,
    pub wa_url: String,
    pub share_text: String,
    pub history_id: i64,
    /// Where Joy's non-htmx redirect went: the kept date in the Kept page.
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub struct PlanForm {
    /// From `<input type="datetime-local">`: "2026-11-02T19:00".
    #[serde(default, deserialize_with = "flex")]
    pub at: String,
    /// What it is expected to cost this time ("7000"); blank uses the slip's estimate.
    #[serde(default, deserialize_with = "flex")]
    pub cost: String,
}

/// A slip of ours, or a 404: also when it is a sealed surprise the other partner drew for this
/// viewer, so it can't be opened, changed or even confirmed to exist (a 403 would give it away).
async fn mine(db: &SqlitePool, j: &Joy, id: i64) -> Result<Activity, AppError> {
    super::slip(db, &j.couple, j.who, id).await
}

/// Keep a slip as a date at a time we choose, without drawing it from the jar.
pub async fn plan(
    State(s): State<AppState>,
    j: Joy,
    Path(id): Path<i64>,
    body: Option<Json<PlanForm>>,
) -> Result<Json<SlipPlanned>, AppError> {
    let f = body.map(|j| j.0).unwrap_or(PlanForm { at: String::new(), cost: String::new() });
    let (db, couple, ctx) = (&s.db, j.couple.as_str(), &j.ctx);
    // Only a slip that could be drawn can be planned: not archived or sealed.
    let Some(a) = db::drawable_get(db, couple, j.who, id).await? else { return Err(not_found("No such slip")) };
    let Some(local) = parse_local(&f.at) else {
        return Err(crate::jar::common::unprocessable("Pick a day and a time."));
    };
    let learned = learned(db, couple).await?;
    // Blank: what the slip shows, adjusted for how your dates usually go (the jar's own figure).
    let cost = super::history::planned_cost(ctx, &f.cost)?.unwrap_or_else(|| a.effective_cost(learned.cost));
    let who = Some(j.who);
    let hid = db::accept(db, couple, id, who, false).await?;
    db::set_planned(db, couple, &[hid], Some(&local), ctx.offset_minutes).await?;
    db::set_planned_cost(db, couple, hid, cost).await?;
    let row = db::history_row(db, couple, hid, ctx.offset_minutes).await?;
    let label = row.and_then(|r| r.planned_local).as_deref().map(planned_label).unwrap_or_default();
    let view = ActivityView::new(ctx, &a, &learned);
    let share = envelope::wa_text(ctx, &db::date_token(db, couple, hid).await?, &format!("It's a date, {label}! Open the envelope:"));
    Ok(Json(SlipPlanned {
        title: view.title,
        label,
        ics_url: dayplan::ics_url(hid, who),
        partner: Me::new(ctx, who).partner,
        wa_url: envelope::wa_url(&share),
        share_text: share,
        history_id: hid,
        to: format!("/joy/kept#k{hid}"),
    }))
}

// ── the add/edit form ──────────────────────────────────────────────────────

/// The add/edit form (Joy's `activity_form.html`): `GET /slips/new`, `GET /slips/{id}`, and what
/// a refused save answers with (status 422, `error` set).
#[derive(Debug, Serialize)]
pub struct FormView {
    pub id: Option<i64>,
    pub title: String,
    pub notes: String,
    pub est_cost: String,
    pub venue: String,
    pub area: String,
    pub location: String,
    pub tags: String,
    pub currency: String,
    /// "Rohit & Neha", signed on the slip.
    pub couple: String,
    pub error: String,
    pub settings: Vec<Opt>,
    pub durations: Vec<Opt>,
    pub energies: Vec<Opt>,
    pub people: Vec<Opt>,
    /// Every other slip in the jar, ticked if it pairs with this one.
    pub pair_opts: Vec<Opt>,
    pub me_name: String,
    /// Weekdays (value "mon"…, label "Mon"…), ticked if it's closed then.
    pub closed_opts: Vec<Opt>,
    /// Months for the season pickers; `selected` marks the current from/to.
    pub season_from_opts: Vec<Opt>,
    pub season_to_opts: Vec<Opt>,
    pub hours: String,
    /// "Open 12:00 pm – 11:30 pm" style preview of `hours` for today, or empty.
    pub hours_today: String,
    pub best_times: Vec<Opt>,
    pub minutes: String,
    pub bookings: Vec<Opt>,
    pub book_ahead_days: String,
    pub covers: Vec<Opt>,
    pub cover_unknown: bool,
    pub bring: String,
    pub station: String,
    pub station_walk_min: String,
    pub url: String,
    /// Open "More details" when any of them is filled in or wrong.
    pub details_open: bool,
}

async fn form(db: &SqlitePool, j: &Joy, id: Option<i64>, i: &ActivityInput, error: &str) -> Result<FormView, AppError> {
    let ctx = &j.ctx;
    let mut pair_opts = db::visible_list(db, &j.couple, Some(j.who))
        .await?
        .iter()
        .filter(|o| Some(o.id) != id)
        .map(|o| Opt { value: o.id.to_string(), label: ctx.personalize(&o.title), selected: i.pairs.contains(&o.id) })
        .collect::<Vec<_>>();
    // Current pairs first, so they're visible without scrolling.
    pair_opts.sort_by_key(|o| !o.selected);
    let people = ctx.people.iter().map(|(n, _)| (n.as_str(), n.as_str()));
    Ok(FormView {
        id,
        title: i.title.clone(),
        notes: i.notes.clone(),
        est_cost: if id.is_none() && i.est_cost == 0 && i.title.is_empty() { String::new() } else { crate::validate::plain_rupees(i.est_cost) },
        venue: i.venue.clone(),
        area: i.area.clone(),
        location: i.location.clone(),
        tags: i.tags.clone(),
        currency: ctx.currency.clone(),
        couple: format!("{} & {}", ctx.people[0].0, ctx.people[1].0),
        error: error.into(),
        settings: Opt::list(SETTINGS, std::slice::from_ref(&i.setting)),
        durations: duration_opts(&i.duration),
        energies: Opt::list(ENERGIES, std::slice::from_ref(&i.energy)),
        people: {
            let mut p = Opt::list(people, std::slice::from_ref(&i.added_by));
            // Keep an author we don't know (e.g. imported "list") instead of silently overwriting it.
            if !i.added_by.is_empty() && !p.iter().any(|o| o.selected) {
                let label = if i.added_by == "list" { "Both of us".into() } else { i.added_by.clone() };
                p.push(Opt { value: i.added_by.clone(), label, selected: true });
            }
            p
        },
        pair_opts,
        me_name: me_name(j),
        closed_opts: picker::WEEKDAYS
            .iter()
            .map(|(k, name)| Opt { value: (*k).into(), label: name[..3].into(), selected: i.closed.iter().any(|c| c == k) })
            .collect(),
        season_from_opts: month_opts(&i.season_from),
        season_to_opts: month_opts(&i.season_to),
        hours: i.hours.clone(),
        hours_today: match Hours::parse(&i.hours) {
            Some(h) => h.label(db::local_today(ctx.today).2),
            None => String::new(),
        },
        best_times: Opt::list(db::BEST_TIMES, std::slice::from_ref(&i.best_time)),
        minutes: i.minutes.clone(),
        bookings: Opt::list(db::BOOKINGS, std::slice::from_ref(&i.booking)),
        book_ahead_days: i.book_ahead_days.clone(),
        covers: Opt::list(db::COVERS, std::slice::from_ref(&i.cover)),
        cover_unknown: !db::COVERS.iter().any(|(k, _)| *k == i.cover),
        bring: i.bring.clone(),
        station: i.station.clone(),
        station_walk_min: i.station_walk_min.clone(),
        url: i.url.clone(),
        details_open: error.contains("Hours")
            || [&i.hours, &i.best_time, &i.minutes, &i.booking, &i.bring, &i.station, &i.url].iter().any(|v| !v.trim().is_empty()),
    })
}

fn month_opts(selected: &str) -> Vec<Opt> {
    (1..=12)
        .map(|m: usize| Opt {
            value: m.to_string(),
            label: picker::MONTHS_SHORT[m - 1].into(),
            selected: selected == m.to_string(),
        })
        .collect()
}

/// What a saved slip answers with: where to go, and what was filled in on the way.
#[derive(Debug, Serialize)]
pub struct SlipSaved {
    pub ok: bool,
    pub to: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filled: Vec<String>,
}

/// The JSON body of `POST /slips` and `POST /slips/{id}`. Converted to Joy's [`ActivityInput`].
#[derive(Debug, Default, Deserialize)]
pub struct SlipBody {
    pub title: String,
    /// "Save anyway": the title is the same as another slip's and that is fine.
    #[serde(default)]
    pub allow_duplicate: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default, deserialize_with = "flex")]
    pub est_cost: String,
    pub setting: String,
    pub duration: String,
    #[serde(default)]
    pub venue: String,
    #[serde(default)]
    pub area: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub energy: String,
    #[serde(default)]
    pub added_by: String,
    /// Ids of slips this one pairs well with.
    #[serde(default)]
    pub pairs: Vec<i64>,
    /// Weekday keys it's closed on ("mon", …).
    #[serde(default)]
    pub closed: Vec<String>,
    #[serde(default, deserialize_with = "flex")]
    pub season_from: String,
    #[serde(default, deserialize_with = "flex")]
    pub season_to: String,
    #[serde(default)]
    pub hours: String,
    #[serde(default)]
    pub best_time: String,
    #[serde(default, deserialize_with = "flex")]
    pub minutes: String,
    #[serde(default)]
    pub booking: String,
    #[serde(default, deserialize_with = "flex")]
    pub book_ahead_days: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub bring: String,
    #[serde(default)]
    pub station: String,
    #[serde(default, deserialize_with = "flex")]
    pub station_walk_min: String,
    #[serde(default)]
    pub url: String,
}

impl SlipBody {
    /// Joy's form model. A cost that isn't a whole number is refused later, by [`save`].
    fn input(self) -> (ActivityInput, bool) {
        let cost = self.est_cost.trim();
        let (est_cost, cost_ok) = if cost.is_empty() {
            (0, true)
        } else {
            match crate::validate::paise_from_text(cost) {
                Ok(c) => (c, true),
                Err(_) => (0, false),
            }
        };
        (
            ActivityInput {
                title: self.title,
                notes: self.notes,
                est_cost,
                setting: self.setting,
                duration: self.duration,
                venue: self.venue,
                area: self.area,
                location: self.location,
                tags: self.tags,
                energy: if self.energy.is_empty() { "med".into() } else { self.energy },
                added_by: self.added_by,
                pairs: self.pairs,
                closed: self.closed,
                season_from: self.season_from,
                season_to: self.season_to,
                hours: self.hours,
                best_time: self.best_time,
                minutes: self.minutes,
                booking: self.booking,
                book_ahead_days: self.book_ahead_days,
                cover: self.cover,
                bring: self.bring,
                station: self.station,
                station_walk_min: self.station_walk_min,
                url: self.url,
            },
            cost_ok,
        )
    }
}

fn input_from(ctx: &Ctx, a: &Activity) -> ActivityInput {
    ActivityInput {
        title: ctx.personalize(&a.title),
        notes: ctx.personalize(&a.notes),
        est_cost: a.est_cost,
        setting: a.setting.clone(),
        duration: a.duration.clone(),
        venue: a.venue.clone(),
        area: a.area.clone(),
        location: a.latlng().map(|(lat, lng)| format!("{lat}, {lng}")).unwrap_or_default(),
        tags: a.tags.replace(',', ", "),
        energy: a.energy.clone(),
        added_by: a.added_by.clone(),
        pairs: vec![],
        closed: a.closed_days.split(',').filter(|d| !d.is_empty()).map(str::to_string).collect(),
        season_from: a.season().map(|s| s.0.to_string()).unwrap_or_default(),
        season_to: a.season().map(|s| s.1.to_string()).unwrap_or_default(),
        hours: a.hours.clone(),
        best_time: a.best_time.clone(),
        minutes: a.minutes.map(|m| m.to_string()).unwrap_or_default(),
        booking: a.booking.clone(),
        book_ahead_days: a.book_ahead_days.map(|m| m.to_string()).unwrap_or_default(),
        cover: a.cover.clone(),
        bring: a.bring.clone(),
        station: a.station.clone(),
        station_walk_min: a.station_walk_min.map(|m| m.to_string()).unwrap_or_default(),
        url: a.url.clone(),
    }
}

/// `GET /slips/new`: a blank form.
pub async fn new(State(s): State<AppState>, j: Joy) -> Result<Json<FormView>, AppError> {
    let blank = ActivityInput {
        setting: "local".into(),
        duration: "short".into(),
        energy: "med".into(),
        // Signed by whoever is writing it.
        added_by: j.ctx.people[j.who].0.clone(),
        ..Default::default()
    };
    Ok(Json(form(&s.db, &j, None, &blank, "").await?))
}

/// `GET /slips/{id}`: the form filled in with that slip.
pub async fn edit(State(s): State<AppState>, j: Joy, Path(id): Path<i64>) -> Result<Json<FormView>, AppError> {
    let a = mine(&s.db, &j, id).await?;
    let mut input = input_from(&j.ctx, &a);
    input.pairs = db::partners(&s.db, &j.couple, id).await?.iter().map(|p| p.id).collect();
    Ok(Json(form(&s.db, &j, Some(id), &input, "").await?))
}

/// What is wrong with a slip as typed, in words for the form; empty when it can be saved. The first
/// problem found is the one reported. `cost_ok`: the cost field was a whole number; `latlng`: the
/// location, if it parsed.
fn slip_error(i: &ActivityInput, cost_ok: bool, latlng: Option<(f64, f64)>) -> &'static str {
    if i.title.trim().is_empty() {
        "Give it a name."
    } else if i.title.trim().chars().count() > db::MAX_TITLE {
        "That name is too long: keep it under 120 characters."
    } else if i.venue.trim().chars().count() > db::MAX_PLACE {
        "That place is too long: keep it under 120 characters."
    } else if i.area.trim().chars().count() > db::MAX_PLACE {
        "That area is too long: keep it under 120 characters."
    } else if i.notes.trim().chars().count() > db::MAX_NOTES {
        "Those notes are too long: keep them under 2,000 characters."
    } else if !db::tags_fit(&i.tags) {
        "Use at most 12 tags of up to 24 characters each."
    } else if !db::url_ok(&i.url) {
        "That link should start with http:// or https:// and have no spaces."
    } else if !ENERGIES.iter().any(|(k, _)| *k == i.energy) {
        "Pick an energy: low, medium or high."
    } else if !cost_ok {
        "The cost should be a whole number."
    } else if !i.location.trim().is_empty() && latlng.is_none() {
        "Location should look like “19.13, 72.81”. Leave it blank for at-home plans."
    } else if !i.hours.trim().is_empty() && Hours::parse(&i.hours).is_none() {
        "Hours should look like “tue-sun 12:00-23:30”, with a “;” between different days."
    } else if Duration::parse(&i.duration).is_none() || !SETTINGS.iter().any(|(k, _)| *k == i.setting) {
        "Pick a setting and duration."
    } else {
        ""
    }
}

async fn save(s: AppState, user_id: String, id: Option<i64>, body: SlipBody) -> Result<Response, AppError> {
    let j = joy(&s, &user_id).await?;
    if let Some(id) = id {
        mine(&s.db, &j, id).await?;
    }
    let allow_duplicate = body.allow_duplicate;
    let (i, cost_ok) = body.input();
    let latlng = parse_latlng(&i.location);
    let error = slip_error(&i, cost_ok, latlng);
    let dup = if error.is_empty() && !allow_duplicate { db::duplicate_of(&s.db, &j.couple, Some(j.who), &i.title, id).await? } else { None };
    let error = if dup.is_some() { "A slip like this is already in the jar. Save it anyway?" } else { error };
    if !error.is_empty() {
        let view = form(&s.db, &j, id, &i, error).await?;
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(view)).into_response());
    }
    let saved = db::save(&s.db, &j.couple, id, &i, latlng).await?;
    // Blanks the rest of the jar can answer are filled, and the note says what, so it can be undone by editing.
    let filled: Vec<String> = crate::jar::enrich::run_one(&s.db, &j.couple, Some(j.who), saved).await?.iter().map(|f| f.describe()).collect();
    Ok(Json(SlipSaved { ok: true, to: SLIPS.into(), filled }).into_response())
}

/// `POST /slips`
pub async fn create(State(s): State<AppState>, Extension((user_id, _)): User, Json(i): Json<SlipBody>) -> Result<Response, AppError> {
    save(s, user_id, None, i).await
}

/// `POST /slips/{id}`
pub async fn update(
    State(s): State<AppState>,
    Extension((user_id, _)): User,
    Path(id): Path<i64>,
    Json(i): Json<SlipBody>,
) -> Result<Response, AppError> {
    // `save` looks the slip up through `mine`, which answers 404 for one sealed from us.
    save(s, user_id, Some(id), i).await
}

/// A day we marked by hand (not drawn from the jar), with its one-off slip as it stands.
#[derive(Debug, Serialize)]
pub struct CustomDate {
    pub slip_id: i64,
    pub title: String,
    /// "YYYY-MM-DD" days it was kept on (usually one).
    pub kept_on: Vec<String>,
    /// The slip has been given its details (notes) already.
    pub dressed: bool,
    pub setting: String,
    pub venue: String,
    pub area: String,
    pub location: String,
    pub notes: String,
    pub tags: String,
    pub energy: String,
    pub duration: String,
    pub best_time: String,
    pub minutes: Option<i64>,
    pub cover: String,
    pub bring: String,
    pub station: String,
    pub url: String,
    pub est_cost_paise: i64,
}

/// `GET /custom`: days we marked by hand, so their slips can be filled in like any other.
pub async fn custom_list(State(s): State<AppState>, j: Joy) -> Result<Json<Vec<CustomDate>>, AppError> {
    let rows = db::custom_slips(&s.db, &j.couple, j.who, s.utc_offset_minutes).await?;
    Ok(Json(
        rows.into_iter()
            .map(|(a, days)| CustomDate {
                slip_id: a.id,
                kept_on: days.split(',').filter(|d| !d.is_empty()).map(str::to_string).collect(),
                dressed: !a.notes.trim().is_empty(),
                location: a.latlng().map(|(lat, lng)| format!("{lat}, {lng}")).unwrap_or_default(),
                title: a.title,
                setting: a.setting,
                venue: a.venue,
                area: a.area,
                notes: a.notes,
                tags: a.tags,
                energy: a.energy,
                duration: a.duration,
                best_time: a.best_time,
                minutes: a.minutes,
                cover: a.cover,
                bring: a.bring,
                station: a.station,
                url: a.url,
                est_cost_paise: a.est_cost,
            })
            .collect(),
    ))
}

/// What may be added to a hand-marked day's slip. Every field is optional.
#[derive(Debug, Default, Deserialize)]
pub struct DressBody {
    /// A new name, only with `replace`.
    #[serde(default)]
    pub title: String,
    /// Write over what is there, instead of filling blanks only. A field left out stays as it is.
    #[serde(default)]
    pub replace: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub venue: String,
    #[serde(default)]
    pub area: String,
    /// "19.13, 72.81"
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub energy: String,
    #[serde(default)]
    pub duration: String,
    #[serde(default)]
    pub best_time: String,
    #[serde(default, deserialize_with = "flex")]
    pub minutes: String,
    #[serde(default)]
    pub hours: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub bring: String,
    #[serde(default)]
    pub station: String,
    #[serde(default, deserialize_with = "flex")]
    pub station_walk_min: String,
    #[serde(default)]
    pub url: String,
    /// Also put it in the jar, so it can be drawn again.
    #[serde(default)]
    pub in_jar: bool,
}

#[derive(Debug, Serialize)]
pub struct Dressed {
    pub ok: bool,
    /// Fields that were blank and are now filled.
    pub filled: Vec<&'static str>,
    /// Fields that said something else before (only with `replace`, or the first time for energy and duration).
    pub changed: Vec<&'static str>,
    /// Fields sent that already had a value, so were left alone.
    pub kept: Vec<&'static str>,
    pub in_jar: bool,
    /// What the rest of the jar filled in on top (best time, hours…).
    pub also: Vec<String>,
}

/// What a dress or a merge did to each field.
#[derive(Default)]
struct Fills {
    filled: Vec<&'static str>,
    changed: Vec<&'static str>,
    kept: Vec<&'static str>,
}

impl Fills {
    /// `dst` takes `src` when `src` says something and `dst` is empty, or `replace` is on.
    fn put(&mut self, name: &'static str, dst: &mut String, src: &str, replace: bool) {
        let src = src.trim();
        if src.is_empty() || dst.trim() == src {
            return;
        }
        let list = if dst.trim().is_empty() {
            &mut self.filled
        } else if replace {
            &mut self.changed
        } else {
            return self.kept.push(name);
        };
        list.push(name);
        *dst = src.to_string();
    }
}

/// The slip of a hand-marked day as it is stored, ready to change. Any other slip is refused.
async fn custom_input(s: &AppState, j: &Joy, id: i64) -> Result<ActivityInput, AppError> {
    let a = mine(&s.db, j, id).await?;
    if !db::is_custom(&s.db, &j.couple, id).await? {
        return Err(crate::jar::common::unprocessable("That slip wasn't a day marked by hand; edit it from Slips instead."));
    }
    let mut i = stored_input(&j.ctx, &a);
    i.pairs = db::partners(&s.db, &j.couple, id).await?.iter().map(|p| p.id).collect();
    Ok(i)
}

/// `input_from` with the stored words, not the personalised ones, so they go back in as they were.
fn stored_input(ctx: &Ctx, a: &Activity) -> ActivityInput {
    ActivityInput { title: a.title.clone(), notes: a.notes.clone(), ..input_from(ctx, a) }
}

/// `POST /slips/{id}/dress`: give a hand-marked day's one-off slip the details a jar slip has, so
/// it reads as well as one. Only blanks are filled, unless `replace` says to write over what is there
/// (a new title needs it). Energy and duration were placeholders on a hand-marked day, so they may be
/// set until the slip has notes. `in_jar` also makes it an ordinary slip in the jar.
pub async fn dress(
    State(s): State<AppState>,
    j: Joy,
    Path(id): Path<i64>,
    Json(b): Json<DressBody>,
) -> Result<Response, AppError> {
    let mut i = custom_input(&s, &j, id).await?;
    if !b.title.trim().is_empty() && !b.replace {
        return Err(crate::jar::common::unprocessable("A new title needs replace: true."));
    }
    let first = i.notes.trim().is_empty();
    let mut f = Fills::default();
    f.put("title", &mut i.title, &b.title, b.replace);
    let renamed = !f.changed.is_empty();
    fill_details(&mut f, &mut i, &b);
    for (name, dst, src) in [("energy", &mut i.energy, &b.energy), ("duration", &mut i.duration, &b.duration)] {
        let before = f.changed.len();
        f.put(name, dst, src, first || b.replace);
        // The first time it only takes the place of a placeholder, so it counts as filled.
        if first && f.changed.len() > before {
            f.changed.pop();
            f.filled.push(name);
        }
    }
    let latlng = parse_latlng(&i.location);
    let error = slip_error(&i, true, latlng);
    if !error.is_empty() {
        return Err(AppError(StatusCode::UNPROCESSABLE_ENTITY, error.into()));
    }
    if (b.in_jar || renamed) && db::duplicate_of(&s.db, &j.couple, Some(j.who), &i.title, Some(id)).await?.is_some() {
        return Err(crate::jar::common::unprocessable("A slip with this name is already in the jar: use another name, or merge that slip into this day."));
    }
    db::save(&s.db, &j.couple, Some(id), &i, latlng).await?;
    if b.in_jar {
        db::custom_to_jar(&s.db, &j.couple, id).await?;
    }
    dressed(&s, &j, id, f, b.in_jar).await
}

/// Every detail but the title, energy and duration, which have rules of their own.
fn fill_details(f: &mut Fills, i: &mut ActivityInput, b: &DressBody) {
    for (name, dst, src) in [
        ("notes", &mut i.notes, &b.notes),
        ("venue", &mut i.venue, &b.venue),
        ("area", &mut i.area, &b.area),
        ("location", &mut i.location, &b.location),
        ("tags", &mut i.tags, &b.tags),
        ("best_time", &mut i.best_time, &b.best_time),
        ("minutes", &mut i.minutes, &b.minutes),
        ("hours", &mut i.hours, &b.hours),
        ("cover", &mut i.cover, &b.cover),
        ("bring", &mut i.bring, &b.bring),
        ("station", &mut i.station, &b.station),
        ("station_walk_min", &mut i.station_walk_min, &b.station_walk_min),
        ("url", &mut i.url, &b.url),
    ] {
        f.put(name, dst, src, b.replace);
    }
}

async fn dressed(s: &AppState, j: &Joy, id: i64, f: Fills, in_jar: bool) -> Result<Response, AppError> {
    let also = crate::jar::enrich::run_one(&s.db, &j.couple, Some(j.who), id).await?.iter().map(|x| x.describe()).collect();
    Ok(Json(Dressed { ok: true, filled: f.filled, changed: f.changed, kept: f.kept, in_jar, also }).into_response())
}

#[derive(Debug, Deserialize)]
pub struct MergeBody {
    /// The jar slip that this day turned out to be.
    pub from: i64,
}

/// `POST /slips/{id}/merge`: a day marked by hand turned out to be a slip already in the jar. The day
/// keeps everything it says and takes the slip's details for its blanks; the slip is archived (never
/// deleted), so it is not drawn again. Asking twice changes nothing more.
pub async fn merge(State(s): State<AppState>, j: Joy, Path(id): Path<i64>, Json(b): Json<MergeBody>) -> Result<Response, AppError> {
    let mut i = custom_input(&s, &j, id).await?;
    // 404 for one sealed from us, like every other door to a slip.
    let from = mine(&s.db, &j, b.from).await?;
    if b.from == id || db::is_custom(&s.db, &j.couple, b.from).await? {
        return Err(crate::jar::common::unprocessable("Pick a slip from the jar to merge into this day."));
    }
    let o = stored_input(&j.ctx, &from);
    let details = DressBody {
        notes: o.notes,
        venue: o.venue,
        area: o.area,
        location: o.location,
        tags: o.tags,
        best_time: o.best_time,
        minutes: o.minutes,
        hours: o.hours,
        cover: o.cover,
        bring: o.bring,
        station: o.station,
        station_walk_min: o.station_walk_min,
        url: o.url,
        ..Default::default()
    };
    let mut f = Fills::default();
    fill_details(&mut f, &mut i, &details);
    let latlng = parse_latlng(&i.location);
    db::save(&s.db, &j.couple, Some(id), &i, latlng).await?;
    db::set_archived(&s.db, &j.couple, b.from, true).await?;
    dressed(&s, &j, id, f, false).await
}

/// `POST /slips/{id}/archive`
pub async fn archive(State(s): State<AppState>, j: Joy, Path(id): Path<i64>) -> Result<Json<Go>, AppError> {
    mine(&s.db, &j, id).await?;
    db::set_archived(&s.db, &j.couple, id, true).await?;
    Ok(go(SLIPS))
}

/// `GET /packs`: the starter packs, and how much of each this couple has.
pub async fn packs(State(s): State<AppState>, j: Joy) -> Result<Json<Vec<db::PackView>>, AppError> {
    Ok(Json(db::starter_packs(&s.db, &j.couple).await?))
}

#[derive(Deserialize)]
pub struct PackBody {
    pack: String,
}

#[derive(Serialize)]
pub struct PackAdded {
    pub added: u64,
}

/// `POST /packs/add`: put a starter pack's slips in the jar (the ones not already there).
pub async fn add_pack(State(s): State<AppState>, j: Joy, Json(b): Json<PackBody>) -> Result<Json<PackAdded>, AppError> {
    match db::add_pack(&s.db, &j.couple, &b.pack).await? {
        Some(added) => Ok(Json(PackAdded { added })),
        None => Err(not_found("No such starter pack")),
    }
}

/// `POST /slips/{id}/unshare`: the envelope link stops opening.
pub async fn unshare(State(s): State<AppState>, j: Joy, Path(id): Path<i64>) -> Result<Json<Go>, AppError> {
    mine(&s.db, &j, id).await?;
    db::unshare(&s.db, &j.couple, "joy_activities", id).await?;
    Ok(go(SLIPS))
}

/// `POST /slips/{id}/restore`
pub async fn restore(State(s): State<AppState>, j: Joy, Path(id): Path<i64>) -> Result<Json<Go>, AppError> {
    mine(&s.db, &j, id).await?;
    // A hand-added date's one-off slip has no place in the jar.
    if !db::restore_one(&s.db, &j.couple, id).await? {
        return Err(not_found("No such slip"));
    }
    Ok(go(SLIPS))
}

/// `POST /slips/restore-all`: every archived slip comes back into the jar.
pub async fn restore_all(State(s): State<AppState>, j: Joy) -> Result<Json<Go>, AppError> {
    db::restore_all_archived(&s.db, &j.couple).await?;
    Ok(go(SLIPS))
}

/// `POST /slips/{id}/delete`
pub async fn delete(State(s): State<AppState>, j: Joy, Path(id): Path<i64>) -> Result<Json<Go>, AppError> {
    mine(&s.db, &j, id).await?;
    // Archived rather than dropped when it has history (see `db::delete`); the answer is the same.
    db::delete(&s.db, &j.couple, id).await?;
    Ok(go(SLIPS))
}

fn me_name(j: &Joy) -> String {
    Me::new(&j.ctx, Some(j.who)).name
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slip that passes every check.
    fn good() -> ActivityInput {
        ActivityInput { title: "Sunset walk".into(), setting: "local".into(), duration: "short".into(), energy: "med".into(), ..Default::default() }
    }

    fn error_for(edit: impl FnOnce(&mut ActivityInput), cost_ok: bool) -> &'static str {
        let mut i = good();
        edit(&mut i);
        slip_error(&i, cost_ok, parse_latlng(&i.location))
    }

    #[test]
    fn a_good_slip_has_no_error() {
        assert_eq!(error_for(|_| {}, true), "");
    }

    #[test]
    fn each_mistake_gets_its_own_message() {
        let long = |n: usize| "x".repeat(n);
        let cases: Vec<(&str, Box<dyn FnOnce(&mut ActivityInput)>, bool, &str)> = vec![
            ("blank title", Box::new(|i| i.title = "   ".into()), true, "Give it a name."),
            ("long title", Box::new(move |i| i.title = long(db::MAX_TITLE + 1)), true, "That name is too long: keep it under 120 characters."),
            ("long venue", Box::new(move |i| i.venue = long(db::MAX_PLACE + 1)), true, "That place is too long: keep it under 120 characters."),
            ("long area", Box::new(move |i| i.area = long(db::MAX_PLACE + 1)), true, "That area is too long: keep it under 120 characters."),
            ("long notes", Box::new(move |i| i.notes = long(db::MAX_NOTES + 1)), true, "Those notes are too long: keep them under 2,000 characters."),
            ("too many tags", Box::new(|i| i.tags = (0..13).map(|n| format!("t{n}")).collect::<Vec<_>>().join(", ")), true, "Use at most 12 tags of up to 24 characters each."),
            ("bad link", Box::new(|i| i.url = "ftp://x".into()), true, "That link should start with http:// or https:// and have no spaces."),
            ("bad energy", Box::new(|i| i.energy = "wild".into()), true, "Pick an energy: low, medium or high."),
            ("cost not a number", Box::new(|_| {}), false, "The cost should be a whole number."),
            ("bad location", Box::new(|i| i.location = "somewhere".into()), true, "Location should look like “19.13, 72.81”. Leave it blank for at-home plans."),
            ("bad hours", Box::new(|i| i.hours = "whenever".into()), true, "Hours should look like “tue-sun 12:00-23:30”, with a “;” between different days."),
            ("bad duration", Box::new(|i| i.duration = "forever".into()), true, "Pick a setting and duration."),
            ("bad setting", Box::new(|i| i.setting = "moon".into()), true, "Pick a setting and duration."),
        ];
        for (what, edit, cost_ok, want) in cases {
            assert_eq!(error_for(edit, cost_ok), want, "{what}");
        }
    }

    #[test]
    fn limits_are_inclusive_and_blank_optionals_are_fine() {
        assert_eq!(error_for(|i| i.title = "x".repeat(db::MAX_TITLE), true), "");
        assert_eq!(error_for(|i| i.notes = "x".repeat(db::MAX_NOTES), true), "");
        assert_eq!(error_for(|i| { i.location = "19.13, 72.81".into(); i.hours = "tue-sun 12:00-23:30".into(); }, true), "");
        assert_eq!(error_for(|i| i.location = "  ".into(), true), "", "a blank location means an at-home plan");
    }

    #[test]
    fn the_first_problem_found_is_the_one_reported() {
        let both = |i: &mut ActivityInput| { i.title = String::new(); i.url = "nope".into(); i.energy = "wild".into(); };
        assert_eq!(error_for(both, false), "Give it a name.");
        let later = |i: &mut ActivityInput| { i.url = "nope".into(); i.energy = "wild".into(); };
        assert_eq!(error_for(later, false), "That link should start with http:// or https:// and have no spaces.");
        let last = |i: &mut ActivityInput| { i.energy = "wild".into(); i.hours = "whenever".into(); i.duration = "forever".into(); };
        assert_eq!(error_for(last, true), "Pick an energy: low, medium or high.");
    }

    /// A migrated database with one couple (`ua` first, `ub` second) and a slip of theirs.
    async fn couple_db() -> (SqlitePool, i64) {
        let db = crate::test_support::db().await;
        for u in ["ua", "ub"] {
            sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES (?, ?, 'x', 'user')")
                .bind(u)
                .bind(u)
                .execute(&db)
                .await
                .unwrap();
        }
        sqlx::query("INSERT INTO couples (couple_id, user_0, user_1) VALUES ('C', 'ua', 'ub')").execute(&db).await.unwrap();
        let input = ActivityInput {
            title: "Sunset walk".into(),
            est_cost: 500,
            setting: "local".into(),
            duration: "short".into(),
            energy: "med".into(),
            ..Default::default()
        };
        let id = db::save(&db, "C", None, &input, None).await.unwrap();
        (db, id)
    }

    fn ok<T>(r: Result<T, AppError>) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("handler failed: {}", e.1),
        }
    }

    fn state(db: SqlitePool) -> AppState {
        crate::test_support::state(db)
    }

    /// The Joy context a signed-in `user` gets, as the extractor builds it.
    async fn as_joy(db: &SqlitePool, user: &str) -> super::Joy {
        super::super::joy(&state(db.clone()), user).await.unwrap_or_else(|e| panic!("{}", e.1))
    }

    fn ids(groups: &[Group]) -> Vec<i64> {
        groups.iter().flat_map(|g| g.items.iter().map(|a| a.id)).collect()
    }

    #[tokio::test]
    async fn a_sealed_surprise_slip_is_hidden_from_the_partner_list() {
        let (db, id) = couple_db().await;
        // ua (slot 0) plans it as a surprise.
        db::accept(&db, "C", id, Some(0), true).await.unwrap();

        let planner = ok(page(State(state(db.clone())), as_joy(&db, "ua").await).await).0;
        assert_eq!(ids(&planner.groups), vec![id], "the creator still sees the slip");

        let partner = ok(page(State(state(db.clone())), as_joy(&db, "ub").await).await).0;
        assert!(ids(&partner.groups).is_empty(), "the partner doesn't see the sealed slip");
        assert_eq!(partner.total, 0);

        // Opening or changing it by id is a plain 404 for the partner, so its existence doesn't leak.
        let opened = edit(State(state(db.clone())), as_joy(&db, "ub").await, Path(id)).await;
        assert_eq!(opened.err().map(|e| e.0), Some(axum::http::StatusCode::NOT_FOUND));
        let deleted = delete(State(state(db.clone())), as_joy(&db, "ub").await, Path(id)).await;
        assert_eq!(deleted.err().map(|e| e.0), Some(axum::http::StatusCode::NOT_FOUND));
        assert!(edit(State(state(db.clone())), as_joy(&db, "ua").await, Path(id)).await.is_ok());
    }

    #[tokio::test]
    async fn deleting_a_slip_with_history_moves_it_to_archived() {
        let (db, id) = couple_db().await;
        db::accept(&db, "C", id, Some(0), false).await.unwrap();

        let res = ok(delete(State(state(db.clone())), as_joy(&db, "ua").await, Path(id)).await);
        assert_eq!(res.0.to, SLIPS);
        let view = ok(page(State(state(db.clone())), as_joy(&db, "ua").await).await).0;
        assert!(ids(&view.groups).is_empty(), "archived slips stay out of the slip list");
        assert_eq!(view.archived.iter().map(|a| a.id).collect::<Vec<_>>(), vec![id]);
    }

    /// The dress answer as JSON, or the refusal's status.
    async fn dress_as(db: &SqlitePool, user: &str, id: i64, b: DressBody) -> Result<serde_json::Value, StatusCode> {
        match dress(State(state(db.clone())), as_joy(db, user).await, Path(id), Json(b)).await {
            Ok(r) => Ok(serde_json::from_slice(&axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap()).unwrap()),
            Err(e) => Err(e.0),
        }
    }

    fn names(v: &serde_json::Value, k: &str) -> Vec<String> {
        v[k].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
    }

    #[tokio::test]
    async fn a_hand_marked_day_is_listed_and_dressed_filling_only_blanks() {
        let (db, slip) = couple_db().await;
        let id = db::keep_custom(&db, "C", Some(0), "The day we met", "Bandra", "local", "2026-11-20", None, 330).await.unwrap();
        let act: i64 = sqlx::query_scalar("SELECT activity_id FROM joy_history WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();

        let list = ok(custom_list(State(state(db.clone())), as_joy(&db, "ub").await).await).0;
        assert_eq!(list.len(), 1, "only the hand-marked day, not the jar slip");
        assert_eq!((list[0].slip_id, list[0].kept_on.clone(), list[0].dressed), (act, vec!["2026-11-20".to_string()], false));

        let first = DressBody {
            notes: "Coffee that turned into a walk to the sea.".into(),
            venue: "Somewhere else".into(),
            tags: "first, coffee".into(),
            energy: "low".into(),
            duration: "half_day".into(),
            best_time: "evening".into(),
            ..Default::default()
        };
        let d = dress_as(&db, "ua", act, first).await.unwrap();
        let filled = names(&d, "filled");
        assert!(["notes", "energy", "duration", "tags"].iter().all(|f| filled.iter().any(|x| x == f)), "{filled:?}");
        assert_eq!(names(&d, "kept"), vec!["venue"], "a place already typed is left alone");
        let a = db::get(&db, "C", act).await.unwrap().unwrap();
        assert_eq!((a.title.as_str(), a.venue.as_str(), a.energy.as_str(), a.duration.as_str()), ("The day we met", "Bandra", "low", "half_day"));
        assert!(a.tags.starts_with("first"), "tags are saved, in the jar's own words: {}", a.tags);

        // Once dressed, notes and the old placeholders are the couple's: a second pass changes nothing.
        let again = DressBody { notes: "Other words".into(), energy: "high".into(), ..Default::default() };
        let d = dress_as(&db, "ua", act, again).await.unwrap();
        assert!(names(&d, "filled").is_empty());
        let a = db::get(&db, "C", act).await.unwrap().unwrap();
        assert_eq!((a.notes.as_str(), a.energy.as_str()), ("Coffee that turned into a walk to the sea.", "low"));
        assert!(!db::list(&db, "C", false).await.unwrap().iter().any(|x| x.id == act), "still out of the jar");

        // A jar slip is edited from Slips, not here.
        let refused = dress_as(&db, "ua", slip, DressBody { notes: "x".into(), ..Default::default() }).await.unwrap_err();
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn a_hand_marked_day_can_be_edited_over_what_it_says() {
        let (db, _) = couple_db().await;
        let id = db::keep_custom(&db, "C", Some(0), "A date on 1 Nov", "Bandra", "local", "2026-11-01", None, 330).await.unwrap();
        let act: i64 = sqlx::query_scalar("SELECT activity_id FROM joy_history WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();
        dress_as(&db, "ua", act, DressBody { notes: "First words".into(), energy: "low".into(), ..Default::default() }).await.unwrap();

        // A new title without `replace` is refused, never dropped in silence.
        let e = dress_as(&db, "ua", act, DressBody { title: "Lights by the sea".into(), ..Default::default() }).await.unwrap_err();
        assert_eq!(e, StatusCode::UNPROCESSABLE_ENTITY);

        let b = DressBody { replace: true, title: "Lights by the sea".into(), notes: "Better words".into(), energy: "high".into(), area: "West".into(), ..Default::default() };
        let d = dress_as(&db, "ua", act, b).await.unwrap();
        assert_eq!(names(&d, "changed"), vec!["title", "notes", "energy"]);
        assert_eq!(names(&d, "filled"), vec!["area"]);
        assert!(names(&d, "kept").is_empty());
        let a = db::get(&db, "C", act).await.unwrap().unwrap();
        assert_eq!((a.title.as_str(), a.notes.as_str(), a.energy.as_str(), a.area.as_str()), ("Lights by the sea", "Better words", "high", "West"));
        assert_eq!(a.venue, "Bandra", "what was not sent stays");

        // A name the jar already has is refused, and nothing else of that edit is saved.
        let b = DressBody { replace: true, title: "sunset  WALK".into(), notes: "Lost?".into(), ..Default::default() };
        assert_eq!(dress_as(&db, "ua", act, b).await.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(db::get(&db, "C", act).await.unwrap().unwrap().notes, "Better words");
    }

    async fn merge_as(db: &SqlitePool, user: &str, id: i64, from: i64) -> Result<serde_json::Value, StatusCode> {
        match merge(State(state(db.clone())), as_joy(db, user).await, Path(id), Json(MergeBody { from })).await {
            Ok(r) => Ok(serde_json::from_slice(&axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap()).unwrap()),
            Err(e) => Err(e.0),
        }
    }

    #[tokio::test]
    async fn a_jar_slip_merges_into_the_day_it_turned_out_to_be() {
        let (db, slip) = couple_db().await;
        sqlx::query("UPDATE joy_activities SET notes = 'Go at dusk.', venue = 'The sea face', station = 'Bandra', bring = 'A shawl' WHERE id = ?").bind(slip).execute(&db).await.unwrap();
        let id = db::keep_custom(&db, "C", Some(0), "Our walk", "Bandra", "local", "2026-11-01", None, 330).await.unwrap();
        let act: i64 = sqlx::query_scalar("SELECT activity_id FROM joy_history WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();
        dress_as(&db, "ua", act, DressBody { notes: "What we did".into(), ..Default::default() }).await.unwrap();

        let d = merge_as(&db, "ua", act, slip).await.unwrap();
        let filled = names(&d, "filled");
        assert!(["station", "bring"].iter().all(|f| filled.iter().any(|x| x == f)), "{filled:?}");
        let a = db::get(&db, "C", act).await.unwrap().unwrap();
        assert_eq!((a.title.as_str(), a.notes.as_str(), a.venue.as_str()), ("Our walk", "What we did", "Bandra"), "the day keeps its own words");
        assert_eq!((a.station.as_str(), a.bring.as_str()), ("Bandra", "A shawl"));
        assert!(!db::list(&db, "C", false).await.unwrap().iter().any(|x| x.id == slip), "the slip is not drawn again");
        assert!(db::list(&db, "C", true).await.unwrap().iter().any(|x| x.id == slip), "archived, so it can come back");
        // Asking again changes nothing.
        assert!(names(&merge_as(&db, "ua", act, slip).await.unwrap(), "filled").is_empty());

        assert_eq!(merge_as(&db, "ua", act, act).await.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY, "not into itself");
        assert_eq!(merge_as(&db, "ua", slip, act).await.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY, "only into a hand-marked day");
    }

    #[tokio::test]
    async fn a_sealed_slip_cannot_be_merged_by_the_partner_it_is_for() {
        let (db, slip) = couple_db().await;
        let id = db::keep_custom(&db, "C", Some(1), "Our walk", "", "local", "2026-11-01", None, 330).await.unwrap();
        let act: i64 = sqlx::query_scalar("SELECT activity_id FROM joy_history WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();
        db::accept(&db, "C", slip, Some(0), true).await.unwrap();
        assert_eq!(merge_as(&db, "ub", act, slip).await.unwrap_err(), StatusCode::NOT_FOUND);
        assert!(!db::list(&db, "C", true).await.unwrap().iter().any(|x| x.id == slip), "and it is left where it was");
    }

    #[tokio::test]
    async fn a_dressed_day_can_join_the_jar() {
        let (db, _) = couple_db().await;
        let id = db::keep_custom(&db, "C", Some(0), "Picnic at the lake", "", "local", "2026-11-01", None, 330).await.unwrap();
        let act: i64 = sqlx::query_scalar("SELECT activity_id FROM joy_history WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();
        let d = dress_as(&db, "ua", act, DressBody { notes: "Mats, mangoes, a long afternoon.".into(), in_jar: true, ..Default::default() }).await.unwrap();
        assert_eq!(d["in_jar"], true);
        assert!(db::list(&db, "C", false).await.unwrap().iter().any(|x| x.id == act), "now in the jar");
        let list = ok(custom_list(State(state(db.clone())), as_joy(&db, "ua").await).await).0;
        assert!(list.is_empty(), "no longer a hand-marked one-off");

        // A name already in the jar is not put in twice.
        let id2 = db::keep_custom(&db, "C", Some(0), "Sunset walk", "", "local", "2026-11-02", None, 330).await.unwrap();
        let act2: i64 = sqlx::query_scalar("SELECT activity_id FROM joy_history WHERE id = ?").bind(id2).fetch_one(&db).await.unwrap();
        let e = dress_as(&db, "ua", act2, DressBody { in_jar: true, ..Default::default() }).await.unwrap_err();
        assert_eq!(e, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn an_out_of_range_cost_is_refused() {
        let body = |cost: &str| SlipBody { title: "x".into(), est_cost: cost.into(), setting: "local".into(), duration: "short".into(), ..Default::default() };
        assert!(body("1200").input().1, "a whole rupee amount is fine");
        assert!(!body("-5").input().1, "negative cost is refused");
        assert!(!body("1000000000001").input().1, "above the rupee cap is refused");
        assert!(body("12.5").input().1, "paise are fine");
        assert!(!body("12.345").input().1, "more than two decimals is refused");
    }
}
