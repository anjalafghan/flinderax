//! The Date Jar's API: the old app's Dates tests, ported as they were (one module each under
//! `jar/`), and the tests the port adds (below).

mod dates_api;
mod dates_kept;
mod dates_pages_golden;
mod dates_regulars;
mod dates_sealed;

use axum::http::StatusCode;
use joy_next::{
    http::{auth, build_router},
    state::{AppState, TEST_PASETO_KEY},
};
use serde_json::json;

use crate::common::{self, Res, TestApp};

/// A bearer token for `user_id` as the old crate would have issued it (same key, claims and
/// token version), good for a day.
fn token_for(user_id: &str, role: &str, token_version: i64) -> String {
    let exp = time::OffsetDateTime::now_utc() + time::Duration::days(1);
    auth::mint(user_id, role, token_version, exp, &auth::key_from_bytes(TEST_PASETO_KEY)).ok().unwrap()
}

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
async fn imported_surprise_stays_sealed() {
    common::init_env();
    // The importer's fixture: couple c1 is asha (u1, slot 0) and ravi (u2, slot 1); ravi keeps
    // "Surprise dinner" (slip 3) as an unrevealed surprise for asha (history 2).
    let dir = std::env::temp_dir().join(format!("joy-jar-import-{}-{}", std::process::id(), nanoid::nanoid!(8)));
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.db");
    let pool = sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&old).create_if_missing(true)).await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(include_str!("../fixtures/old_small.sql"))).execute(&pool).await.unwrap();
    pool.close().await;
    let new = dir.join("new.db");
    joy_next::import::run(&old, &new, &dir.join("backups")).await.unwrap();
    let db = sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&new)).await.unwrap();
    let t = TestApp { app: build_router(AppState::for_tests(db.clone())), db };
    let (asha, ravi) = (token_for("u1", "admin", 2), token_for("u2", "user", 0));

    // The partner it is for: the slip does not exist.
    let r = get_as(&t, "/api/dates/slips/3", &asha).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert!(!r.text.contains("Surprise dinner"));
    let jar = get_as(&t, "/api/dates/jar", &asha).await;
    assert_eq!(jar.status, StatusCode::OK, "{}", jar.text);
    assert!(!jar.text.contains("Surprise dinner"), "{}", jar.text);
    let slips = get_as(&t, "/api/dates/slips", &asha).await;
    assert_eq!(slips.status, StatusCode::OK, "{}", slips.text);
    assert!(!slips.text.contains("Surprise dinner"));
    // Drawing, keeping or planning it is the same 404.
    assert_eq!(post_as(&t, "/api/dates/accept/3", &asha, json!({})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(post_as(&t, "/api/dates/pick", &asha, json!({"current": "3", "reroll": "1"})).await.status, StatusCode::NOT_FOUND);

    // The one who planned it sees it.
    let mine = get_as(&t, "/api/dates/slips/3", &ravi).await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    assert!(mine.text.contains("Surprise dinner"), "{}", mine.text);
}

#[tokio::test]
async fn old_signed_photo_link_still_opens() {
    common::init_env();
    // A link the old crate signed with `DATES_URL_KEY` = `fixtures/old_photo_link_key.txt` (the key
    // `AppState::for_tests` signs with), for photo 1 of kept date 1, good until 2126.
    let link = include_str!("../fixtures/old_photo_link.txt").trim();
    assert_eq!(include_str!("../fixtures/old_photo_link_key.txt").trim().as_bytes(), joy_next::state::TEST_URL_KEY);
    let t = common::app().await;
    let couple = format!("oldlink{}", nanoid::nanoid!(8, &nanoid::alphabet::SAFE[2..]));
    t.exec(&format!("INSERT INTO couples (couple_id) VALUES ('{couple}')")).await;
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (1, '{couple}', 'Sunset walk', 'outdoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (id, couple_id, activity_id, outcome) VALUES (1, '{couple}', 1, 'did_it')")).await;
    t.exec("INSERT INTO joy_history_photos (id, history_id, file) VALUES (1, 1, '1-old.jpg')").await;
    let dir = joy_next::jar::photos::photos_root().join(&couple);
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
    common::init_env();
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
    common::init_env();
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
        .check_claim(rusty_paseto::prelude::ExpirationClaim::default())
        .parse(ISSUED_BY_0_9, &key)
        .expect("a token from the previous crate version must still parse");
    assert_eq!(claims["sub"], "user-123");
    assert_eq!(claims["role"], "user");
    assert_eq!(claims["tv"], 3);
}
