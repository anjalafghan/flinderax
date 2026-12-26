//! Stage 4's treat jar through the API (`/api/treats*`): the month's move fills the jar, good weeks
//! unlock it, a treat leaves as a `treat` take back moved by "I moved it" (the only path, M6), and
//! a closed period's locked money is swept to a need goal once. Every POST is
//! `begin_write_settled` → `decide` → `execute` → `finish_write`; another person's ids are 404.

use axum::http::{Method, StatusCode};
use joy::{
    db::money::{settled, Mode},
    rules::money::{
        input::PlanInput,
        treats::{decide, TreatAction},
        treats_apply::apply,
        Plan,
    },
};
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use super::wants::{bank_shows, exec, ok, person, post_as, summary, LATER, NOW};
use crate::common::{app_at, Session, TestApp, COUNTER};

const KOTAK: i64 = 5_233_400;
const HDFC: i64 = 3_500_000;
/// 12 Jan 2027: the 30 Nov period is closed and its last week (from 28 Dec) frozen.
const SWEEP_AT: OffsetDateTime = datetime!(2027-01-12 04:30:00 UTC);

/// HDFC spending, Kotak reserve, pay on the 30th; Emergency (₹20,000 of ₹3,00,000) and Backup (₹0 of
/// ₹5,000) are safety-net needs due June; the jar starts this period (30 Nov). Returns the prefix.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("tr{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, &format!("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{{p}}hdfc', '{{u}}', 'HDFC', 'bank', {HDFC}, {HDFC}, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{{p}}kotak', '{{u}}', 'Kotak', 'bank', {KOTAK}, {KOTAK}, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed', '2222')")).await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day, auto_post, treat_since) VALUES ('{u}', 1900000, 2, 0, '2026-11-30')").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date, safety_net) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 30000000, 1, '2026-01-01T00:00:00Z', 'needs', '2027-06-01', 1),
        ('{p}bk', '{u}', 'Backup', 'custom', 500000, 2, '2026-01-01T00:00:00Z', 'needs', '2027-06-01', 1)").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    p
}

async fn get(t: &TestApp, s: &Session, path: &str) -> Value {
    let r = t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await;
    assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    r.json
}

async fn balance(t: &TestApp, p: &str, id: &str) -> i64 {
    t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'")).await
}

fn earmark(plan: &Value, kind: &str) -> i64 {
    plan["accounts"].as_array().unwrap().iter().filter(|a| a["name"] == "Kotak").flat_map(|a| a["earmarks"].as_array().unwrap().iter()).filter(|e| e["kind"] == kind).map(|e| e["paise"].as_i64().unwrap()).sum()
}

