//! The Date Jar's API: the old app's Dates tests, ported as they were (one module each under
//! `jar/`), and the tests the port adds (below).

mod dates_api;
mod dates_groups;
mod dates_kept;
mod dates_pages_golden;
mod dates_regulars;
mod dates_sealed;

use axum::http::StatusCode;
use joy::{http::build_router, state::AppState};
use serde_json::json;

use crate::common::{self, Res, TestApp};

async fn get_as(t: &TestApp, path: &str, token: &str) -> Res {
    t.call(axum::http::Method::GET, path, &[("authorization", &format!("Bearer {token}"))], None).await
}

async fn post_as(t: &TestApp, path: &str, token: &str, body: serde_json::Value) -> Res {
    t.call(axum::http::Method::POST, path, &[("authorization", &format!("Bearer {token}"))], Some(body)).await
}

/// Two people who started and joined Dates the usual way: (planner, partner, couple id).
async fn couple(t: &TestApp, a: &str, b: &str) -> (String, String, String) {
    let (a, b) = (t.sign_up(a).await, t.sign_up(b).await);
    assert!(post_as(t, "/api/couple/create", &a.token, json!({})).await.status.is_success());
    let code = post_as(t, "/api/couple/invite", &a.token, json!({})).await.json["code"].as_str().unwrap().to_string();
    let joined = post_as(t, "/api/couple/join", &b.token, json!({"code": code})).await;
    assert!(joined.status.is_success(), "{}", joined.text);
    let id: String = sqlx::query_scalar("SELECT couple_id FROM couples WHERE user_0 = ?").bind(&a.user_id).fetch_one(&t.db).await.unwrap();
    (a.token, b.token, id)
}

