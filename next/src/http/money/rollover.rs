//! Personal leftovers are limited by both the prior allowance and current backing.
//! A split changes the plan only. The bank transfer remains a separate action.
use super::{begin_write_settled, finish_write};
use crate::{
    db::money::{load_input_with, open_plan},
    http::{
        auth::User,
        error::{AppError, bad_request},
    },
    rules::{
        dates::month_key_of,
        money::{
            Plan,
            calendar::cutover,
            input::{Accounts, PlanInput},
            plan,
        },
    },
    state::AppState,
};
use axum::{Extension, Json, extract::State, http::StatusCode};
use sqlx::SqliteConnection;

#[derive(Debug, serde::Serialize, serde::Deserialize, ts_rs::TS, PartialEq)]
pub struct RolloverOffer {
    pub month: String,
    pub prior_left_paise: i64,
    pub backed_paise: i64,
    pub kept_paise: Option<i64>,
    pub saved_paise: Option<i64>,
}

async fn offer(conn: &mut SqliteConnection, user: &str, input: &PlanInput, p: &Plan, offset: i64) -> Result<Option<RolloverOffer>, AppError> {
    let Some(c) = cutover(&input.incomes) else { return Ok(None) };
    if input.today < c.first_month || !Accounts::of(&input.accounts).have_reserve() {
        return Ok(None);
    }
    let Some(last) = p.period.start.previous_day() else { return Ok(None) };
    let prior = load_input_with(conn, user, last, offset, false).await?;
    let old = plan(&prior);
    let month = month_key_of(input.today);
    let left = if old.spending.tracked { old.spending.personal_left_paise.max(0) } else { 0 };
    let split = input.rollover;
    let total = split.keep.saturating_add(split.save);
    if total > 0 {
        return Ok(Some(RolloverOffer {
            month,
            prior_left_paise: left,
            backed_paise: total,
            kept_paise: Some(split.keep),
            saved_paise: Some(split.save),
        }));
    }
    if left == 0 {
        return Ok(None);
    }
    // Never offer unidentified credits or a reserve shortfall. In an untracked new month,
    // protect the entire allowance rather than the prorated amount.
    let personal = if p.spending.tracked {
        p.spending.personal_left_paise
    } else {
        p.spending.personal_allowance_paise.max(p.spending.personal_left_paise)
    };
    let room = p.cash.free.saturating_sub(p.cash.for_dates).saturating_sub(personal).max(0);
    let blocked = !p.money_in.is_empty() || !p.questions.is_empty() || p.cash.alloc_unfunded > 0 || p.accounts.iter().any(|a| a.gap.is_some());
    Ok(Some(RolloverOffer {
        month,
        prior_left_paise: left,
        backed_paise: if blocked { 0 } else { left.min(room) },
        kept_paise: None,
        saved_paise: None,
    }))
}

pub async fn view(State(s): State<AppState>, Extension((user, _)): User) -> Result<Json<Option<RolloverOffer>>, AppError> {
    let mut p = open_plan(&s, &user).await?;
    let value = offer(&mut p.tx, &user, &p.input, &p.plan, s.utc_offset_minutes).await?;
    p.tx.commit().await?;
    Ok(Json(value))
}

#[derive(serde::Deserialize, ts_rs::TS)]
pub struct RolloverChoice {
    pub expected: RolloverOffer,
    /// "keep", "save", "half" or rupees to keep.
    pub keep: String,
}

pub async fn choose(State(s): State<AppState>, Extension((user, _)): User, Json(b): Json<RolloverChoice>) -> Result<Json<Plan>, AppError> {
    let (mut tx, p) = begin_write_settled(&s, &user).await?;
    let current = offer(&mut tx, &user, &p.input, &p.plan, s.utc_offset_minutes).await?;
    if current.as_ref() != Some(&b.expected) {
        return Err(AppError(StatusCode::CONFLICT, "This month changed. Review the remaining money again.".into()));
    }
    if let Some(kept) = b.expected.kept_paise {
        if b.keep != "undo"
            || p.plan.safe_to_spend.paise < kept
            || p.plan.cash.alloc_to_move < p.input.rollover.save
            || p.input.allocation.moved > 0
            || p.input.allocation.skipped > 0
        {
            return Err(bad_request(
                "Some money has been spent or assigned. Review the existing savings moves before changing the split.",
            ));
        }
        sqlx::query("DELETE FROM personal_rollovers WHERE user_id=? AND month=?")
            .bind(&user)
            .bind(b.expected.month)
            .execute(&mut *tx)
            .await?;
        return Ok(Json(finish_write(&s, &user, tx).await?));
    }
    let total = b.expected.backed_paise;
    let keep = match b.keep.as_str() {
        "save" => 0,
        "keep" => total,
        "half" => total / 2,
        text => crate::validate::paise_from_text(text).map_err(bad_request)?,
    };
    if total <= 0 || !(0..=total).contains(&keep) {
        return Err(bad_request("Keep an amount within the backed balance."));
    }
    sqlx::query("INSERT INTO personal_rollovers(user_id,month,total,keep) VALUES (?,?,?,?)")
        .bind(&user)
        .bind(b.expected.month)
        .bind(total)
        .bind(keep)
        .execute(&mut *tx)
        .await?;
    Ok(Json(finish_write(&s, &user, tx).await?))
}
