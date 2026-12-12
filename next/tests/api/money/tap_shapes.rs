//! S3-R6: the link between "I moved" taps and the bank rows is one pure function
//! (`rules::money::tap_cover::cover`), and the database keeps exactly its shares. Every shape the
//! reviews found (one tap paid in odd parts; several taps into Kotak on one day), each also with the
//! first tap undone, is run through the API; then the balances must be what the function's shares
//! give: HDFC = its start − the debits shown − what the taps stand for that HDFC has not shown;
//! Kotak = its start + the credits shown + what the taps stand for that Kotak has not shown; savings
//! moved = the taps + what of each pair no tap holds. The five shapes that broke the incremental
//! matcher are also checked against figures worked out by hand.

use axum::http::{Method, StatusCode};
use joy_next::{
    http::build_router_with,
    rules::money::tap_cover::{self, cover},
    state::AppState,
};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime, macros::{date, datetime}};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

/// 10 Dec 2026, 10:00 in India: the taps.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
const KOTAK: i64 = 5_233_400;

async fn app_at(db: Option<sqlx::SqlitePool>, at: OffsetDateTime) -> TestApp {
    match db {
        None => app_with(|s| s.at(at), |_| axum::Router::new()).await,
        Some(db) => TestApp { app: build_router_with(AppState::for_tests(db.clone()).at(at), axum::Router::new()), db },
    }
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("shapes{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body.clone())).await;
    assert!(r.status.is_success(), "{path} {body}: {} {}", r.status, r.text);
    r.json
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// The gold fixture (as `taps.rs`): HDFC spending, Kotak reserve ₹52,334, goals, a set-aside.
async fn seed(t: &TestApp, s: &Session, hdfc: i64) -> String {
    let p = format!("s{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, &format!("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{{p}}hdfc', '{{u}}', 'HDFC', 'bank', {hdfc}, {hdfc}, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{{p}}kotak', '{{u}}', 'Kotak', 'bank', {KOTAK}, {KOTAK}, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed', '2222')")).await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, due_month, start_month, created_at) VALUES
        ('{p}rent', '{u}', 'Rent', 2200000, 3, '{p}hdfc', 'rent', 'needs', 'monthly', NULL, NULL, '2026-01-01T00:00:00Z'),
        ('{p}sip', '{u}', 'SIP', 3000000, 7, '{p}hdfc', 'sip', 'savings', 'monthly', NULL, NULL, '2026-01-01T00:00:00Z'),
        ('{p}ins', '{u}', 'Insurance', 1149600, 12, '{p}kotak', 'insurance', 'needs', 'yearly', 1, '2027-01', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date, repeat_months) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs', NULL, NULL),
        ('{p}bk', '{u}', 'Backup', 'emergency', 10000000, 2, '2026-01-01T00:00:00Z', 'needs', '2027-12-01', NULL),
        ('{p}perf', '{u}', 'Want B', 'custom', 400000, 4, '2026-01-01T00:00:00Z', 'wants', '2027-02-01', 4)").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}bk', 634500, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}perf', 300000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at)
        VALUES ('{p}sa', '{u}', '{p}ins', '2027-01-12', 95800, '2026-11-01T00:00:00Z')").await;
    p
}

/// A bank step: rupees, day (0 = 10 Dec, 1 = 11 Dec, 2 = 12 Dec), the debit seen, the credit seen.
type Step = (i64, i64, bool, bool);

fn pair(r: i64, d: i64) -> Step {
    (r, d, true, true)
}
fn cred(r: i64, d: i64) -> Step {
    (r, d, false, true)
}
fn deb(r: i64, d: i64) -> Step {
    (r, d, true, false)
}

/// What a run leaves.
#[derive(Debug, PartialEq, Eq)]
struct Out {
    hdfc: i64,
    kotak: i64,
    moved: i64,
    /// Each tap still there: what the bank has not shown of it ("tapped, not seen yet").
    unseen: Vec<i64>,
}

/// The function's answer for these facts: the taps (₹, all on 10 Dec, in this order) and the steps,
/// with each debit paired with the closest credit of its amount within three days.
fn expected(taps: &[i64], steps: &[Step], hdfc: i64) -> Out {
    let day0 = date!(2026 - 12 - 10);
    let tap_list: Vec<tap_cover::Tap> = taps
        .iter()
        .enumerate()
        .map(|(i, r)| tap_cover::Tap { id: format!("t{i}"), day: day0, order: format!("{i}"), amount: r * 100, from: "h".into(), to: "k".into(), held_from: 0, held_to: 0, since: None })
        .collect();
    // Credits and debits in the order they came.
    let credits: Vec<(usize, i64, i64)> = steps.iter().enumerate().filter(|s| s.1.3).map(|(i, s)| (i, s.0, s.1)).collect();
    let debits: Vec<(usize, i64, i64)> = steps.iter().enumerate().filter(|s| s.1.2).map(|(i, s)| (i, s.0, s.1)).collect();
    let mut used = vec![false; debits.len()];
    let mut rows = Vec::new();
    for (i, r, d) in &credits {
        let best = debits.iter().enumerate().filter(|(j, x)| !used[*j] && x.1 == *r && (x.2 - d).abs() <= 3).min_by_key(|(j, x)| ((x.2 - d).abs(), *j)).map(|(j, _)| j);
        if let Some(j) = best {
            used[j] = true;
        }
        rows.push(tap_cover::Row { id: format!("c{i}"), to: Some("k".into()), from: best.map(|_| "h".into()), day: day0 + Duration::days(*d), order: format!("{i:03}"), amount: r * 100, held: 0 });
    }
    for (j, (i, r, d)) in debits.iter().enumerate() {
        if !used[j] {
            rows.push(tap_cover::Row { id: format!("d{i}"), to: None, from: Some("h".into()), day: day0 + Duration::days(*d), order: format!("{i:03}"), amount: r * 100, held: 0 });
        }
    }
    let shares = cover(&tap_list, &rows);
    let debited: i64 = debits.iter().map(|d| d.1 * 100).sum();
    let credited: i64 = credits.iter().map(|c| c.1 * 100).sum();
    let (mut hdfc, mut kotak, mut moved) = (hdfc - debited, KOTAK + credited, 0);
    let mut unseen = Vec::new();
    for t in &tap_list {
        let (from, to) = tap_cover::seen(t, &rows, &shares);
        let stands = tap_cover::stands(t.amount, from, to);
        hdfc -= stands - from;
        kotak += stands - to;
        moved += t.amount;
        unseen.push((t.amount - from.max(to)).max(0));
    }
    moved += rows.iter().filter(|r| r.to.is_some() && r.from.is_some()).map(|r| tap_cover::own(r, &shares)).sum::<i64>();
    Out { hdfc, kotak, moved, unseen }
}

/// Earmarks sum to the balance, a gap is what is short, no earmark is empty.
fn check_invariants(name: &str, plan: &Value) {
    for a in plan["accounts"].as_array().unwrap() {
        let marks: i64 = a["earmarks"].as_array().unwrap().iter().map(|m| m["paise"].as_i64().unwrap()).sum();
        let free = a["free"]["paise"].as_i64().unwrap();
        assert_eq!(marks + free, a["balance_paise"].as_i64().unwrap(), "{name}: earmarks + free != balance {a}");
        for m in a["earmarks"].as_array().unwrap() {
            assert!(m["paise"].as_i64().unwrap() > 0, "{name}: {m}");
        }
    }
}

/// Taps (₹, the first for this period's savings, the others on keys of their own), then the
/// steps, then the first tap undone when `undo`. The day after the last step, what the API shows.
async fn run(name: &str, taps: &[i64], steps: &[Step], hdfc: i64, undo: bool) -> Out {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s, hdfc).await;
    let key = get_as(&t, &s, "/api/dashboard/summary").await.json["period"]["start"].as_str().unwrap().to_string();
    let mut ids = Vec::new();
    for (i, r) in taps.iter().enumerate() {
        let k = if i == 0 { key.clone() } else { format!("extra-{i}") };
        let mv = ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":k,"amount_paise":r * 100,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
        ids.push(mv["move_id"].as_str().unwrap().to_string());
    }
    let refs = 430_599_000_000 + COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u64 * 1_000;
    for (i, (r, d, debit, credit)) in steps.iter().enumerate() {
        let (day, at) = match d {
            0 => ("10Dec26", datetime!(2026-12-10 06:30:00 UTC)),
            1 => ("11Dec26", datetime!(2026-12-11 06:30:00 UTC)),
            _ => ("12Dec26", datetime!(2026-12-12 06:30:00 UTC)),
        };
        let a = app_at(Some(t.db.clone()), at + Duration::seconds(i as i64)).await;
        let refno = refs + i as u64 * 2;
        if *debit {
            ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Rs.{r} debited from A/c X1111 on {day} trf to SELF Refno {refno}.")})).await;
        }
        if *credit {
            ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{r} on {day} transfer from ANJAL Ref No {} -BANK", refno + 1)})).await;
        }
    }
    let a = app_at(Some(t.db.clone()), datetime!(2026-12-12 08:30:00 UTC)).await;
    if undo {
        ok(&a, &s, "/api/moves/undo", json!({"move_id": ids[0]})).await;
        ids.remove(0);
    }
    let plan = get_as(&a, &s, "/api/dashboard/summary").await;
    assert_eq!(plan.status, StatusCode::OK, "{name}: {}", plan.text);
    check_invariants(name, &plan.json);
    // No bank row is claimed beyond its amount: each cover row claims the tap's share of it.
    let over: i64 = t
        .scalar(&format!(
            "SELECT COUNT(*) FROM transactions t WHERE t.user_id = '{}' AND t.amount_paise < (SELECT COALESCE(SUM(CASE WHEN m.tap_id IS NULL THEN m.amount_paise ELSE COALESCE(m.covered_paise, t.amount_paise) END), 0)
                FROM moves m WHERE m.mode = 'moved' AND m.source <> 'tap' AND (m.to_txn_id = t.txn_id OR m.from_txn_id = t.txn_id))",
            s.user_id
        ))
        .await;
    assert_eq!(over, 0, "{name}: a bank row claimed beyond its amount");
    let moved = t.scalar(&format!("SELECT COALESCE(SUM(amount_paise), 0) FROM moves WHERE user_id = '{}' AND mode = 'moved' AND tap_id IS NULL AND NOT (source = 'bank' AND to_txn_id IS NULL)", s.user_id)).await;
    let list = get_as(&a, &s, "/api/moves/list").await.json;
    let unseen = ids.iter().map(|id| list.as_array().unwrap().iter().find(|m| m["move_id"] == *id).and_then(|m| m["unseen_paise"].as_i64()).unwrap()).collect();
    let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
    Out { hdfc: t.scalar(&bal("hdfc")).await, kotak: t.scalar(&bal("kotak")).await, moved, unseen }
}

/// The run equals the function's answer, with and without the first tap undone.
async fn agrees(name: &str, taps: &[i64], steps: &[Step], hdfc: i64) -> [Out; 2] {
    let kept = run(name, taps, steps, hdfc, false).await;
    assert_eq!(kept, expected(taps, steps, hdfc), "{name}");
    let undone = run(name, taps, steps, hdfc, true).await;
    assert_eq!(undone, expected(&taps[1..], steps, hdfc), "{name}, the first tap undone");
    [kept, undone]
}

const H: i64 = 3_500_000;
const LOW: i64 = 2_000_000;

/// Taps ₹10,000, ₹5,000 and ₹3,000, then a ₹12,000 pair and a ₹9,000 credit with no debit. The
/// credit shows the taps' last ₹6,000 in Kotak, so HDFC is down that too: start − ₹12,000 − ₹6,000.
#[tokio::test]
async fn three_taps_a_pair_and_a_credit_alone() {
    for h in [H, LOW] {
        let [kept, undone] = agrees("10+5+3; pair 12, credit 9", &[10_000, 5_000, 3_000], &[pair(12_000, 0), cred(9_000, 1)], h).await;
        assert_eq!(kept, Out { hdfc: h - 1_800_000, kotak: KOTAK + 2_100_000, moved: 1_800_000, unseen: vec![0, 0, 0] });
        // Without the ₹10,000 tap the pair is the ₹5,000 and ₹3,000 taps and ₹4,000 of its own.
        assert_eq!(undone, Out { hdfc: h - 1_200_000, kotak: KOTAK + 2_100_000, moved: 1_200_000, unseen: vec![0, 0] });
    }
}

/// Taps ₹10,000 and ₹5,000, then a ₹6,000 credit and a ₹12,000 pair: the pair shows ₹12,000 of the
/// taps and the credit their last ₹3,000 (its other ₹3,000 waits for a debit). HDFC is down the
/// ₹15,000 tapped (₹3,000 of it not shown by HDFC yet), Kotak is the bank, savings moved ₹15,000.
/// Undo the ₹10,000 tap: the pair covers the ₹5,000 one and ₹7,000 is its own; the credit is
/// nobody's.
#[tokio::test]
async fn two_taps_a_credit_then_a_pair() {
    for h in [H, LOW] {
        let [kept, undone] = agrees("10+5; credit 6, pair 12", &[10_000, 5_000], &[cred(6_000, 0), pair(12_000, 1)], h).await;
        assert_eq!(kept, Out { hdfc: h - 1_500_000, kotak: KOTAK + 1_800_000, moved: 1_500_000, unseen: vec![0, 0] });
        assert_eq!(undone, Out { hdfc: h - 1_200_000, kotak: KOTAK + 1_800_000, moved: 1_200_000, unseen: vec![0] });
    }
}

/// Taps ₹10,000, ₹5,000 and ₹3,000, then pairs ₹9,000, ₹9,000 and ₹3,000: Kotak holds ₹21,000
/// more and savings moved is ₹21,000, the debits.
#[tokio::test]
async fn three_taps_three_pairs() {
    let [kept, undone] = agrees("10+5+3; pairs 9+9+3", &[10_000, 5_000, 3_000], &[pair(9_000, 0), pair(9_000, 0), pair(3_000, 1)], H).await;
    assert_eq!(kept, Out { hdfc: H - 2_100_000, kotak: KOTAK + 2_100_000, moved: 2_100_000, unseen: vec![0, 0, 0] });
    assert_eq!((undone.hdfc, undone.kotak, undone.moved), (H - 2_100_000, KOTAK + 2_100_000, 2_100_000));
}

/// Taps ₹10,000 and ₹5,000, then pairs ₹6,000, ₹7,000 and ₹4,000: nothing stays unseen.
#[tokio::test]
async fn two_taps_three_pairs() {
    let [kept, undone] = agrees("10+5; pairs 6+7+4", &[10_000, 5_000], &[pair(6_000, 0), pair(7_000, 0), pair(4_000, 1)], H).await;
    assert_eq!(kept, Out { hdfc: H - 1_700_000, kotak: KOTAK + 1_700_000, moved: 1_700_000, unseen: vec![0, 0] });
    assert_eq!((undone.moved, undone.unseen.clone()), (1_700_000, vec![0]));
}

/// Taps ₹10,000 and ₹5,000, then a ₹20,000 pair, then the first tap undone: the ₹15,000 beyond the
/// ₹5,000 tap is the pair's own, and savings moved stays ₹20,000.
#[tokio::test]
async fn undoing_a_tap_gives_its_share_to_the_pair() {
    let [kept, undone] = agrees("10+5; pair 20", &[10_000, 5_000], &[pair(20_000, 0)], H).await;
    assert_eq!(kept, Out { hdfc: H - 2_000_000, kotak: KOTAK + 2_000_000, moved: 2_000_000, unseen: vec![0, 0] });
    assert_eq!(undone, Out { hdfc: H - 2_000_000, kotak: KOTAK + 2_000_000, moved: 2_000_000, unseen: vec![0] });
}

/// The other several-taps shapes of the review (`probe_multi_taps`), each from ₹35,000 and ₹25,000.
#[tokio::test]
async fn several_taps_agree_with_the_function() {
    let cases: Vec<(&str, Vec<i64>, Vec<Step>)> = vec![
        ("10+5; credits 6+7+4", vec![10_000, 5_000], vec![cred(6_000, 0), cred(7_000, 0), cred(4_000, 1)]),
        ("10+5; credits 6+7+4 then debits", vec![10_000, 5_000], vec![cred(6_000, 0), cred(7_000, 0), cred(4_000, 1), deb(6_000, 2), deb(7_000, 2), deb(4_000, 2)]),
        ("10+5+3; credits 9+9+3", vec![10_000, 5_000, 3_000], vec![cred(9_000, 0), cred(9_000, 0), cred(3_000, 1)]),
        ("10+10; credits 6+7+9", vec![10_000, 10_000], vec![cred(6_000, 1), cred(7_000, 1), cred(9_000, 1)]),
        ("10+10; pairs 6+7+9", vec![10_000, 10_000], vec![pair(6_000, 1), pair(7_000, 1), pair(9_000, 1)]),
    ];
    for (name, taps, steps) in &cases {
        for h in [H, 2_500_000] {
            agrees(name, taps, steps, h).await;
        }
    }
}

/// One ₹10,000 tap and each shape of the review (`probe_tap_shapes`).
#[tokio::test]
async fn one_tap_shapes_agree_with_the_function() {
    let shapes: Vec<(&str, Vec<Step>)> = vec![
        ("4+3+3 pairs", vec![pair(4000, 0), pair(3000, 1), pair(3000, 1)]),
        ("4+3+3 credits", vec![cred(4000, 0), cred(3000, 1), cred(3000, 1)]),
        ("12 pair", vec![pair(12000, 0)]),
        ("12 credit", vec![cred(12000, 0)]),
        ("6+6 pairs", vec![pair(6000, 0), pair(6000, 1)]),
        ("6+6 credits", vec![cred(6000, 0), cred(6000, 1)]),
        ("10 pair", vec![pair(10000, 0)]),
        ("10 credit", vec![cred(10000, 0)]),
        ("6 then 4 pairs", vec![pair(6000, 0), pair(4000, 1)]),
        ("12 credit then its debit", vec![cred(12000, 0), deb(12000, 2)]),
        ("6+6 credits then debits", vec![cred(6000, 0), cred(6000, 1), deb(6000, 2), deb(6000, 2)]),
        ("6 credit + 7 credit", vec![cred(6000, 0), cred(7000, 1)]),
        ("6 credit + 7 credit then its debit", vec![cred(6000, 0), cred(7000, 1), deb(7000, 2)]),
        ("6 credit + 7 pair", vec![cred(6000, 0), pair(7000, 1)]),
        ("7 pair + 6 credit", vec![pair(7000, 0), cred(6000, 1)]),
        ("7 pair + 6 credit then its debit", vec![pair(7000, 0), cred(6000, 1), deb(6000, 2)]),
        ("6 credit + 7 credit, then 6 debit, then 7 debit", vec![cred(6000, 0), cred(7000, 1), deb(6000, 2), deb(7000, 2)]),
        ("6 debit, then 4 debit, then 10 credit", vec![deb(6000, 0), deb(4000, 1), cred(10000, 1)]),
    ];
    for (name, steps) in &shapes {
        agrees(name, &[10_000], steps, H).await;
    }
}

/// A tap of ₹10,000 recorded on 10 Dec from `hdfc`; the app, the person, the prefix and the tap.
async fn one_tap(hdfc: i64) -> (TestApp, Session, String, String) {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s, hdfc).await;
    let key = get_as(&t, &s, "/api/dashboard/summary").await.json["period"]["start"].as_str().unwrap().to_string();
    let mv = ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":1_000_000,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
    (t, s, p, mv["move_id"].as_str().unwrap().to_string())
}