async fn slip_id(t: &TestApp, couple: &str, title: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM joy_activities WHERE couple_id = ? AND title = ?").bind(couple).bind(title).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn old_signed_photo_link_still_opens() {
    // A link the old crate signed with `DATES_URL_KEY` = `fixtures/old_photo_link_key.txt` (the key
    // `AppState::for_tests` signs with), for photo 1 of kept date 1, good until 2126.
    let link = include_str!("../fixtures/old_photo_link.txt").trim();
    assert_eq!(include_str!("../fixtures/old_photo_link_key.txt").trim().as_bytes(), joy::state::TEST_URL_KEY);
    let t = common::app().await;
    let couple = format!("oldlink{}", nanoid::nanoid!(8, &nanoid::alphabet::SAFE[2..]));
    t.exec(&format!("INSERT INTO couples (couple_id) VALUES ('{couple}')")).await;
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (1, '{couple}', 'Sunset walk', 'outdoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (id, couple_id, activity_id, outcome) VALUES (1, '{couple}', 1, 'did_it')")).await;
    t.exec("INSERT INTO joy_history_photos (id, history_id, file) VALUES (1, 1, '1-old.jpg')").await;
    let dir = joy::state::test_photos_dir().join(&couple);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("1-old.jpg"), b"\xff\xd8the old photo").unwrap();

    let r = t.get(link).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.headers["content-type"], "image/jpeg");
    assert!(r.text.ends_with("the old photo"));
    // A link signed with any other key does not open it.
    let forged = link.replace("sig=d", "sig=e");
    assert_eq!(t.get(&forged).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn draw_never_offers_archived_or_sealed() {
    let t = common::app().await;
    let (rohit, neha, c) = couple(&t, "drawrohit", "drawneha").await;
    let all: Vec<(i64, String)> = sqlx::query_as("SELECT id, title FROM joy_activities WHERE couple_id = ? ORDER BY id").bind(&c).fetch_all(&t.db).await.unwrap();
    assert!(all.len() > 4, "the starter jar");
    // Rohit keeps one as a surprise for Neha; one more is archived.
    let (sealed, sealed_title) = all[0].clone();
    let (archived, archived_title) = all[1].clone();
    let r = post_as(&t, &format!("/api/dates/accept/{sealed}"), &rohit, json!({"surprise": true})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(post_as(&t, &format!("/api/dates/slips/{archived}/archive"), &rohit, json!({})).await.status, StatusCode::OK);
    // Only these two remain drawable besides a handful, so the draw comes round to every slip.
    let keep: Vec<i64> = all.iter().skip(2).take(3).map(|(id, _)| *id).collect();
    let keep_list = keep.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    t.exec(&format!("UPDATE joy_activities SET archived = 1 WHERE couple_id = '{c}' AND id NOT IN ({sealed}, {archived}, {keep_list})")).await;
    assert_eq!(slip_id(&t, &c, &archived_title).await, archived);

    for (who, token) in [("neha", &neha), ("rohit", &rohit)] {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..30 {
            let r = post_as(&t, "/api/dates/pick", token, json!({})).await;
            assert_eq!(r.status, StatusCode::OK, "{}", r.text);
            assert!(!r.text.contains(&archived_title), "{who} was offered an archived slip: {}", r.text);
            if who == "neha" {
                assert!(!r.text.contains(&sealed_title), "neha was offered her own surprise: {}", r.text);
            }
            if let Some(id) = r.json["activity"]["id"].as_i64() {
                assert_ne!(id, archived);
                seen.insert(id);
            }
            let preview = get_as(&t, "/api/dates/preview-draw", token).await;
            assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
            assert!(!preview.text.contains(&archived_title), "{}", preview.text);
            if who == "neha" {
                assert!(!preview.text.contains(&sealed_title), "{}", preview.text);
            }
        }
        assert!(!seen.is_empty(), "{who} drew something");
        assert!(seen.iter().all(|id| keep.contains(id) || *id == sealed), "{who}: {seen:?}");
    }
}

#[tokio::test]
async fn removed_endpoints_are_404() {
    let t = common::app().await;
    let (rohit, _neha, c) = couple(&t, "gonerohit", "goneneha").await;
    let id = slip_id(&t, &c, "Cook together").await;
    // The savings jar, quiet marks and vetoes: none of their paths answer any more.
    for path in [
        "/api/dates/savings/add".to_string(),
        "/api/dates/savings/goal".to_string(),
        "/api/dates/savings/keep".to_string(),
        "/api/dates/savings/1/delete".to_string(),
        format!("/api/dates/slips/{id}/want"),
        format!("/api/dates/slips/{id}/unveto"),
        "/api/dates/slips/vetoes/clear".to_string(),
    ] {
        let r = post_as(&t, &path, &rohit, json!({"amount": "100", "id": id, "level": "want"})).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{path}: {}", r.text);
    }
    // And the pages no longer carry them.
    let kept = get_as(&t, "/api/dates/kept", &rohit).await;
    assert_eq!(kept.status, StatusCode::OK);
    assert!(kept.json.get("savings").is_none(), "{}", kept.text);
    let slips = get_as(&t, "/api/dates/slips", &rohit).await.text;
    assert!(!slips.contains("my_want") && !slips.contains("both_want") && !slips.contains("vetoed_by"), "{slips}");
    let card = post_as(&t, "/api/dates/pick", &rohit, json!({})).await;
    assert!(card.json.get("can_veto").is_none(), "{}", card.text);
}

/// From the old `tests/api/paseto_compat.rs`, as it was: a session token issued by rusty_paseto 0.9
/// (fixed test key, expiry 2100) must still parse after a crate upgrade.
#[test]
fn tokens_issued_before_the_upgrade_still_parse() {
    use rusty_paseto::prelude::{Key, PasetoSymmetricKey};
    const KEY: [u8; 32] = [42u8; 32];
    const ISSUED_BY_0_9: &str = "v4.local.IOWODoMxHCx_CB5qv9If5_rkbTLpnfTtzzng6_-dLJ70iOhs7-GPF7L1lJuT8Fku0s07poGI6rNBX33zRBaeQQPKQw4pCZ4THVchoe5gu8TYBTe4LxpCeFPEeqo69I1DTyTrLmWKfz3o_HZSC6hu5b5BrZ0UE-hZYJyEL7ViTyeiaOpZID52r8JeEAP_DDJsa33r4E6uWkA1NJUDAAPWXzbKc4GZNt7Qvvra0xrbkOXH39v8M1WLnQlkuSCH5SdME0DAPUk1H7wYwEnR";
    let key = PasetoSymmetricKey::from(Key::from(&KEY));
    let claims = rusty_paseto::prelude::PasetoParser::<rusty_paseto::core::V4, rusty_paseto::core::Local>::default()
        .parse(ISSUED_BY_0_9, &key)
        .expect("a token from the previous crate version must still parse");
    assert_eq!(claims["sub"], "user-123");
    assert_eq!(claims["role"], "user");
    assert_eq!(claims["tv"], 3);
}

/// `/api/couple/join` while other people write: it read the invite in a deferred transaction and
/// then wrote, so a write committed in between left it with a stale snapshot (SQLITE_BUSY_SNAPSHOT,
/// which the busy timeout does not wait out) and a 500. A real WAL file with several connections,
/// as in production.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn join_survives_concurrent_writes() {
    let dir = std::env::temp_dir().join(format!("joy-join-race-{}-{}", std::process::id(), nanoid::nanoid!(8)));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("race.db").display());
    let db = joy::db::connect_and_migrate(&url).await.unwrap();
    let t = TestApp { app: build_router(AppState::for_tests(db.clone())), db: db.clone() };
    const PAIRS: usize = 12;
    let mut pairs = Vec::new();
    // Each person from an address of their own: sign-ups are limited per address.
    let person = async |label: &str| {
        let n = common::COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (name, ip) = (format!("{label}{n}"), format!("10.88.{}.{}", n / 250, n % 250));
        let creds = json!({"user_name": name, "user_password": common::PASSWORD, "signup_code": common::SIGNUP_CODE});
        let from = [("fly-client-ip", ip.as_str())];
        assert_eq!(t.call(axum::http::Method::POST, "/api/common/register", &from, Some(creds.clone())).await.status, StatusCode::OK);
        let login = t.call(axum::http::Method::POST, "/api/common/login", &from, Some(creds)).await;
        login.json["access_token"].as_str().unwrap().to_string()
    };
    for _ in 0..PAIRS {
        let (a, b) = (person("racea").await, person("raceb").await);
        assert!(post_as(&t, "/api/couple/create", &a, json!({})).await.status.is_success());
        let code = post_as(&t, "/api/couple/invite", &a, json!({})).await.json["code"].as_str().unwrap().to_string();
        pairs.push((b, code));
    }
    // Someone else keeps writing the whole time.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (db, stop) = (db.clone(), stop.clone());
        tokio::spawn(async move {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                sqlx::query("UPDATE couple_invites SET expires_at = expires_at").execute(&db).await.unwrap();
                tokio::task::yield_now().await;
            }
        })
    };
    let joins: Vec<_> = pairs
        .into_iter()
        .map(|(token, code)| {
            let t = t.clone();
            tokio::spawn(async move { post_as(&t, "/api/couple/join", &token, json!({"code": code})).await })
        })
        .collect();
    let mut results = Vec::new();
    for j in joins {
        results.push(j.await.unwrap());
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    writer.await.unwrap();
    for r in results {
        assert!(r.status.is_success(), "{}: {}", r.status, r.text);
    }
    assert_eq!(t.scalar("SELECT COUNT(*) FROM couples WHERE user_1 IS NOT NULL").await, PAIRS as i64);
    db.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// The partner's share and a settling up are typed in rupees and read by the server.
#[tokio::test]
async fn dates_money_is_typed_in_rupees() {
    let t = common::app().await;
    let n = common::COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (a, _b, couple_id) = couple(&t, &format!("typeda{n}"), &format!("typedb{n}")).await;
    let r = post_as(&t, "/api/joy/partner", &a, json!({"partner": "₹2,000.5"})).await;
    assert!(r.status.is_success(), "{}", r.text);
    let share: String = sqlx::query_scalar("SELECT value FROM joy_settings WHERE couple_id = ? AND key = 'COVERS_1'").bind(&couple_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(share, "200050");
    let r = post_as(&t, "/api/joy/partner", &a, json!({"partner": "2.345"})).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("partner")), "{}", r.text);

    let r = post_as(&t, "/api/joy/settle", &a, json!({"you_paid": true, "amount": "1,500.25", "note": "dinner"})).await;
    assert!(r.status.is_success(), "{}", r.text);
    let paid: i64 = sqlx::query_scalar("SELECT amount_paise FROM joy_settlements WHERE couple_id = ?").bind(&couple_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(paid, 150_025);
    for bad in ["0", "abc", ""] {
        let r = post_as(&t, "/api/joy/settle", &a, json!({"you_paid": true, "amount": bad})).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("amount")), "{bad}: {}", r.text);
    }
}

