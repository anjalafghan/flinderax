//! `GET /api/export`: everything a person owns leaves in one JSON file, secrets never do, a surprise
//! still sealed for them stays out, and every table in the schema is either exported or on the
//! deny list below with a reason.

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::common::{Res, Session, TestApp, app};

async fn get_as(t: &TestApp, path: &str, s: &Session) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

/// Two people who started and joined Dates: (planner in slot 0, partner in slot 1, couple id).
async fn couple(t: &TestApp, a: &str, b: &str) -> (Session, Session, String) {
    let (a, b) = (t.sign_up(a).await, t.sign_up(b).await);
    let post = |s: &Session, path: &'static str, body: serde_json::Value| {
        let auth = s.bearer();
        async move { t.call(Method::POST, path, &[("authorization", &auth)], Some(body)).await }
    };
    assert!(post(&a, "/api/couple/create", json!({})).await.status.is_success());
    let code = post(&a, "/api/couple/invite", json!({})).await.json["code"].as_str().unwrap().to_string();
    let joined = post(&b, "/api/couple/join", json!({"code": code})).await;
    assert!(joined.status.is_success(), "{}", joined.text);
    let id: String = sqlx::query_scalar("SELECT couple_id FROM couples WHERE user_0 = ?").bind(&a.user_id).fetch_one(&t.db).await.unwrap();
    (a, b, id)
}

const AT: &str = "2026-11-01T10:00:00Z";