/// (HDFC, Kotak, the tap's unseen rest, Safe to Spend) as the API shows them now.
async fn figures(a: &TestApp, s: &Session, p: &str, tap: &str) -> (i64, i64, i64, i64) {
    let plan = get_as(a, s, "/api/dashboard/summary").await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    check_invariants("figures", &plan.json);
    let list = get_as(a, s, "/api/moves/list").await.json;
    let unseen = list.as_array().unwrap().iter().find(|m| m["move_id"] == *tap).and_then(|m| m["unseen_paise"].as_i64()).unwrap_or(0);
    let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
    (a.scalar(&bal("hdfc")).await, a.scalar(&bal("kotak")).await, unseen, plan.json["safe_to_spend"]["paise"].as_i64().unwrap())
}

/// S3-R8: re-filing a row by hand works the links out again in the same write. After the
/// re-file, with no other write, the figures are already what the facts give; the same re-file again
/// changes nothing (Safe to Spend included), and a later ₹1 text moves HDFC by ₹1 and no link.
#[tokio::test]
async fn refiling_a_row_relinks_at_once() {
    // (text, re-filed as, figures after the text (HDFC, Kotak, unseen) as offsets, after the re-file)
    type Case<'a> = (&'a str, &'a str, (i64, i64, i64), (i64, i64, i64));
    let cases: [Case; 3] = [
        // A ₹10,000 SELF debit shows the tap's HDFC side; as shopping it is a spend, and the tap
        // stands on its own again.
        ("Rs.10000 debited from A/c X1111 on 10Dec26 trf to SELF Refno 430599222222.", "shopping", (-1_000_000, 1_000_000, 0), (-2_000_000, 1_000_000, 1_000_000)),
        // A ₹10,000 UPI payment is a spend; filed as a transfer it is the tap's HDFC side.
        ("Rs.10000 debited from A/c X1111 on 10Dec26 to VPA shop@okaxis Refno 430599333333.", "transfer", (-2_000_000, 1_000_000, 1_000_000), (-1_000_000, 1_000_000, 0)),
        // A ₹10,000 credit shows the tap's Kotak side; as income it is not the tap's.
        ("Dear User, your A/c X2222-credited by Rs.10000 on 10Dec26 transfer from ANJAL Ref No 430599444444 -BANK", "income", (-1_000_000, 1_000_000, 0), (-1_000_000, 2_000_000, 1_000_000)),
    ];
    for h in [H, LOW] {
        for (text, to, parsed, refiled) in cases {
            let (t, s, p, tap) = one_tap(h).await;
            let a = app_at(Some(t.db.clone()), datetime!(2026-12-10 06:30:00 UTC)).await;
            ok(&a, &s, "/api/ingest/parse", json!({"text": text})).await;
            let txn: String = sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? ORDER BY rowid DESC LIMIT 1").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
            let a = app_at(Some(t.db.clone()), datetime!(2026-12-10 08:30:00 UTC)).await;
            let f = figures(&a, &s, &p, &tap).await;
            assert_eq!((f.0 - h, f.1 - KOTAK, f.2), parsed, "{to} {h}: after the text");
            ok(&a, &s, "/api/ingest/transactions/update", json!({"txn_id": txn, "category": to})).await;
            let f = figures(&a, &s, &p, &tap).await;
            assert_eq!((f.0 - h, f.1 - KOTAK, f.2), refiled, "{to} {h}: after the re-file, no other write");
            // Working the links out again changes nothing, Safe to Spend included.
            ok(&a, &s, "/api/ingest/transactions/update", json!({"txn_id": txn, "category": to})).await;
            assert_eq!(figures(&a, &s, &p, &tap).await, f, "{to} {h}: the same re-file again");
            ok(&a, &s, "/api/ingest/parse", json!({"text": "Rs.1 debited from A/c X1111 on 10Dec26 trf to SELF Refno 430599111111."})).await;
            let g = figures(&a, &s, &p, &tap).await;
            assert_eq!((g.0, g.1, g.2), (f.0 - 100, f.1, f.2), "{to} {h}: a later write changes nothing else");
        }
    }
}

