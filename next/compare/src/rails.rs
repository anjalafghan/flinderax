//! Same answers, new door (simplify review 1.2): every stored row of the imported copy is read by
//! the raw-text classifiers money code used before (the old app's own where it has them) and by
//! the rail the new app keeps on the row, and each reader must answer the same for the rows it is
//! asked of. Prints nothing when they agree; a disagreement stops the run.

use anyhow::bail;
use joy_next::rules::{
    alerts::Direction,
    classify::{Rail, rail_of},
};
use sqlx::SqlitePool;

/// The text names the payee as SELF (`Row::says_self`, as it was).
fn says_self(text: &str) -> bool {
    text.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "SELF")
}

/// A payee or narration ending "PAID VIA CRE(D)" (`income::is_card_payment_credit`, as it was).
fn cred_tag(text: &str) -> bool {
    let upper = text.trim_end().to_ascii_uppercase();
    let mut body = upper.as_str();
    if let Some(open) = body.rfind('(')
        && body.ends_with(')')
        && body[open + 1..].trim_start().starts_with("VALUE DATE")
    {
        body = body[..open].trim_end();
    }
    body.ends_with("PAID VIA CRE") || body.ends_with("PAID VIA CRED")
}

/// Checks every row of `db`. Returns how many rows were read.
pub async fn check(db: &SqlitePool) -> anyhow::Result<usize> {
    type RowIn = (String, String, String, Option<String>, Option<String>);
    let rows: Vec<RowIn> = sqlx::query_as("SELECT txn_id, direction, category, raw_text, merchant FROM transactions ORDER BY rowid").fetch_all(db).await?;
    let mut wrong = Vec::new();
    for (txn_id, direction, category, raw, merchant) in &rows {
        let debit = direction == "debit";
        let rail = rail_of(if debit { Direction::Debit } else { Direction::Credit }, raw.as_deref(), merchant.as_deref());
        let text = raw.as_deref();
        let old_atm = text.is_some_and(joy::alerts::is_atm_text);
        let old_own = joy::planner::transfers::could_be_own_money(category, text);
        let new_own = category != "refund" && rail != Some(Rail::Interest);
        let mut says = Vec::new();
        if debit {
            if (rail == Some(Rail::Atm)) != old_atm {
                says.push("atm");
            }
            let old_out = !old_atm && old_own && (text.is_some_and(says_self) || matches!(category.as_str(), "transfer" | "uncategorized"));
            let new_out = rail != Some(Rail::Atm) && new_own && (rail == Some(Rail::SelfTransfer) || matches!(category.as_str(), "transfer" | "uncategorized"));
            if old_out != new_out {
                says.push("transfer out");
            }
        } else {
            if old_own != new_own {
                says.push("own money");
            }
            if (rail == Some(Rail::CredPassThrough)) != [merchant.as_deref(), text].into_iter().flatten().any(cred_tag) {
                says.push("cred");
            }
        }
        if !says.is_empty() {
            wrong.push(format!("{txn_id}: {}", says.join(", ")));
        }
    }
    if !wrong.is_empty() {
        bail!("the rail and the old raw-text readers disagree on {} row(s): {}", wrong.len(), wrong.join("; "));
    }
    Ok(rows.len())
}
