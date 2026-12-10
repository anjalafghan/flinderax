//! `GET /api/accounts`: the signed-in person's accounts, each with its balance and earmarks from the
//! same plan the summary shows (so the two screens always agree), plus how fresh the balance is:
//! the real figure's kind and how many amount-only moves count on top of it, so a page can say
//! "₹X · bank text 5 min ago · 2 moves since".

use axum::{Extension, Json, Router, extract::State, routing::get};
use serde::Serialize;

use crate::{
    db::{ledger, money::open_plan},
    http::{
        auth::{User, protected},
        error::AppError,
    },
    rules::money::earmarks::AccountEarmarks,
    state::AppState,
};

/// One account: the plan's earmarks and free money, and the ledger's freshness.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct AccountOut {
    #[serde(flatten)]
    pub plan: AccountEarmarks,
    pub kind: String,
    pub institution: Option<String>,
    pub last_4_digits: Option<String>,
    /// bank_text | statement | typed (estimate: a figure carried over from the old app).
    pub balance_source: Option<String>,
    /// How many amount-only moves count on top of the real figure.
    pub moves_since: i64,
}

pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<AccountOut>>, AppError> {
    // Freshness is read in the plan's own transaction, so it and the balances are one snapshot.
    let mut p = open_plan(&state, &user_id).await?;
    let rows = ledger::list_accounts(&mut *p.tx, &user_id).await?;
    p.tx.commit().await?;
    let plan = p.plan;
    let mut out: Vec<AccountOut> = plan
        .accounts
        .into_iter()
        .filter_map(|a| {
            let row = rows.iter().find(|r| r.account_id == a.account_id)?;
            Some(AccountOut {
                kind: row.kind.clone(),
                institution: row.institution.clone(),
                last_4_digits: row.last_4_digits.clone(),
                balance_source: row.balance_source.clone(),
                moves_since: row.moves_since,
                plan: a,
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.plan.name, &a.plan.account_id).cmp(&(&b.plan.name, &b.plan.account_id)));
    Ok(Json(out))
}

/// `GET /api/accounts`, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/accounts", get(list)).with_state(state.clone()))
}
