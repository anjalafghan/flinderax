//! 3D pictures of the person's own cards (`card_art`, `tools/keepsakes3d`). Only the card's owner sees them.

use std::collections::{HashMap, HashSet};

use sqlx::{FromRow, SqliteConnection};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct CardArtRow {
    pub card_id: String,
    /// The files' shared name, without an ending.
    pub file: String,
    pub name: String,
    pub width: i64,
    pub height: i64,
    pub moment: i64,
    pub turn: i64,
}

/// The pictures of every card of this person that has some, by card.
pub async fn of_user(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashMap<String, CardArtRow>> {
    let rows: Vec<CardArtRow> = sqlx::query_as(
        "SELECT a.card_id, a.file, a.name, a.width, a.height, a.moment, a.turn
           FROM card_art a JOIN cards c ON c.card_id = a.card_id WHERE c.user_id = ?",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.card_id.clone(), r)).collect())
}

/// Is this file the picture of this card, and the card this person's?
pub async fn is_theirs(conn: &mut SqliteConnection, user_id: &str, card_id: &str, file: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM card_art a JOIN cards c ON c.card_id = a.card_id WHERE c.user_id = ? AND a.card_id = ? AND a.file = ?)")
        .bind(user_id)
        .bind(card_id)
        .bind(file)
        .fetch_one(conn)
        .await
}

/// Every file name in use, whoever's it is.
pub async fn files(conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>> {
    Ok(sqlx::query_scalar::<_, String>("SELECT file FROM card_art").fetch_all(conn).await?.into_iter().collect())
}

/// A card pictures can be made for.
#[derive(Debug, Clone, PartialEq, Eq, FromRow, serde::Serialize)]
pub struct Makeable {
    pub card_id: String,
    pub card_name: String,
    pub card_bank: String,
    pub made: bool,
}

pub async fn makeable(conn: &mut SqliteConnection) -> sqlx::Result<Vec<Makeable>> {
    sqlx::query_as(
        "SELECT c.card_id, c.card_name, c.card_bank, EXISTS (SELECT 1 FROM card_art a WHERE a.card_id = c.card_id) AS made
           FROM cards c ORDER BY c.created_at, c.card_id",
    )
    .fetch_all(conn)
    .await
}

/// Puts the pictures on their card; false when there is no such card.
pub async fn put(conn: &mut SqliteConnection, a: &CardArtRow, at: &str) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "INSERT INTO card_art (card_id, file, name, width, height, moment, turn, created_at) SELECT card_id, ?, ?, ?, ?, ?, ?, ? FROM cards WHERE card_id = ?
         ON CONFLICT (card_id) DO UPDATE SET file = excluded.file, name = excluded.name, width = excluded.width, height = excluded.height,
            moment = excluded.moment, turn = excluded.turn, created_at = excluded.created_at",
    )
    .bind(&a.file)
    .bind(&a.name)
    .bind(a.width)
    .bind(a.height)
    .bind(a.moment)
    .bind(a.turn)
    .bind(at)
    .bind(&a.card_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}