/// The month's move ("I moved it" for this period's whole allocation).
async fn move_month(t: &TestApp, s: &Session, p: &str) {
    let plan = summary(t, s).await;
    let key = plan["period"]["start"].as_str().unwrap().to_string();
    let allocation = plan["budget"]["allocation_paise"].as_i64().unwrap();
    ok(t, s, "/api/moves/record", json!({"kind": "allocation", "key": key, "amount_paise": allocation, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    summary(t, s).await;
}

/// A decided good week (frozen), starting `week_start`.
async fn good_week(t: &TestApp, s: &Session, week_start: &str) {
    exec(t, s, "", &format!("INSERT INTO week_results (user_id, week_start, gym_days, healthy_days, gym_target, healthy_target, spent_paise, share_paise, good, created_at)
        VALUES ('{{u}}', '{week_start}', 3, 5, 3, 5, 0, 100000, 1, '2026-12-07T00:00:00Z')")).await;
}

async fn create(t: &TestApp, s: &Session, body: Value) -> String {
    let name = body["name"].clone();
    let out = ok(t, s, "/api/treats/create", body).await;
    out["treats"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap()["id"].as_str().unwrap().to_string()
}

fn unlocked(out: &Value) -> i64 {
    out["jar"]["unlocked_paise"].as_i64().unwrap()
}

async fn count(t: &TestApp, sql: &str) -> i64 {
    t.scalar(sql).await
}

/// Enjoys `treat_id` at the jar's unlocked figure; the open entry it made.
async fn enjoy(t: &TestApp, s: &Session, treat_id: &str) -> Value {
    let jar = get(t, s, "/api/treats").await;
    let out = ok(t, s, "/api/treats/enjoy", json!({"treat_id": treat_id, "expect_unlocked_paise": unlocked(&jar)})).await;
    out["open"].as_array().unwrap().iter().find(|o| o["treat_id"] == treat_id).cloned().unwrap()
}

#[tokio::test]
async fn the_move_fills_the_jar() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let before = get(&t, &s, "/api/treats").await;
    assert_eq!(before["jar"]["line_paise"], 100_000, "{}", before["jar"]);
    assert_eq!(before["jar"]["balance_paise"], 0);
    move_month(&t, &s, &p).await;
    let rows: Vec<(String, i64)> = sqlx::query_as("SELECT kind, amount_paise FROM treat_jar WHERE user_id = ?").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(rows, vec![("fill".to_string(), 100_000)]);
    let months = count(&t, &format!("SELECT COUNT(*) FROM treat_months WHERE user_id = '{}' AND period_key = '2026-11-30' AND budget_paise = 100000", s.user_id)).await;
    assert_eq!(months, 1, "the line is frozen at the first move");
    let plan = summary(&t, &s).await;
    assert_eq!(earmark(&plan, "treat_jar"), 100_000);
    let moved: i64 = plan["budget"]["allocation_paise"].as_i64().unwrap();
    assert_eq!(balance(&t, &p, "kotak").await, KOTAK + moved, "only the tap moved Kotak");
    // Settled: another read writes nothing more.
    summary(&t, &s).await;
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM treat_jar WHERE user_id = '{}'", s.user_id)).await, 1);
}

#[tokio::test]
async fn a_good_week_lets_a_treat_be_enjoyed() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    let id = create(&t, &s, json!({"name": "Treat A", "kind": "money", "cost": "250"})).await;
    let locked = get(&t, &s, "/api/treats").await;
    assert_eq!(unlocked(&locked), 0);
    good_week(&t, &s, "2026-11-30").await;
    let jar = get(&t, &s, "/api/treats").await;
    assert_eq!(unlocked(&jar), 25_000, "{}", jar["jar"]);
    let treat = jar["treats"].as_array().unwrap().iter().find(|x| x["id"] == id).unwrap();
    assert_eq!(treat["state"], "unlocked");
    let before = summary(&t, &s).await;
    let (kotak, hdfc) = (balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await);
    let open = enjoy(&t, &s, &id).await;
    let tb = open["take_back_id"].as_str().unwrap().to_string();
    assert_eq!(open["move_text"], "Move ₹250 from Kotak to HDFC");
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE take_back_id = '{tb}' AND reason = 'treat' AND goal_id IS NULL AND amount_paise = 25000")).await, 1);
    let waiting = summary(&t, &s).await;
    assert_eq!(earmark(&waiting, "treat_jar"), 75_000);
    assert_eq!(earmark(&waiting, "to_move_back"), 25_000);
    // The wants route never moves a treat (M6).
    assert_eq!(post_as(&t, &s, "/api/wants/take-back/moved", json!({"take_back_id": tb})).await.status, StatusCode::NOT_FOUND);
    let out = ok(&t, &s, "/api/treats/moved", json!({"take_back_id": tb})).await;
    assert_eq!(out["jar"]["balance_paise"], 75_000);
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (kotak - 25_000, hdfc + 25_000));
    let after = summary(&t, &s).await;
    assert_eq!(after["budget"]["personal"]["paise"].as_i64(), Some(before["budget"]["personal"]["paise"].as_i64().unwrap() + 25_000));
    assert_eq!(earmark(&after, "to_move_back"), 0);
    assert_eq!(earmark(&after, "treat_jar"), 75_000);
}

#[tokio::test]
async fn enjoy_more_than_unlocked_is_409() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name": "Treat B", "kind": "money", "cost_paise": 50_000})).await;
    let jar = get(&t, &s, "/api/treats").await;
    let treat = jar["treats"].as_array().unwrap().iter().find(|x| x["id"] == id).unwrap();
    assert_eq!(treat["state"], json!({"locked": "₹250 more in the jar"}));
    let r = post_as(&t, &s, "/api/treats/enjoy", json!({"treat_id": id, "expect_unlocked_paise": 25_000})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert!(r.text.contains("₹250 more in the jar"), "{}", r.text);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM treat_claims WHERE user_id = '{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn stale_enjoy_is_409() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name": "Treat C", "kind": "money", "cost": "100"})).await;
    let r = post_as(&t, &s, "/api/treats/enjoy", json!({"treat_id": id, "expect_unlocked_paise": 0})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE user_id = '{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn cancel_after_moved_is_409() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name": "Treat D", "kind": "money", "cost": "100"})).await;
    // Cancelling before the move gives the money back to the jar.
    let open = enjoy(&t, &s, &id).await;
    let out = ok(&t, &s, "/api/treats/enjoy/cancel", json!({"claim_id": open["claim_id"]})).await;
    assert_eq!(out["jar"]["balance_paise"], 100_000);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE user_id = '{}'", s.user_id)).await, 0);
    let open = enjoy(&t, &s, &id).await;
    ok(&t, &s, "/api/treats/moved", json!({"take_back_id": open["take_back_id"]})).await;
    let r = post_as(&t, &s, "/api/treats/enjoy/cancel", json!({"claim_id": open["claim_id"]})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(post_as(&t, &s, "/api/treats/moved", json!({"take_back_id": open["take_back_id"]})).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn month_end_sweep_is_one_contribution() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    let later = app_at(Some(t.db.clone()), SWEEP_AT).await;
    // Two reads at once write the sweep once.
    let (a, b) = tokio::join!(summary(&later, &s), summary(&later, &s));
    assert_eq!(a["accounts"], b["accounts"]);
    summary(&later, &s).await;
    let sweeps: Vec<(String, i64, Option<String>)> =
        sqlx::query_as("SELECT move_ref, amount_paise, goal_id FROM treat_jar WHERE user_id = ? AND kind = 'sweep'").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(sweeps.len(), 1, "{sweeps:?}");
    assert_eq!((sweeps[0].0.as_str(), sweeps[0].1), ("sweep:1", 100_000));
    let goal = sweeps[0].2.clone().unwrap_or_else(|| panic!("to a need goal: {}", summary_goals(&a)));
    assert!(goal == format!("{p}em") || goal == format!("{p}bk"));
    let contributions = count(&t, &format!("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = '{goal}' AND note = 'From the treat jar' AND amount_paise = 100000 AND period_key IS NULL")).await;
    assert_eq!(contributions, 1);
    // S2-R46 with a sweep and a freeze: settled now, a look finds nothing to write.
    let mut c = t.db.acquire().await.unwrap();
    let looked = settled(&mut c, &s.user_id, (SWEEP_AT + time::Duration::minutes(330)).date(), SWEEP_AT, 330, Mode::Look).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert!(looked.is_some(), "nothing left to settle");
    drop(c);
    let jar = get(&later, &s, "/api/treats").await;
    assert_eq!(jar["jar"]["balance_paise"], 0, "{}", jar["jar"]);
    assert!(jar["jar"]["sweeps_due"].as_array().unwrap().is_empty());
}

fn summary_goals(plan: &Value) -> String {
    plan["budget"]["goals"].as_array().unwrap().iter().map(|g| format!("{} {} {} {}", g["id"], g["status"], g["saved_paise"], g["target_paise"])).collect::<Vec<_>>().join("; ")
}

#[tokio::test]
async fn moved_less_on_a_treat_returns_the_rest_to_the_jar() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name": "Treat E", "kind": "money", "cost": "200"})).await;
    let open = enjoy(&t, &s, &id).await;
    let tb = open["take_back_id"].as_str().unwrap().to_string();
    ok(&t, &s, "/api/treats/moved", json!({"take_back_id": tb})).await;
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
    // The bank shows only ₹50 of it.
    let then = app_at(Some(t.db.clone()), LATER).await;
    ok(&then, &s, "/api/ingest/parse", json!({"text": "Rs.50 debited from A/c X2222 on 10Dec26 trf to SELF Refno 430599990300."})).await;
    ok(&then, &s, "/api/ingest/parse", json!({"text": "Dear User, your A/c X1111-credited by Rs.50 on 10Dec26 transfer from ASHA Ref No 430599990301 -BANK"})).await;
    ok(&then, &s, "/api/moves/less", json!({"move_id": move_id})).await;
    let amount = count(&t, &format!("SELECT amount_paise FROM take_backs WHERE take_back_id = '{tb}'")).await;
    assert_eq!(amount, 5_000, "the take back shrank to what moved");
    let jar = get(&then, &s, "/api/treats").await;
    assert_eq!(jar["jar"]["balance_paise"], 95_000, "the rest is jar money again");
}

#[tokio::test]
async fn proposal_is_approved_once() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{p}em', 28000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}bk', 500000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    exec(&t, &s, &p, "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source)
        VALUES ('{p}last', '{u}', 'allocation', '2026-10-30', 4600000, 'moved', '{p}hdfc', '{p}kotak', '2026-11-02T05:00:00Z', 'tap')").await;
    let jar = get(&t, &s, "/api/treats").await;
    let proposal = jar["jar"]["proposal"].clone();
    let paise = proposal["paise"].as_i64().unwrap_or_else(|| panic!("a proposal: {}", jar["jar"]));
    assert!(proposal["text"].as_str().unwrap().starts_with("Your safety net is full. Make treats ₹"), "{proposal}");
    let r = post_as(&t, &s, "/api/treats/budget", json!({"answer": "approve", "paise": paise + 10_000})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    let out = ok(&t, &s, "/api/treats/budget", json!({"answer": "approve", "paise": paise})).await;
    assert!(out["jar"]["proposal"].is_null());
    assert_eq!(count(&t, &format!("SELECT treat_budget_paise FROM user_settings WHERE user_id = '{}'", s.user_id)).await, paise);
    assert_eq!(post_as(&t, &s, "/api/treats/budget", json!({"answer": "approve", "paise": paise})).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn settings_turn_the_jar_off_and_on() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let off = ok(&t, &s, "/api/treats/settings", json!({"on": false})).await;
    assert_eq!(off["jar"]["line_paise"], 0, "{}", off["jar"]);
    assert_eq!(off["jar"]["on"], false);
    let on = ok(&t, &s, "/api/treats/settings", json!({"on": true})).await;
    assert_eq!(on["jar"]["line_paise"], 100_000);
}

#[tokio::test]
async fn bad_treats_are_422() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    for (body, field) in [
        (json!({"name": "", "kind": "money", "cost": "100"}), "name"),
        (json!({"name": "X", "kind": "money"}), "cost_paise"),
        (json!({"name": "X", "kind": "money", "cost": "abc"}), "cost_paise"),
        (json!({"name": "X", "kind": "free"}), "unlock_weeks"),
        (json!({"name": "X", "kind": "free", "unlock_weeks": 53}), "unlock_weeks"),
        (json!({"name": "X", "kind": "other", "cost": "1"}), "kind"),
    ] {
        let r = post_as(&t, &s, "/api/treats/create", body.clone()).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {}", r.text);
        assert_eq!(r.json["field"], field, "{body}: {}", r.text);
    }
}

/// What the model compares: the take backs (amount, moved) and claims (treat, take back or not).
type Shape = (Vec<(i64, bool)>, Vec<(String, bool)>);
fn shape(i: &PlanInput) -> Shape {
    let mut tbs: Vec<_> = i.take_backs.iter().map(|t| (t.amount, t.moved_on.is_some())).collect();
    tbs.sort();
    let mut claims: Vec<_> = i.treat.claims.iter().map(|c| (c.treat_id.clone(), c.take_back_id.is_some())).collect();
    claims.sort();
    (tbs, claims)
}

async fn engine(t: &TestApp, s: &Session) -> (PlanInput, Plan) {
    let mut c = t.db.acquire().await.unwrap();
    let st = settled(&mut c, &s.user_id, (NOW + time::Duration::minutes(330)).date(), NOW, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
    (st.input, st.plan)
}

#[tokio::test]
async fn writes_match_the_model() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let money = create(&t, &s, json!({"name": "Treat F", "kind": "money", "cost": "100"})).await;
    let free = create(&t, &s, json!({"name": "Treat G", "kind": "free", "unlock_jar": "100"})).await;
    let mut last = Value::Null;
    for step in ["enjoy money", "cancel", "enjoy money", "moved", "enjoy free", "cancel"] {
        let (input, plan) = engine(&t, &s).await;
        let (path, action, body) = match step {
            "enjoy money" | "enjoy free" => {
                let id = if step == "enjoy money" { &money } else { &free };
                let u = plan.treat_jar.unlocked_paise;
                ("/api/treats/enjoy", TreatAction::Enjoy { treat_id: id.clone(), expect_unlocked_paise: u }, json!({"treat_id": id, "expect_unlocked_paise": u}))
            }
            "cancel" => {
                let c = last["claim_id"].as_str().unwrap().to_string();
                ("/api/treats/enjoy/cancel", TreatAction::Cancel { claim_id: c.clone() }, json!({"claim_id": c}))
            }
            _ => {
                let tb = last["take_back_id"].as_str().unwrap().to_string();
                ("/api/treats/moved", TreatAction::Moved { take_back_id: tb.clone() }, json!({"take_back_id": tb}))
            }
        };
        let writes = decide(&input, &plan, &action, &mut || "model".to_string()).unwrap_or_else(|r| panic!("{step}: {r:?}"));
        let mut model = input.clone();
        apply(&mut model, &writes);
        let out = ok(&t, &s, path, body).await;
        if let Some(o) = out["open"].as_array().unwrap().last() {
            last = o.clone();
        }
        let (after, _) = engine(&t, &s).await;
        assert_eq!(shape(&after), shape(&model), "{step}");
    }
}

#[tokio::test]
async fn another_person_sees_none_of_it() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name": "Treat H", "kind": "money", "cost": "100"})).await;
    let open = enjoy(&t, &s, &id).await;
    let other = person(&t).await;
    let theirs = get(&t, &other, "/api/treats").await;
    assert_eq!(theirs["jar"]["balance_paise"], 0);
    assert!(theirs["treats"].as_array().unwrap().is_empty() && theirs["open"].as_array().unwrap().is_empty());
    for (path, body) in [
        ("/api/treats/enjoy", json!({"treat_id": id, "expect_unlocked_paise": 0})),
        ("/api/treats/update", json!({"treat_id": id, "name": "Mine now", "kind": "money", "cost": "1"})),
        ("/api/treats/archive", json!({"treat_id": id})),
        ("/api/treats/enjoy/cancel", json!({"claim_id": open["claim_id"]})),
        ("/api/treats/moved", json!({"take_back_id": open["take_back_id"]})),
    ] {
        assert_eq!(post_as(&t, &other, path, body).await.status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn same_enjoy_twice_with_one_key_is_one() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name": "Treat I", "kind": "money", "cost": "100"})).await;
    let body = json!({"treat_id": id, "expect_unlocked_paise": 25_000});
    let auth = s.bearer();
    let headers = [("authorization", auth.as_str()), ("idempotency-key", "treat-once-1")];
    let one = t.call(Method::POST, "/api/treats/enjoy", &headers, Some(body.clone())).await;
    let two = t.call(Method::POST, "/api/treats/enjoy", &headers, Some(body)).await;
    assert_eq!((one.status, two.status), (StatusCode::OK, StatusCode::OK), "{} {}", one.text, two.text);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM treat_claims WHERE user_id = '{}'", s.user_id)).await, 1);
}

#[tokio::test]
async fn an_empty_reserve_blocks_both_a_new_claim_and_a_pending_move() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name":"Coffee","kind":"money","cost":"100"})).await;
    assert_eq!(get(&t, &s, "/api/today").await["treat_jar_paise"], 25_000);
    let open = enjoy(&t, &s, &id).await;
    let t = app_at(Some(t.db.clone()), LATER).await;
    ok(&t, &s, "/api/account/update_balance", json!({"account_id":format!("{p}kotak"),"balance":"100"})).await;
    let page = get(&t, &s, "/api/treats").await;
    assert_eq!(page["available_paise"], 0);
    assert!(page["open"][0]["move_text"].is_null());
    assert_eq!(get(&t, &s, "/api/today").await["treat_jar_paise"], 0);
    assert_eq!(post_as(&t, &s, "/api/treats/enjoy", json!({"treat_id":id,"expect_unlocked_paise":unlocked(&page)})).await.status, StatusCode::CONFLICT);
    assert_eq!(post_as(&t, &s, "/api/treats/moved", json!({"take_back_id":open["take_back_id"]})).await.status, StatusCode::CONFLICT);
    ok(&t, &s, "/api/treats/enjoy/cancel", json!({"claim_id":open["claim_id"]})).await;
    assert_eq!(balance(&t, &p, "kotak").await, 10_000);
}

#[tokio::test]
async fn claims_survive_a_goal_change_and_a_corrected_transfer_is_explicit() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name":"Movie","kind":"money","cost":"250"})).await;
    let open = enjoy(&t, &s, &id).await;
    ok(&t, &s, "/api/treats/moved", json!({"take_back_id":open["take_back_id"]})).await;
    ok(&t, &s, "/api/goals/update", json!({"goal_id":format!("{p}em"),"name":"Emergency","kind":"emergency","target_paise":30000000,"target_date":"2027-01-01","safety_net":true})).await;
    let page = get(&t, &s, "/api/treats").await;
    assert_eq!(page["shortfall_paise"], 0, "{page}");
    assert_eq!(page["filled_paise"], 25_000);
    let mid: String = sqlx::query_scalar("SELECT move_id FROM moves WHERE kind='allocation' AND user_id=?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    ok(&t, &s, "/api/moves/undo", json!({"move_id":mid})).await;
    let page = get(&t, &s, "/api/treats").await;
    assert_eq!(page["shortfall_paise"], 25_000);
    for k in ["balance_paise", "locked_paise", "unlocked_paise"] {
        assert_eq!(page["jar"][k], 0);
    }
}

#[tokio::test]
async fn a_week_only_reward_works_before_scheduling_and_a_scheduled_start_can_be_cancelled() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    exec(&t, &s, "", "UPDATE user_settings SET treat_since=NULL WHERE user_id='{u}'").await;
    let id = create(&t, &s, json!({"name":"Walk","kind":"free","unlock_weeks":1})).await;
    good_week(&t, &s, "2026-12-14").await;
    let next = app_at(Some(t.db.clone()), datetime!(2026-12-29 04:30:00 UTC)).await;
    assert_eq!(enjoy(&next, &s, &id).await["amount_paise"], 0);
    let start = ok(&next, &s, "/api/treats/settings", json!({"on":true})).await;
    assert_eq!(start["starts_on"], "2026-12-30");
    let stop = ok(&next, &s, "/api/treats/settings", json!({"on":false})).await;
    assert!(stop["starts_on"].is_null());
    assert_eq!(stop["jar"]["on"], false);
}

/// The reserve typed as holding `rupees`, as of `at`.
async fn reserve_holds(t: &TestApp, s: &Session, p: &str, rupees: i64, at: OffsetDateTime) {
    let then = app_at(Some(t.db.clone()), at).await;
    ok(&then, s, "/api/account/update_balance", json!({"account_id": format!("{p}kotak"), "balance": rupees.to_string()})).await;
}

fn after(minutes: i64) -> OffsetDateTime {
    LATER + time::Duration::minutes(minutes)
}

/// The money really moved first: Kotak's balance fell, so it no longer covers the treat. "I moved
/// it" is still taken, and moves neither balance a second time.
#[tokio::test]
async fn a_treat_already_moved_at_the_bank_can_still_be_confirmed() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let id = create(&t, &s, json!({"name":"Movie","kind":"money","cost":"250"})).await;
    let open = enjoy(&t, &s, &id).await;
    let hdfc = balance(&t, &p, "hdfc").await;
    let later = app_at(Some(t.db.clone()), after(40)).await;
    let moved = json!({"take_back_id": open["take_back_id"]});
    // Another amount, and money that left before the treat was enjoyed, are not this treat's.
    bank_shows(&t, &s, 100, "10Dec26", LATER, 430_599_991_100, false).await;
    bank_shows(&t, &s, 250, "08Dec26", LATER, 430_599_991_200, false).await;
    reserve_holds(&t, &s, &p, 300, after(10)).await;
    assert!(get(&later, &s, "/api/treats").await["open"][0]["move_text"].is_null());
    assert_eq!(post_as(&later, &s, "/api/treats/moved", moved.clone()).await.status, StatusCode::CONFLICT);

    bank_shows(&t, &s, 250, "10Dec26", after(20), 430_599_991_300, false).await;
    assert_eq!(balance(&t, &p, "kotak").await, 5_000);
    let text = get(&later, &s, "/api/treats").await["open"][0]["move_text"].clone();
    assert_eq!(text, "₹250 has already left Kotak. If it was for this treat, say you moved it");
    let (input, plan) = engine(&later, &s).await;
    let mut model = input.clone();
    apply(&mut model, &decide(&input, &plan, &TreatAction::Moved { take_back_id: open["take_back_id"].as_str().unwrap().into() }, &mut String::new).unwrap());
    ok(&later, &s, "/api/treats/moved", moved.clone()).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_000, hdfc + 25_000), "Kotak fell once");
    let (after, _) = engine(&later, &s).await;
    let balances = |i: &PlanInput| i.accounts.iter().map(|a| (a.id.clone(), a.balance)).collect::<Vec<_>>();
    assert_eq!(balances(&after), balances(&model), "as the model says");
    assert_eq!(post_as(&later, &s, "/api/treats/moved", moved).await.status, StatusCode::CONFLICT, "once");
    // HDFC's own text comes last: it is the same money.
    ok(&later, &s, "/api/ingest/parse", json!({"text": "Dear User, your A/c X1111-credited by Rs.250 on 10Dec26 transfer from ASHA Ref No 430599991301 -BANK"})).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_000, hdfc + 25_000));
}

