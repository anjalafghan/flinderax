use crate::{
    http::error::{AppError, internal},
    rules::money::planning::{Profile, Wealth},
};
use sqlx::SqliteConnection;

pub async fn load(c: &mut SqliteConnection, u: &str) -> Result<(i64, Profile), AppError> {
    let row: Option<(i64, String)> = sqlx::query_as("SELECT revision,profile FROM financial_profiles WHERE user_id=?")
        .bind(u)
        .fetch_optional(c)
        .await?;
    match row {
        None => Ok((0, Profile::default())),
        Some((rev, data)) => Ok((rev, serde_json::from_str(&data).map_err(internal)?)),
    }
}

pub async fn history(c: &mut SqliteConnection, u: &str) -> Result<Vec<Wealth>, AppError> {
    let rows: Vec<String> = sqlx::query_scalar("SELECT snapshot FROM wealth_history WHERE user_id=? ORDER BY month DESC LIMIT 120")
        .bind(u)
        .fetch_all(c)
        .await?;
    rows.into_iter().map(|s| serde_json::from_str(&s).map_err(internal)).collect()
}

pub async fn save(c: &mut SqliteConnection, u: &str, profile: &Profile, w: &Wealth) -> Result<(), AppError> {
    sqlx::query("INSERT INTO financial_profiles(user_id,revision,profile) VALUES (?,1,?) ON CONFLICT(user_id) DO UPDATE SET revision=revision+1,profile=excluded.profile")
        .bind(u).bind(serde_json::to_string(profile).map_err(internal)?).execute(&mut *c).await?;
    sqlx::query("INSERT INTO wealth_history(user_id,month,snapshot) VALUES (?,?,?) ON CONFLICT(user_id,month) DO UPDATE SET snapshot=excluded.snapshot")
        .bind(u).bind(&w.month).bind(serde_json::to_string(w).map_err(internal)?).execute(c).await?;
    Ok(())
}