/// Private rows for `id` in every ledger table, secrets included.
async fn seed_ledger(t: &TestApp, id: &str) {
    for sql in [
        format!("INSERT INTO accounts (account_id, user_id, name, kind) VALUES ('acc-{id}', '{id}', 'Salary', 'bank')"),
        format!("INSERT INTO balance_figures (account_id, at, paise, source, created_at) VALUES ('acc-{id}', '2026-11-01T09:00:00Z', 100, 'typed', '2026-11-01T09:00:05Z')"),
        format!("INSERT INTO balance_moves (move_id, account_id, at, amount_paise) VALUES ('mv-{id}', 'acc-{id}', '2026-11-01T10:00:00Z', -500)"),
        format!("INSERT INTO balance_snapshots (snapshot_id, user_id, account_id, as_of, balance_paise, source) VALUES ('snap-{id}', '{id}', 'acc-{id}', '2026-11-01', 100, 'typed')"),
        format!("INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('card-{id}', '{id}', 'Everyday', 'ACME', 1, 2)"),
        format!("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, source, raw_text, dedupe_key) VALUES ('t-{id}', '{id}', '2026-11-01', 'debit', 25000, 'ASHA STORES', 'sms', 'Rs 250 spent at ASHA STORES', 'k-{id}')"),
        format!("INSERT INTO merchant_rules (user_id, pattern, category) VALUES ('{id}', 'asha', 'groceries')"),
        format!("INSERT INTO unrecognized_alerts (alert_id, user_id, text) VALUES ('ua-{id}', '{id}', 'odd text')"),
        format!("INSERT INTO statement_imports (import_id, user_id, rows) VALUES ('imp-{id}', '{id}', 3)"),
        format!("INSERT INTO statement_profiles (user_id, signature, mapping_json) VALUES ('{id}', 'sig', '{{}}')"),
        format!("INSERT INTO ingest_keys (user_id, key_hash) VALUES ('{id}', 'hash-secret-{id}')"),
        format!("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes) VALUES ('tok-{id}', '{id}', 'mcp', 'token-hash-secret-{id}', 'dates:read')"),
        format!("INSERT INTO audit_log (token_id, user_id, method, route, status) VALUES ('tok-{id}', '{id}', 'GET', '/api/dates/jar', 200)"),
        // Money (Stage 2): every created_at is bound, as the app does.
        format!("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('inc-{id}', '{id}', 'Pay', 100, 1, 'acc-{id}', '{AT}')"),
        format!("INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('com-{id}', '{id}', 'Rent', 100, 1, 'acc-{id}', '{AT}')"),
        // S6-R1: a card EMI in the payments list, paused for a month.
        format!("INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, bucket, card_id, paused_until, created_at) VALUES ('com-emi-{id}', '{id}', 'Phone EMI', 100, 1, 'savings', 'card-{id}', '2027-01', '{AT}')"),
        format!("INSERT INTO goals (goal_id, user_id, name, target_paise, created_at) VALUES ('g-{id}', '{id}', 'Backup', 1000, '{AT}')"),
        format!("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('g-{id}', 100, '2026-11-01', '{AT}')"),
        format!("INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES ('g-{id}', '2026-11-01', '{AT}')"),
        format!("INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at) VALUES ('bsa-{id}', '{id}', 'com-{id}', '2027-01-01', 100, '{AT}')"),
        format!("INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at) VALUES ('m-{id}', '{id}', 'allocation', '2026-11-01', 100, 'moved', '{AT}')"),
        format!("INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at) VALUES ('{id}', 'income', 'inc-{id}', 'acc-{id}', '2026-11-01', 'Pay', 100, '{AT}')"),
        format!("INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, created_at) VALUES ('cs-{id}', 'card-{id}', 100, 100, '{AT}')"),
        format!("INSERT INTO card_art (card_id, file, name, width, height, moment, turn, created_at) VALUES ('card-{id}', 'c{id}', 'A card', 1, 1, 1, 1, '{AT}')"),
        format!("INSERT INTO card_payments (txn_id, user_id, card_id, created_at) VALUES ('t-{id}', '{id}', 'card-{id}', '{AT}')"),
        format!("INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, created_at) VALUES ('emi-{id}', 'card-{id}', 'Phone', 100, 600, 6, '{AT}')"),
        format!("INSERT INTO pending_charges (charge_id, card_id, label, amount_paise, created_at) VALUES ('pc-{id}', 'card-{id}', 'Hold', 100, '{AT}')"),
        format!("INSERT INTO user_settings (user_id, holder_names) VALUES ('{id}', 'A KUMAR')"),
        format!("INSERT INTO reminder_feeds (user_id, token, created_at) VALUES ('{id}', 'feed-secret-{id}', '{AT}')"),
        format!("INSERT INTO reserve_answers (answer_id, user_id, txn_id, kind, amount_paise, goal_id, position, created_at) VALUES ('ra-{id}', '{id}', 't-{id}', 'want', 25000, 'g-{id}', 0, '{AT}')"),
        format!("INSERT INTO reserve_before_answers (answer_id, user_id, account_id, batch_id, window_start, kind, amount_paise, position, created_at) VALUES ('rb-{id}', '{id}', 'acc-{id}', 'b-{id}', '2026-10-27', 'invested', 100, 0, '{AT}')"),
        format!("INSERT INTO balance_checks (check_id, account_id, txn_id, at, expected_paise, bank_paise, created_at) VALUES ('bc-{id}', 'acc-{id}', 't-{id}', '{AT}', 100, 200, '{AT}')"),
        // Stage 3: money taken back out of an envelope, and the move that brought it back.
        format!("INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, contribution_id, to_spending, on_day, move_id, created_at) VALUES ('tb-{id}', '{id}', 'g-{id}', 'take_back', 100, NULL, 1, '2026-11-01', 'm-{id}', '{AT}')"),
        // S6-R1: an envelope bought on a card, held as the card's money.
        format!("INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, to_spending, on_day, card_id, created_at) VALUES ('tb-card-{id}', '{id}', 'g-{id}', 'bought', 100, 0, '2026-11-02', 'card-{id}', '{AT}')"),
        // Money-first cutover: a Dates payment the person said was not one date (D7).
        format!("INSERT INTO date_group_skips (user_id, txn_id, created_at) VALUES ('{id}', 't-{id}', '{AT}')"),
    ] {
        t.exec(&sql).await;
    }
}

