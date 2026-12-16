//! `joy-compare`: the old money engine and the new one, side by side, day by day.
//!
//! `joy-compare --old <old.db> --work <dir> [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--allow allow.txt]`
//! (`--allow` defaults to this crate's `allow.txt`).
//!
//! It copies the old database into `--work` (the original is only read), imports the copy into
//! `<work>/next.db` with the new app's importer, opens both read-only, and for every user and every
//! day runs the old loader and `planner::compute` and the new loader and `plan()` with that day as
//! `today`. Neither side settles or writes. Every figure that differs is printed with the
//! allow-list code that explains it, or `UNEXPLAINED` (exit 1). Users are numbered, never named.

mod metrics;
#[cfg(test)]
mod fixture;
mod rails;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::ExitCode,
    str::FromStr,
};

use anyhow::{Context, anyhow, bail};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use time::{Date, Duration, OffsetDateTime};

/// The household's offset from UTC (the new app's `JOY_UTC_OFFSET_MINUTES` default).
const OFFSET_MINUTES: i64 = 330;

struct Args {
    old: PathBuf,
    work: PathBuf,
    from: Option<Date>,
    to: Option<Date>,
    allow: Option<PathBuf>,
}

fn day(s: &str) -> anyhow::Result<Date> {
    Date::parse(s, time::macros::format_description!("[year]-[month]-[day]")).with_context(|| format!("bad day {s:?}"))
}

fn args() -> anyhow::Result<Args> {
    let mut a = Args { old: PathBuf::new(), work: PathBuf::new(), from: None, to: None, allow: None };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| anyhow!("{flag} needs a value"));
        match flag.as_str() {
            "--old" => a.old = value()?.into(),
            "--work" => a.work = value()?.into(),
            "--from" => a.from = Some(day(&value()?)?),
            "--to" => a.to = Some(day(&value()?)?),
            "--allow" => a.allow = Some(value()?.into()),
            _ => bail!("usage: joy-compare --old <old.db> --work <dir> [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--allow allow.txt]"),
        }
    }
    if a.old.as_os_str().is_empty() || a.work.as_os_str().is_empty() {
        bail!("--old and --work are required");
    }
    Ok(a)
}