/// One debit confirms one treat, whichever is said first, and a debit a payment made never does.
#[tokio::test]
async fn one_debit_never_confirms_two_treats() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    good_week(&t, &s, "2026-11-30").await;
    let mut open = Vec::new();
    for name in ["Coffee", "Cake"] {
        let id = create(&t, &s, json!({"name":name,"kind":"money","cost":"100"})).await;
        open.push(enjoy(&t, &s, &id).await["take_back_id"].clone());
    }
    let later = app_at(Some(t.db.clone()), after(40)).await;
    // A shop or a card's bill paid from the reserve is not a move.
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, account_id, occurred_on, direction, amount_paise, category, merchant, source, dedupe_key, created_at)
        VALUES ('{p}shop', '{u}', '{p}kotak', '2026-12-10', 'debit', 10000, 'shopping', 'ACME STORES', 'sms', '{p}shop', '2026-12-10T05:00:00Z'),
               ('{p}bill', '{u}', '{p}kotak', '2026-12-10', 'debit', 10000, 'transfer', 'CRED Club', 'sms', '{p}bill', '2026-12-10T05:00:00Z')").await;
    reserve_holds(&t, &s, &p, 120, after(10)).await;
    for tb in &open {
        assert_eq!(post_as(&later, &s, "/api/treats/moved", json!({"take_back_id": tb})).await.status, StatusCode::CONFLICT);
    }
    exec(&t, &s, &p, "DELETE FROM transactions WHERE txn_id = '{p}bill'").await;
    bank_shows(&t, &s, 100, "10Dec26", after(20), 430_599_991_400, false).await;
    ok(&later, &s, "/api/treats/moved", json!({"take_back_id": open[1]})).await;
    let page = get(&later, &s, "/api/treats").await;
    assert_eq!(page["open"].as_array().unwrap().len(), 1);
    assert!(page["open"][0]["move_text"].is_null(), "{page}");
    assert_eq!(post_as(&later, &s, "/api/treats/moved", json!({"take_back_id": open[0]})).await.status, StatusCode::CONFLICT);
    assert_eq!(balance(&t, &p, "kotak").await, 2_000);
}