#[tokio::test]
async fn export_needs_a_session() {
    let t = app().await;
    assert_eq!(t.get("/api/export").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn export_has_every_kept_table_and_no_secrets() {
    let t = app().await;
    let (a, b, couple) = couple(&t, "exporta", "exportb").await;
    seed_ledger(&t, &a.user_id).await;
    seed_ledger(&t, &b.user_id).await;
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (9001, '{couple}', 'Kite flying', 'outdoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (id, couple_id, activity_id, outcome, share_token) VALUES (9002, '{couple}', 9001, 'did_it', 'envelope-secret-token')")).await;
    t.exec("INSERT INTO joy_memories (history_id, who, line) VALUES (9002, 0, 'the rain')").await;
    t.exec(&format!("INSERT INTO joy_checkins (couple_id, who, day, energy) VALUES ('{couple}', 0, '2026-12-01', 'low')")).await;
    // The partner's private answer for the same day, with a vibe nobody else has.
    t.exec(&format!("INSERT INTO joy_checkins (couple_id, who, day, energy, budget, vibe) VALUES ('{couple}', 1, '2026-12-01', 'high', 4242424, 'partner-only-vibe')")).await;
    t.exec(&format!("INSERT INTO joy_settlements (couple_id, payer, amount_paise, on_day) VALUES ('{couple}', 1, 500, '2026-12-01')")).await;

    let r = get_as(&t, "/api/export", &a).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.headers["content-disposition"].to_str().unwrap().starts_with("attachment; filename=\"joy-"));
    let data = &r.json["data"];
    for k in [
        "accounts", "balance_snapshots", "balance_history", "balance_figures", "balance_moves", "cards", "statement_imports", "statement_profiles", "transactions",
        "merchant_rules", "unrecognized_alerts", "audit_log", "income_sources", "commitments", "goals", "goal_contributions", "goal_skips",
        "bill_set_asides", "moves", "auto_postings", "card_snapshots", "card_art", "card_payments", "card_emis", "pending_charges", "user_settings", "reminder_feeds",
        "reserve_answers", "reserve_before_answers", "balance_checks", "take_backs", "date_group_skips",
    ] {
        assert!(!data[k].as_array().unwrap_or_else(|| panic!("missing {k}")).is_empty(), "{k} is empty");
    }
    // Only their own money: the partner's account never comes along.
    assert_eq!(data["accounts"][0]["account_id"], format!("acc-{}", a.user_id));
    assert!(!r.text.contains(&format!("acc-{}", b.user_id)));
    assert_eq!(data["transactions"][0]["raw_text"], "Rs 250 spent at ASHA STORES");
    // The person's own note is a column of the row (money-first cutover, D1); blank until a statement fills it.
    assert!(data["transactions"][0].get("note").is_some_and(|n| n.is_null()), "transactions.note is exported");
    // What a wallet's texts call it and its default category are columns of the account (section 2).
    for c in ["text_names", "default_category"] {
        assert!(data["accounts"][0].get(c).is_some(), "accounts.{c} is exported");
    }
    // Who pays a payment and its pause are columns of the payment (S6-R1).
    let emi = data["commitments"].as_array().unwrap().iter().find(|c| c["commitment_id"] == format!("com-emi-{}", a.user_id)).expect("the card EMI");
    assert_eq!((emi["card_id"].as_str(), emi["paused_until"].as_str()), (Some(format!("card-{}", a.user_id).as_str()), Some("2027-01")));
    let held = data["take_backs"].as_array().unwrap().iter().find(|t| t["take_back_id"] == format!("tb-card-{}", a.user_id)).expect("the card purchase");
    assert_eq!(held["card_id"].as_str(), Some(format!("card-{}", a.user_id).as_str()), "take_backs.card_id is exported");
    assert_eq!(data["date_group_skips"][0]["txn_id"], format!("t-{}", a.user_id));
    for k in [
        "slips", "dates", "memories", "tasks", "date_photos", "date_payments", "checkins", "month_budget", "settings", "pairs",
        "other_spending", "regulars", "nights", "peeks", "draws", "settlements",
    ] {
        assert!(data["dates"][k].is_array(), "missing dates.{k}");
    }
    assert_eq!(data["dates"]["memories"][0]["line"], "the rain");
    // Only your own check-in: "meet in the middle" never reveals the partner's answers.
    assert_eq!(data["dates"]["checkins"].as_array().unwrap().len(), 1);
    assert_eq!(data["dates"]["checkins"][0]["who"], 0);
    assert_eq!(data["dates"]["checkins"][0]["energy"], "low");
    assert!(!r.text.contains("partner-only-vibe") && !r.text.contains("4242424"), "a's export shows b's check-in");
    let theirs = get_as(&t, "/api/export", &b).await;
    assert_eq!(theirs.json["data"]["dates"]["checkins"].as_array().unwrap().len(), 1);
    assert_eq!(theirs.json["data"]["dates"]["checkins"][0]["vibe"], "partner-only-vibe");
    assert_eq!(data["dates"]["settlements"][0]["amount_paise"], 500);
    assert!(data["dates"]["slips"].as_array().unwrap().iter().any(|s| s["title"] == "Kite flying"));

    // The feed link is a secret; the row (when it was made) is not.
    assert_eq!(data["reminder_feeds"][0]["created_at"], AT);
    assert!(data["reminder_feeds"][0].get("token").is_none());
    for id in ["inc", "com", "g", "bsa", "m", "cs", "emi", "pc", "ra", "rb", "bc", "tb", "t"] {
        assert!(!r.text.contains(&format!("\"{id}-{}\"", b.user_id)), "{id}: the partner's money never comes along");
    }
    assert_eq!(data["user_settings"].as_array().unwrap().len(), 1);
    for secret in ["envelope-secret-token", "feed-secret-", "hash-secret-", "token-hash-secret-", "$argon2", "user_password", "share_token", "key_hash", "token_hash"] {
        assert!(!r.text.contains(secret), "export leaks {secret}");
    }
    for k in ["users", "ingest_keys", "api_tokens", "couple_invites", "idempotency_keys", "push_subscriptions"] {
        assert!(data.get(k).is_none(), "{k} must not be exported");
    }
}

/// What `TOKEN_DENIED` keeps a scoped token from reading route by route (week, treats, people,
/// health, reminders, the token audit log) it does not get through the export either.
const TOKEN_HIDDEN: &[&str] = &[
    "habit_versions", "habit_outings", "habit_choices", "habit_hours", "habit_energy",
    "personal_habits", "personal_habit_days", "practice_months", "practice_days", "week_ticks", "week_results", "treats", "treat_claims", "treat_months", "treat_jar", "people", "person_dates", "person_facts", "followups",
    "catch_ups", "health_marks", "reminder_feeds", "audit_log",
];

#[tokio::test]
async fn a_token_export_leaves_out_what_the_token_rules_deny() {
    use sha2::Digest;
    let t = app().await;
    let a = t.sign_up("tokexporta").await;
    seed_ledger(&t, &a.user_id).await;
    let token = format!("joy_{}", nanoid::nanoid!(48));
    let hash: String = sha2::Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at) VALUES ('tok-export', ?, 'test', ?, '[\"money:read\",\"dates:read\"]', '2025-11-24T16:00:00Z')")
        .bind(&a.user_id)
        .bind(&hash)
        .execute(&t.db)
        .await
        .unwrap();
    let by_token = t.call(Method::GET, "/api/export", &[("authorization", &format!("Bearer {token}"))], None).await;
    assert_eq!(by_token.status, StatusCode::OK, "{}", by_token.text);
    let by_session = get_as(&t, "/api/export", &a).await;
    for k in TOKEN_HIDDEN {
        assert!(by_session.json["data"].get(k).is_some(), "a session export has {k}");
        assert!(by_token.json["data"].get(k).is_none(), "a token export must not have {k}");
    }
    // The rest still comes.
    assert!(!by_token.json["data"]["transactions"].as_array().unwrap().is_empty());
    // Every hidden table is one whose route a token is denied: keep the two lists in step.
    for (route, table) in [("/api/week", "week_ticks"), ("/api/treats", "treats"), ("/api/people", "people"), ("/api/health", "health_marks"), ("/api/reminders", "reminder_feeds"), ("/api/tokens", "audit_log")] {
        assert!(joy::http::tokens::scopes::denied(route), "{route} is no longer denied to tokens");
        assert!(TOKEN_HIDDEN.contains(&table));
    }
}

#[tokio::test]
async fn a_partners_line_stays_out_of_your_export_until_you_write_yours() {
    let t = app().await;
    let (a, b, couple) = couple(&t, "linesa", "linesb").await;
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (9201, '{couple}', 'Walk', 'outdoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (id, couple_id, activity_id, outcome, surprise, revealed, drawn_by) VALUES (9202, '{couple}', 9201, 'did_it', 0, 0, 0)")).await;
    t.exec("INSERT INTO joy_memories (history_id, who, line) VALUES (9202, 0, 'a-only-line')").await;
    let lines = |r: &Res| r.json["data"]["dates"]["memories"].as_array().unwrap().iter().filter_map(|m| m["line"].as_str().map(String::from)).collect::<Vec<_>>();
    let b1 = get_as(&t, "/api/export", &b).await;
    assert!(lines(&b1).is_empty(), "A's line shows before B wrote theirs: {:?}", lines(&b1));
    assert!(!b1.text.contains("a-only-line"));
    assert_eq!(lines(&get_as(&t, "/api/export", &a).await), ["a-only-line"], "you always see your own");
    t.exec("INSERT INTO joy_memories (history_id, who, line) VALUES (9202, 1, 'b-line')").await;
    let mut both = lines(&get_as(&t, "/api/export", &b).await);
    both.sort();
    assert_eq!(both, ["a-only-line", "b-line"]);
}

#[tokio::test]
async fn a_surprise_sealed_for_you_stays_out_of_your_export() {
    let t = app().await;
    let (a, b, couple) = couple(&t, "sealeda", "sealedb").await;
    // b (slot 1) keeps "Secret supper" as an unrevealed surprise for a.
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (9101, '{couple}', 'Secret supper', 'indoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (id, couple_id, activity_id, outcome, surprise, revealed, drawn_by) VALUES (9102, '{couple}', 9101, 'did_it', 1, 0, 1)")).await;
    t.exec("INSERT INTO joy_memories (history_id, who, line) VALUES (9102, 1, 'hidden line')").await;
    t.exec("INSERT INTO joy_tasks (history_id, who, task) VALUES (9102, 1, 'book the table')").await;
    t.exec("INSERT INTO joy_history_photos (history_id, file) VALUES (9102, 'sealed.jpg')").await;
    t.exec(&format!("INSERT INTO joy_peeks (couple_id, activity_id, who) VALUES ('{couple}', 9101, 1)")).await;
    t.exec(&format!("INSERT INTO joy_draws (couple_id, activity_id, who, probability, pool_size) VALUES ('{couple}', 9101, 1, 0.5, 2)")).await;

    // A surprise b planned and then cancelled: the app gives the slip back, so it is exported.
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (9103, '{couple}', 'Called off picnic', 'outdoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (id, couple_id, activity_id, outcome, surprise, revealed, drawn_by) VALUES (9104, '{couple}', 9103, 'cancelled', 1, 0, 1)")).await;

    let mine = get_as(&t, "/api/export", &a).await;
    let dates = &mine.json["data"]["dates"];
    assert!(dates["slips"].as_array().unwrap().iter().any(|s| s["id"] == 9103), "a cancelled surprise's slip is given back");
    assert!(dates["dates"].as_array().unwrap().iter().any(|d| d["id"] == 9104), "a cancelled surprise's date is exported");
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    for hidden in ["Secret supper", "hidden line", "book the table", "sealed.jpg"] {
        assert!(!mine.text.contains(hidden), "a's export shows the sealed surprise: {hidden}");
    }
    // Nor does any row point at it (a draw or a put-back of the sealed slip).
    for (key, rows) in mine.json["data"]["dates"].as_object().unwrap() {
        for row in rows.as_array().unwrap() {
            for col in ["id", "activity_id", "a_id", "b_id", "history_id", "plan_b"] {
                let v = row.get(col).and_then(serde_json::Value::as_i64);
                assert!(!matches!(v, Some(9101 | 9102)), "dates.{key}.{col} points at the sealed surprise");
            }
        }
    }

    // The one planning it has all of it.
    let theirs = get_as(&t, "/api/export", &b).await;
    for shown in ["Secret supper", "hidden line", "book the table", "sealed.jpg"] {
        assert!(theirs.text.contains(shown), "b's export lacks {shown}");
    }
    assert_eq!(theirs.json["data"]["dates"]["peeks"].as_array().unwrap().len(), 1);
    assert_eq!(theirs.json["data"]["dates"]["draws"].as_array().unwrap().len(), 1);
}

/// A value the export can't turn into JSON is a 500 that names the table and column, never a
/// silent `null` in a file someone keeps as their copy.
#[tokio::test]
async fn export_fails_on_a_value_it_cannot_read() {
    let t = app().await;
    let s = t.sign_up("badvalue").await;
    let id = &s.user_id;
    t.exec(&format!("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, source, dedupe_key) VALUES ('t-{id}', '{id}', '2026-11-01', 'debit', 25000, 'CAFE EXAMPLE', 'sms', 'k-{id}')")).await;
    assert_eq!(get_as(&t, "/api/export", &s).await.status, StatusCode::OK);
    t.exec(&format!("UPDATE transactions SET merchant = x'00ff' WHERE txn_id = 't-{id}'")).await;
    let r = get_as(&t, "/api/export", &s).await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", r.text);
    assert_eq!(r.json["message"], "The export could not read transactions.merchant", "{}", r.text);
}

#[tokio::test]
async fn no_couple_means_no_dates_section() {
    let t = app().await;
    let s = t.sign_up("loneexport").await;
    let r = get_as(&t, "/api/export", &s).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["data"]["accounts"].is_array());
    assert!(r.json["data"].get("dates").is_none());
}

/// Tables that never leave in a download, each with why.
const DENIED: &[(&str, &str)] = &[
    ("_sqlx_migrations", "bookkeeping, not anyone's data"),
    ("users", "the password hash and role; the user name is not worth the risk of the row"),
    ("api_tokens", "credentials: exporting them would keep a remote connector authorized"),
    ("ingest_keys", "a hash of the SMS forwarder's key"),
    ("push_subscriptions", "device endpoints and keys, dropped on every copy"),
    ("push_sent", "which digests went out, kept 14 days so a doubled run sends nothing"),
    ("idempotency_keys", "replay records of recent requests: kept 7 days, pruned daily by `http::housekeeping`"),
    ("server_errors", "per-route 5xx counts, nobody's data"),
    ("couples", "membership only; the export is already scoped by it"),
    ("couple_invites", "hashes of join codes"),
    ("joy_seed_activities", "the starter packs every couple shares, not owned by anyone"),
];

#[tokio::test]
async fn every_table_is_exported_or_deliberately_left_out() {
    let t = app().await;
    let source = include_str!("../../src/http/export.rs");
    let tables: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .fetch_all(&t.db)
        .await
        .unwrap();
    let mut missing = vec![];
    for name in &tables {
        // A table is exported when a query reads FROM it; one only JOINed to scope rows is not.
        let exported = source.contains(&format!("FROM {name} "));
        let denied = DENIED.iter().any(|(d, _)| d == name);
        assert!(!(exported && denied), "{name} is both exported and denied");
        if !exported && !denied {
            missing.push(name.clone());
        }
    }
    assert!(missing.is_empty(), "tables neither exported nor denied (export them in src/http/export.rs or deny them here with a reason): {missing:?}");
    for (d, _) in DENIED {
        assert!(tables.iter().any(|n| n == d), "{d} is denied but no longer exists");
    }
    // Stage 3: take backs are a person's own (by `user_id`), and come after the envelopes' money and
    // the moves they point at (parents before children).
    let at = |needle: &str| source.find(needle).unwrap_or_else(|| panic!("export.rs reads {needle}"));
    let take_backs = at("FROM take_backs WHERE user_id = ?");
    assert!(take_backs > at("FROM goal_contributions "), "take_backs after goal_contributions");
    assert!(take_backs > at("FROM moves WHERE user_id = ?"), "take_backs after moves");
    // Stage 4: every new table is a person's own, by `user_id`, parents before children.
    for t in ["week_ticks", "week_results", "treats", "treat_claims", "treat_months", "treat_jar", "people", "person_dates", "person_facts", "followups", "catch_ups", "health_marks"] {
        at(&format!("FROM {t} WHERE user_id = ?"));
    }
    // Money-first cutover: the "Not one date" answers are a person's own, after the transactions
    // they point at.
    assert!(at("FROM date_group_skips WHERE user_id = ?") > at("FROM transactions WHERE user_id = ?"), "date_group_skips after transactions");
    let people = at("FROM people WHERE user_id = ?");
    for child in ["person_dates", "person_facts", "followups", "catch_ups"] {
        assert!(at(&format!("FROM {child} WHERE user_id = ?")) > people, "{child} after people");
    }
    let claims = at("FROM treat_claims WHERE user_id = ?");
    assert!(claims > take_backs && claims > at("FROM treats WHERE user_id = ?"), "treat_claims after take_backs and treats");
    assert!(at("FROM treat_jar WHERE user_id = ?") > at("FROM goal_contributions "), "treat_jar after goal_contributions");
}