/// S3-R9: a credit alone shows the tap's Kotak side for its amount, as a pair does; only HDFC's
/// side stays unseen. Kotak equals the bank at every step.
#[tokio::test]
async fn a_credit_alone_shows_kotak_at_every_step() {
    for credits in [vec![6_000], vec![4_000], vec![4_000, 3_000]] {
        let (t, s, p, tap) = one_tap(H).await;
        let mut seen = 0;
        for (i, r) in credits.iter().enumerate() {
            let a = app_at(Some(t.db.clone()), datetime!(2026-12-10 06:30:00 UTC) + Duration::seconds(i as i64)).await;
            ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{r} on 10Dec26 transfer from ANJAL Ref No 43059955{i:04} -BANK")})).await;
            seen += r * 100;
            let f = figures(&a, &s, &p, &tap).await;
            assert_eq!(f.1, KOTAK + seen, "{credits:?} step {i}: Kotak is the bank");
            assert_eq!((f.0, f.2), (H - seen, 1_000_000 - seen), "{credits:?} step {i}: HDFC down what the tap stands for");
        }
    }
}

/// S3-R10: ties break by rowid, never by an id. Taps recorded in the same second are worked in the
/// order they were stored: the same setup always gives each tap the same share.
#[tokio::test]
async fn identical_setups_give_the_same_shares() {
    for _ in 0..8 {
        let out = run("tie", &[10_000, 5_000], &[pair(12_000, 0)], H, false).await;
        assert_eq!(out.unseen, vec![0, 300_000], "the first tap stored takes the pair first");
    }
}

