use super::{begin_write_settled, finish_write};
use crate::{
    db::{
        ledger,
        money::{
            groceries::{self, Groceries},
            plan_for,
        },
    },
    http::{
        auth::User,
        error::{AppError, bad_request, not_found},
    },
    rules::money::{Plan, calendar::cutover},
    state::AppState,
};
use axum::{Extension, Json, extract::State};

pub async fn view(State(s): State<AppState>, Extension((user, _)): User) -> Result<Json<Option<Groceries>>, AppError> {
    let (i, _) = plan_for(&s, &user).await?;
    Ok(Json(cutover(&i.incomes).filter(|c| i.today >= c.bridge_start).map(|_| i.groceries)))
}

#[derive(serde::Deserialize, ts_rs::TS)]
pub struct GroceryChoice {
    pub txn_id: String,
    pub amount_paise: i64,
    pub choice: String,
}

pub async fn file(State(s): State<AppState>, Extension((user, _)): User, Json(b): Json<GroceryChoice>) -> Result<Json<Plan>, AppError> {
    let (mut tx, p) = begin_write_settled(&s, &user).await?;
    let i = &p.input;
    let c = cutover(&i.incomes).ok_or_else(|| bad_request("Calendar review required"))?;
    let t = ledger::load_txn(&mut *tx, &user, &b.txn_id)
        .await?
        .ok_or_else(|| not_found("Payment not found"))?;
    if t.amount_paise != b.amount_paise || t.occurred_on < c.bridge_start.to_string() || t.occurred_on > i.today.to_string() {
        return Err(bad_request("Review this payment before changing it."));
    }
    let g = &i.groceries;
    let clear = b.choice == "clear";
    let allowed = match b.choice.as_str() {
        "personal" => g.advances.contains(&b.txn_id),
        "clear" => g.personal.contains(&b.txn_id) || g.repayments.contains(&b.txn_id) || g.unmatched.contains(&b.txn_id),
        "repaid" => g.candidates.contains(&b.txn_id),
        _ => false,
    };
    if !allowed {
        return Err(bad_request("Choose an eligible grocery payment or repayment."));
    }
    if clear {
        sqlx::query("DELETE FROM grocery_choices WHERE txn_id=?")
            .bind(&b.txn_id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("INSERT INTO grocery_choices(txn_id,choice,amount_paise) VALUES (?,?,?) ON CONFLICT(txn_id) DO UPDATE SET choice=excluded.choice,amount_paise=excluded.amount_paise")
          .bind(&b.txn_id).bind(&b.choice).bind(t.amount_paise).execute(&mut *tx).await?;
    }
    let updated = groceries::load(&mut tx, &user, p.plan.period.start, i.today, &i.incomes).await?;
    if updated.unmatched.iter().any(|id| !g.unmatched.contains(id)) || (b.choice == "repaid" && !updated.repayments.contains(&b.txn_id)) {
        return Err(bad_request(
            "The repayment exceeds outstanding groceries on its date. Check existing repayments first.",
        ));
    }
    Ok(Json(finish_write(&s, &user, tx).await?))
}