#[tokio::test]
async fn a_made_keepsake_shows_on_every_page_and_goes_with_its_date() {
    let t = common::app().await;
    let (a, b, c) = couple(&t, "madeanna", "madebela").await;
    let (_, _, other) = couple(&t, "madecara", "madedina").await;
    // An evening that never was a slip: the whole point.
    let on = "2026-03-14";
    let r = post_as(&t, "/api/dates/history/custom", &a, json!({"title": "A walk", "place": "", "setting": "local", "on": on, "cost": ""})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id: i64 = sqlx::query_scalar("SELECT id FROM joy_history WHERE couple_id = ?").bind(&c).fetch_one(&t.db).await.unwrap();
    let file = format!("k{id}-00000000000000aa");
    t.exec(&format!("INSERT INTO joy_keepsakes (history_id, file, name, open, close, width, height, moment, turn) VALUES ({id}, '{file}', 'A donut', 'One more', 'Save it', 560, 480, 20, 48)")).await;
    let dir = joy::state::test_photos_dir().join(&c);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{file}.webp")), b"still").unwrap();
    std::fs::write(dir.join(format!("{file}.pack")), b"frames").unwrap();

    let year = get_as(&t, "/api/dates/year/2026", &b).await.json;
    let month = get_as(&t, "/api/dates/year/2026/3", &b).await.json;
    let kept = get_as(&t, "/api/dates/kept", &b).await.json;
    let made = &kept["months"][0]["items"][0]["made"];
    for m in [made, &year["keepsakes"][0]["made"], &month["entries"][0]["made"]] {
        assert_eq!((m["name"].as_str(), m["moment"].as_i64(), m["turn"].as_i64()), (Some("A donut"), Some(20), Some(48)), "{m}");
    }
    let (still, pack) = (made["still"].as_str().unwrap().to_string(), made["pack"].as_str().unwrap().to_string());
    let got = t.get(&still).await;
    assert_eq!((got.status, got.text.as_str(), got.headers["content-type"].to_str().unwrap()), (StatusCode::OK, "still", "image/webp"));
    assert_eq!(t.get(&pack).await.text, "frames");
    // The signature is for this file only, and without one there is nothing.
    assert_eq!(t.get(&still.replace(".webp", ".pack")).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.get(still.split('?').next().unwrap()).await.status, StatusCode::FORBIDDEN);

    // A surprise that is not revealed: gone from the pages, and its old link opens nothing.
    t.exec(&format!("UPDATE joy_history SET surprise = 1, revealed = 0, drawn_by = 0 WHERE id = {id}")).await;
    assert!(get_as(&t, "/api/dates/kept", &b).await.json["months"][0]["items"][0].get("made").is_none());
    assert_eq!(t.get(&still).await.status, StatusCode::NOT_FOUND);
    assert_eq!(get_as(&t, "/api/export", &b).await.json["dates"]["date_keepsakes"].as_array().map_or(0, Vec::len), 0);
    t.exec(&format!("UPDATE joy_history SET surprise = 0 WHERE id = {id}")).await;
    assert_ne!(other, c);

    assert_eq!(post_as(&t, &format!("/api/dates/history/{id}/delete"), &a, json!({})).await.status, StatusCode::OK);
    assert_eq!(t.get(&still).await.status, StatusCode::NOT_FOUND);
    assert!(!dir.join(format!("{file}.webp")).exists() && !dir.join(format!("{file}.pack")).exists(), "the pictures go with the date");
}