/// Signs `s` in again on `a` (its clock may be weeks on).
async fn relog(a: &TestApp, s: &Session) -> Session {
    let name: String = sqlx::query_scalar("SELECT user_name FROM users WHERE user_id = ?").bind(&s.user_id).fetch_one(&a.db).await.unwrap();
    let r = a.login(&name, crate::common::PASSWORD).await;
    let token = r.json["access_token"].as_str().unwrap_or_else(|| panic!("login {}", r.text)).to_string();
    Session { user_id: s.user_id.clone(), cookie: format!("joy_session={token}"), token }
}

/// The review's `probe_chain`: two ₹10,000 taps weeks apart and pairs of ₹6,000, ₹4,000 and ₹1 over
/// 50 days, in three orders. Each tap takes the pairs within three days of it, then a pair of
/// exactly its unseen rest within the question window (S2-R50 b); taps of one day go in the order
/// they were stored (S3-R10). On day 51: what the taps' own balance moves add to (HDFC, Kotak) beyond
/// the bank's rows (their unseen part), each tap's unseen rest, and savings moved.
#[tokio::test]
async fn taps_weeks_apart_chain_as_the_function_says() {
    type Case<'a> = (&'a str, Vec<(i64, &'a str)>, (i64, i64), Vec<i64>);
    let cases: [Case; 3] = [
        // T1 sees the ₹6,000 pair; T2 (day 40) the ₹4,000 one; the ₹1 pair is its own.
        ("in order", vec![(0, "T1"), (1, "P6"), (40, "T2"), (42, "P4"), (50, "P1")], (0, 0), vec![400_000, 600_000]),
        ("pair before T2", vec![(0, "T1"), (1, "P6"), (42, "P4"), (42, "T2"), (50, "P1")], (0, 0), vec![400_000, 600_000]),
        // T2 stored first on day 0 takes the ₹6,000 pair and, 42 days on, its ₹4,000 rest; T1 is
        // not shown at all and stands for all of it.
        ("T2 first", vec![(0, "T2"), (0, "T1"), (1, "P6"), (42, "P4"), (50, "P1")], (-1_000_000, 1_000_000), vec![1_000_000, 0]),
    ];
    let base = datetime!(2026-12-01 06:30:00 UTC);
    let fmt = |n: i64| {
        let d = (base + Duration::days(n)).date();
        format!("{:02}{}{:02}", d.day(), ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][d.month() as usize - 1], d.year() % 100)
    };
    for (name, events, (dh, dk), unseen) in cases {
        let t = app_at(None, base).await;
        let s = person(&t).await;
        let p = seed(&t, &s, H).await;
        let mut taps: Vec<(&str, String)> = Vec::new();
        for (i, (n, e)) in events.iter().enumerate() {
            let a = app_at(Some(t.db.clone()), base + Duration::days(*n) + Duration::seconds(i as i64)).await;
            let s = relog(&a, &s).await;
            let pair_of = |r: i64, id: usize| {
                [
                    format!("Rs.{r} debited from A/c X1111 on {} trf to SELF Refno 43059955{id:04}.", fmt(*n)),
                    format!("Dear User, your A/c X2222-credited by Rs.{r} on {} transfer from ANJAL Ref No 43059966{id:04} -BANK", fmt(*n)),
                ]
            };
            match *e {
                "T1" | "T2" => {
                    let mv = ok(&a, &s, "/api/moves/record", json!({"kind":"allocation","key":format!("k-{e}"),"amount_paise":1_000_000,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
                    taps.push((e, mv["move_id"].as_str().unwrap().to_string()));
                }
                pair => {
                    let r = match pair { "P6" => 6000, "P4" => 4000, _ => 1 };
                    for text in pair_of(r, i) {
                        ok(&a, &s, "/api/ingest/parse", json!({"text": text})).await;
                    }
                }
            }
        }
        let a = app_at(Some(t.db.clone()), base + Duration::days(51)).await;
        let s = relog(&a, &s).await;
        taps.sort();
        let mut got = Vec::new();
        for (_, id) in &taps {
            got.push(figures(&a, &s, &p, id).await);
        }
        let tap_moves = |acct: &str| {
            let ids = taps.iter().map(|(_, id)| format!("substr(move_id, 1, {}) = '{id}:'", id.len() + 1)).collect::<Vec<_>>().join(" OR ");
            format!("SELECT COALESCE(SUM(amount_paise), 0) FROM balance_moves WHERE account_id = '{p}{acct}' AND ({ids})")
        };
        assert_eq!((a.scalar(&tap_moves("hdfc")).await, a.scalar(&tap_moves("kotak")).await), (dh, dk), "{name}: the taps' unseen part");
        assert_eq!(got.iter().map(|f| f.2).collect::<Vec<_>>(), unseen, "{name}: unseen of T1, T2");
        let moved = a.scalar(&format!("SELECT COALESCE(SUM(amount_paise), 0) FROM moves WHERE user_id = '{}' AND mode = 'moved' AND tap_id IS NULL AND NOT (source = 'bank' AND to_txn_id IS NULL)", s.user_id)).await;
        assert_eq!(moved, 2_000_100, "{name}: two taps and the ₹1 pair's own");
    }
}

/// The review's `probe_prod_relink`, on an imported copy of production (`PROBE_DB`, a copy: it is
/// written to; every password there is `local-pass-123`): a ₹1 SELF text dated 6 Dec changes no
/// bank move but its own, the plan is the same on every read after it, and no move is card money on
/// a key with no bill (S3-R11). Run by hand: `PROBE_DB=… cargo test --test api prod_copy_relink -- --ignored`.
#[tokio::test]
#[ignore]
async fn prod_copy_relink_changes_nothing() {
    let url = format!("sqlite://{}?mode=rw", std::env::var("PROBE_DB").expect("PROBE_DB"));
    let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let u: String = sqlx::query_scalar("SELECT user_id FROM moves WHERE source = 'tap' LIMIT 1").fetch_one(&db).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT user_name FROM users WHERE user_id = ?").bind(&u).fetch_one(&db).await.unwrap();
    let last4: String = sqlx::query_scalar("SELECT last_4_digits FROM accounts WHERE user_id = ? AND role = 'spending' AND last_4_digits IS NOT NULL LIMIT 1").bind(&u).fetch_one(&db).await.unwrap();
    let a = app_at(Some(db.clone()), datetime!(2026-12-11 06:30:00 UTC)).await;
    let r = a.login(&name, "local-pass-123").await;
    let token = r.json["access_token"].as_str().unwrap_or_else(|| panic!("login {}", r.status)).to_string();
    let s = Session { user_id: u.clone(), cookie: format!("joy_session={token}"), token };
    let bank = || {
        let db = db.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT kind || ' ' || move_key || ' ' || amount_paise || ' ' || IFNULL(to_txn_id, '-') || ' ' || IFNULL(from_txn_id, '-') || ' ' || IFNULL(tap_id, '-') || ' ' || IFNULL(covered_paise, '-')
                   FROM moves WHERE source <> 'tap' ORDER BY 1",
            )
            .fetch_all(&db)
            .await
            .unwrap()
        }
    };
    let none: i64 = a.scalar("SELECT COUNT(*) FROM moves WHERE source = 'bank' AND kind = 'card_bill' AND move_key LIKE '%:none'").await;
    assert_eq!(none, 0, "no card money on a key with no bill after the import");
    let before = bank().await;
    ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Rs.1 debited from A/c X{last4} on 06Dec26 trf to SELF Refno 430599777777.")})).await;
    let txn: String = sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? ORDER BY rowid DESC LIMIT 1").bind(&u).fetch_one(&db).await.unwrap();
    let after: Vec<String> = bank().await.into_iter().filter(|m| !m.contains(&txn)).collect();
    assert_eq!(after, before, "a ₹1 text changes no bank move but its own");
    let mut sigs = Vec::new();
    for _ in 0..5 {
        let g = get_as(&a, &s, "/api/dashboard/summary").await.json;
        sigs.push(format!("{} {}", g["safe_to_spend"], g["cash"]));
    }
    sigs.dedup();
    assert_eq!(sigs.len(), 1, "the plan is the same on every read");
}