/// A part move filled the jar and a treat was enjoyed from it; Emergency then needs nearly all of
/// the month's savings. The ₹250 stays the jar's: the rows still add up to what was moved.
#[tokio::test]
async fn a_raised_goal_never_takes_a_spent_treat_after_a_part_move() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 28000000, '2026-08-02', '2026-08-02T00:00:00Z'), ('{p}bk', 500000, '2026-08-02', '2026-08-02T00:00:00Z')").await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 40000000, base_paise = 40000000 WHERE account_id = '{p}kotak'").await;
    let key = summary(&t, &s).await["period"]["start"].as_str().unwrap().to_string();
    ok(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": key, "amount_paise": 2_000_000, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    good_week(&t, &s, "2026-11-30").await;
    assert_eq!(get(&t, &s, "/api/treats").await["filled_paise"], 100_000);
    let id = create(&t, &s, json!({"name":"Movie","kind":"money","cost":"250"})).await;
    enjoy(&t, &s, &id).await;
    ok(&t, &s, "/api/goals/update", json!({"goal_id":format!("{p}em"),"name":"Emergency","kind":"emergency","target_paise":37_575_000,"target_date":"2026-12-31","safety_net":true})).await;
    let rows = format!("SELECT COALESCE(SUM(c.amount_paise), 0) FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id WHERE g.user_id = '{}' AND c.period_key IS NOT NULL", s.user_id);
    for _ in 0..2 {
        let page = get(&t, &s, "/api/treats").await;
        assert_eq!((page["filled_paise"].as_i64(), page["shortfall_paise"].as_i64()), (Some(25_000), Some(0)), "{page}");
        assert_eq!(count(&t, &rows).await, 1_975_000);
    }
    // Undone and recorded again: the same split.
    let mid: String = sqlx::query_scalar("SELECT move_id FROM moves WHERE kind='allocation' AND user_id=?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    ok(&t, &s, "/api/moves/undo", json!({"move_id": mid})).await;
    let page = get(&t, &s, "/api/treats").await;
    assert_eq!((page["filled_paise"].as_i64(), page["shortfall_paise"].as_i64()), (Some(0), Some(25_000)));
    ok(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": key, "amount_paise": 2_000_000, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    let page = get(&t, &s, "/api/treats").await;
    assert_eq!((page["filled_paise"].as_i64(), page["shortfall_paise"].as_i64()), (Some(25_000), Some(0)), "{page}");
    assert_eq!(count(&t, &rows).await, 1_975_000);
}