fn main() -> ExitCode {
    // The old app's SQL (and the Date Jar's) reads days through the process time zone; the new
    // app reads them through the offset. They must agree, as `joy serve` insists.
    if std::env::var_os("TZ").is_none() {
        // SAFETY: no other thread runs yet (the runtime is built below).
        unsafe { std::env::set_var("TZ", "Asia/Kolkata") };
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    match rt.block_on(run()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("joy-compare: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Copies `old` (with its `-wal`) into `work/old.db` and folds the WAL in, so the copy is one file.
async fn copy_old(old: &Path, work: &Path) -> anyhow::Result<PathBuf> {
    let to = work.join("old.db");
    for suffix in ["", "-wal", "-shm"] {
        let (src, dst) = (PathBuf::from(format!("{}{suffix}", old.display())), PathBuf::from(format!("{}{suffix}", to.display())));
        let _ = std::fs::remove_file(&dst);
        if src.exists() {
            std::fs::copy(&src, &dst).with_context(|| format!("copying {}", src.display()))?;
        }
    }
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(SqliteConnectOptions::new().filename(&to)).await?;
    sqlx::query("PRAGMA journal_mode = DELETE").execute(&pool).await?;
    pool.close().await;
    Ok(to)
}

async fn read_only(path: &Path) -> anyhow::Result<SqlitePool> {
    let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))?.read_only(true);
    Ok(SqlitePoolOptions::new().max_connections(4).connect_with(opts).await?)
}

/// Per code: differences, the days they fall on, the largest one.
#[derive(Default)]
struct Tally {
    count: u64,
    days: BTreeSet<Date>,
    max_abs: i64,
}

async fn run() -> anyhow::Result<bool> {
    let a = args()?;
    // Without --allow, the crate's own allow.txt.
    let allow = a.allow.clone().unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("allow.txt"));
    let rules = metrics::parse_rules(&std::fs::read_to_string(&allow).with_context(|| format!("reading {}", allow.display()))?)?;
    let today = joy_next::time::local_date(OffsetDateTime::now_utc(), OFFSET_MINUTES);
    std::fs::create_dir_all(&a.work)?;
    let old_path = copy_old(&a.old, &a.work).await?;
    let next_path = a.work.join("next.db");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", next_path.display()));
    }
    let report = joy_next::import::run(&old_path, &next_path, &a.work.join("archive"), today).await.context("importing the copy")?;
    for (name, n) in &report.repairs {
        println!("# import repair: {name}: {n} rows");
    }

    let (old_db, new_db) = (read_only(&old_path).await?, read_only(&next_path).await?);
    // Same answers, new door (simplify review 1.2): stops the run when the rail and the old
    // raw-text readers disagree on any row; prints nothing when they agree.
    rails::check(&new_db).await?;
    let users: Vec<String> = sqlx::query_scalar("SELECT user_id FROM users ORDER BY created_at, user_id").fetch_all(&old_db).await?;
    let first: Option<String> = sqlx::query_scalar("SELECT MIN(first_date) FROM statement_imports").fetch_one(&old_db).await?;
    let from = match (a.from, first) {
        (Some(d), _) => d,
        (None, Some(f)) => day(&f)?,
        (None, None) => today,
    };
    let to = a.to.unwrap_or(today);
    if from > to {
        bail!("--from {from} is after --to {to}");
    }

    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let (mut unexplained, mut days, mut all) = (0u64, 0u64, Vec::new());
    let mut d = from;
    while d <= to {
        days += 1;
        for (i, uid) in users.iter().enumerate() {
            let n = i + 1;
            let found = match compare_one(&old_db, &new_db, uid, (d, today), n).await {
                Ok(found) => found,
                Err(e) => {
                    println!("{d} user#{n} ERROR {e:#} UNEXPLAINED");
                    unexplained += 1;
                    continue;
                }
            };
            let (found, g1) = found;
            for diff in found {
                // S4-R3: G1 by rule. A difference the plan by money month alone makes (it is gone
                // when the same day is planned by the calendar month) is G1; one that is still there
                // goes to the allow lines (S4-R1 keeps a shared S2-R29 day under its line).
                if g1.contains(&diff.metric) {
                    println!("{} [G1]", diff.line());
                    let t = tallies.entry("G1".into()).or_default();
                    t.count += 1;
                    t.days.insert(d);
                    t.max_abs = t.max_abs.max(diff.amount().abs());
                    continue;
                }
                match metrics::rule_for(&diff, &rules) {
                    Some(r) => {
                        println!("{} [{}]", diff.line(), r.code);
                        let t = tallies.entry(r.code.clone()).or_default();
                        t.count += 1;
                        t.days.insert(d);
                        t.max_abs = t.max_abs.max(diff.amount().abs());
                    }
                    None => {
                        println!("{} UNEXPLAINED", diff.line());
                        unexplained += 1;
                    }
                }
                all.push(diff);
            }
        }
        d += Duration::days(1);
    }

    println!("\n# compared {from}..{to}: {days} days x {} users", users.len());
    for (code, t) in &tallies {
        println!("# {code}: {} differences on {} days, max |diff| {} paise", t.count, t.days.len(), t.max_abs);
    }
    println!("# UNEXPLAINED: {unexplained}");
    // The verdict: every difference has a rule, and every day loaded on both sides.
    Ok(metrics::classify(all, &rules).is_ok() && unexplained == 0)
}

/// The differences of one user on one day, and the metrics among them that only G1 makes.
async fn compare_one(old_db: &SqlitePool, new_db: &SqlitePool, uid: &str, (d, today): (Date, Date), n: usize) -> anyhow::Result<(Vec<metrics::Diff>, Vec<String>)> {
    let mut oi = joy::handlers::dashboard::load_input(old_db, uid, d).await.map_err(|e| anyhow!("old loader: {}", e.1))?;
    let mut conn = new_db.acquire().await?;
    let ni = joy_next::db::money::load_input(&mut conn, uid, d, OFFSET_MINUTES).await.map_err(|e| anyhow!("new loader: {}", e.1))?;
    // A documented correction (S2-R43): the old loader reads the Dates month on the real clock, so
    // on a past day it would see today's Dates. The old engine gets the new loader's Dates month
    // for day `d` instead (`metrics::old_dates`); everything built on it is then compared.
    // Only for days before the run's own month (`metrics::corrects_dates`): in that month the old
    // read is the right month, and the two Dates loaders are compared as they are.
    if metrics::corrects_dates(d, today) {
        oi.dates = metrics::old_dates(&ni);
    }
    let os = joy::planner::compute(&oi);
    let np = joy_next::rules::money::plan(&ni);
    let old = metrics::old(&oi, &os);
    let found = metrics::diffs(d, n, &old, &metrics::new(&ni, &np));
    let g1 = if found.is_empty() || !metrics::is_g1_day(&ni) {
        Vec::new()
    } else {
        let mut calendar = ni.clone();
        calendar.settings.household.calendar_budget = true;
        let without = metrics::diffs(d, n, &old, &metrics::new(&calendar, &joy_next::rules::money::plan(&calendar)));
        found.iter().filter(|f| !without.iter().any(|w| w.metric == f.metric)).map(|f| f.metric.clone()).collect()
    };
    Ok((found, g1))
}
