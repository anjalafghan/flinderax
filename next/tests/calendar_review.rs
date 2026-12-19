//! Run with JOY_REVIEW_DB pointing to a standalone SQLite backup and JOY_REVIEW_MONTH
//! set to the last month under payday rules. All writes occur in memory.
use joy_next::{
    db::money::load_input,
    rules::money::{
        calendar::{first_of_month, parse_year_month},
        plan,
    },
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteOwnedBuf};

#[tokio::test]
#[ignore = "requires an explicit private SQLite backup"]
async fn opening_review() {
    let path = std::env::var("JOY_REVIEW_DB").unwrap();
    let month = parse_year_month(&std::env::var("JOY_REVIEW_MONTH").unwrap()).unwrap();
    let start = first_of_month(month);
    let first = first_of_month(month + 1);
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[18..20], &[1, 1], "use a standalone SQLite backup in DELETE journal mode");
    let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
    db.deserialize(None, SqliteOwnedBuf::try_from(bytes.as_slice()).unwrap(), false).await.unwrap();
    sqlx::migrate!().run(&mut db).await.unwrap();
    let users: Vec<String> = sqlx::query_scalar("SELECT DISTINCT user_id FROM income_sources")
        .fetch_all(&mut db)
        .await
        .unwrap();
    assert!(!users.is_empty());
    for user in users {
        let load = |e: joy_next::http::error::AppError| panic!("could not build plan ({})", e.0);
        let old = load_input(&mut db, &user, start, 330).await.unwrap_or_else(load);
        let key = plan(&old).period.start;
        sqlx::query("INSERT INTO calendar_cutover(user_id,bridge_start,first_month) VALUES (?,?,?)")
            .bind(&user)
            .bind(key.to_string())
            .bind(first.to_string())
            .execute(&mut db)
            .await
            .unwrap();
        for day in [start, first.previous_day().unwrap(), first, first_of_month(month + 2)] {
            let input = load_input(&mut db, &user, day, 330).await.unwrap_or_else(load);
            let p = plan(&input);
            assert_eq!(p.period.start, if day < first { key } else { day });
            let hand = p.in_hand;
            assert_eq!(
                hand.in_hand_paise + hand.short_paise,
                hand.free_paise + hand.held.iter().map(|h| h.paise).sum::<i64>()
            );
        }
    }
    assert_eq!(
        sqlx::query_scalar::<_, String>("PRAGMA integrity_check").fetch_one(&mut db).await.unwrap(),
        "ok"
    );
    assert!(sqlx::query("PRAGMA foreign_key_check").fetch_all(&mut db).await.unwrap().is_empty());
}
