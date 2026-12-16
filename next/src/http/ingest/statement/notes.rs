//! A statement row's note (money-first cutover, Task 2): put on the row while it has none (D2,
//! enrichment only fills blanks), and a note that starts with "DATE" files the payment as Dates
//! (D3/D4). The statement's structure is read first, and the row's own facts may refuse the note
//! (preflight F-C3, ruling M-T1a): a hand-locked category, a fixed payment it paid, a payment into
//! a Dates RD, a link to a date, an emergency health bill, a category that is not everyday
//! spending. `rules::notes` decides; this reads the facts.

use sqlx::SqliteConnection;

use super::{Importer, Prepared};
use crate::{
    db::ingest::statement as store,
    http::error::AppError,
    rules::{
        alerts::{Direction, categorize},
        dates::parse_ymd_prefix,
        classify::{self, Input, Wording},
        money::{
            input::CommitmentIn,
            spending::{may_pay_dates_rd, may_pay_fixed},
        },
        narration::{self, Owner},
        notes::{RowFacts, note_category, refile_allowed, without_dates_words},
        statement::StatementRow,
    },
};

/// Where a payment's Dates filing by its note comes from: the note rule (its first word, D3/D4),
/// or a word in it ("DINNER DATE", `narration::remark_category`), which fills only a new or
/// uncategorised row, as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoteBy {
    Rule,
    Word,
}

/// How a statement row is filed. Shared by the import and by re-checking, so both agree.
pub(super) struct Filing {
    /// Its structure (own accounts, SIPs, salary, fees...), else the person's own UPI note on a
    /// payment ("CAB RIDE TO METRO"), else the user's rules and the keywords, both read from the
    /// payee alone. The raw narration is never matched, so app tags such as "PAID VIA CRED" cannot
    /// pick a category. A Dates filing by the note is never in it: that is `by_note`.
    pub category: String,
    /// The statement's structure decided it: no note moves it (F-C3).
    pub structural: bool,
    /// The category the note files a payment as, which the row's own facts may still refuse
    /// (`rules::notes::refile_allowed`).
    pub by_note: Option<(&'static str, NoteBy)>,
}

/// Files a row by its structure, its `remark` (the person's note) and its payee: see [`Filing`].
pub(super) fn row_category(narration_text: &str, direction: Direction, on_card: bool, parts: &narration::Narration, remark: Option<&str>, owner: &Owner, rules: &[(String, String)]) -> Filing {
    let credit = direction == Direction::Credit;
    let structure = classify::structure(&Input { text: narration_text, direction, on_card, wording: Wording::Statement { parts }, owner });
    if let Some(c) = structure.category {
        return Filing { category: c.to_string(), structural: true, by_note: None };
    }
    let remark = remark.filter(|_| !credit);
    let by_note = remark.and_then(|r| {
        note_category(r).map(|c| (c, NoteBy::Rule)).or_else(|| narration::remark_category(r).filter(|c| *c == "dates").map(|c| (c, NoteBy::Word)))
    });
    // The note's other words may still name the spending ("DATE FOOD" is food until it is Dates).
    let words = remark.and_then(|r| match by_note {
        Some(_) => narration::remark_category(&without_dates_words(r)),
        None => narration::remark_category(r),
    });
    let category = words.map_or_else(|| categorize(parts.payee.as_deref(), direction, false, rules), str::to_string);
    Filing { category, structural: false, by_note }
}

/// What a re-file by note is decided with, beyond the stored row.
pub(super) struct Context<'a> {
    /// The statement's structure read the row.
    pub structural: bool,
    /// The note to go by when the row keeps none: the statement's, or its narration's remark.
    pub note: Option<&'a str>,
    pub commitments: &'a [CommitmentIn],
}

/// Files a stored row as `target` by its note, when nothing refuses it. Whether it did. The row's
/// own note is read first: a note already there is the person's, never replaced (D2).
pub(super) async fn refile(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, (target, by): (&'static str, NoteBy), cx: Context<'_>) -> Result<bool, AppError> {
    let Some(row) = store::note_row(&mut *conn, user_id, txn_id).await? else { return Ok(false) };
    let note = row.note.as_deref().or(cx.note).unwrap_or("");
    let says = match by {
        NoteBy::Rule => note_category(note),
        NoteBy::Word => narration::remark_category(note),
    };
    if says != Some(target) {
        return Ok(false);
    }
    let account = row.account_id.as_deref();
    // A row whose day can't be read may pay anything: refused.
    let pays_fixed =
        row.answered_as_bill || parse_ymd_prefix(&row.occurred_on).is_none_or(|on| may_pay_fixed(&row.category, account, row.amount_paise, on, cx.commitments));
    let facts = RowFacts {
        debit: row.debit,
        amount_paise: row.amount_paise,
        structural: cx.structural,
        locked: row.locked,
        linked_to_date: row.linked_to_date,
        pays_fixed,
        into_dates_rd: row.dates_account || may_pay_dates_rd(account, row.amount_paise, cx.commitments),
    };
    if !refile_allowed(target, &row.category, &facts) {
        return Ok(false);
    }
    Ok(store::file_by_note(conn, user_id, txn_id, target).await?)
}

/// The row's day, for the re-check's list of changed rows.
pub(super) async fn day_of(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> Result<String, AppError> {
    let on: Option<String> =
        sqlx::query_scalar("SELECT occurred_on FROM transactions WHERE txn_id = ? AND user_id = ?").bind(txn_id).bind(user_id).fetch_optional(conn).await?;
    Ok(on.unwrap_or_default())
}

impl Importer<'_> {
    /// A row this statement lists that joy already has: it takes the statement's note while it has
    /// none (D2), then the note rule. `before` is the category of a bank text this import just
    /// confirmed; a word in the note files only one that had none (`uncategorized`), as before.
    pub(super) async fn annotate(&mut self, conn: &mut SqliteConnection, txn_id: &str, p: &Prepared, before: Option<&str>) -> Result<(), AppError> {
        let words = before == Some("uncategorized");
        if let Some(note) = &p.note
            && store::fill_note(&mut *conn, self.user_id, txn_id, note).await?
        {
            self.res.notes_added += 1;
        }
        let Some(by) = p.by_note.filter(|(_, by)| *by == NoteBy::Rule || words) else { return Ok(()) };
        let cx = Context { structural: p.structural, note: p.note.as_deref(), commitments: self.commitments };
        if refile(conn, self.user_id, txn_id, by, cx).await? {
            self.res.filed_by_note += 1;
        }
        Ok(())
    }

    /// The category a new row's note files it as, when nothing refuses it: its automatic category
    /// is what the note would move it out of.
    pub(super) fn new_row_by_note(&self, row: &StatementRow, p: &Prepared) -> Option<&'static str> {
        let (target, _) = p.by_note?;
        let account = self.target.account_id.as_deref();
        let facts = RowFacts {
            debit: !p.credit,
            amount_paise: row.amount_paise,
            structural: p.structural,
            pays_fixed: may_pay_fixed(&p.category, account, row.amount_paise, row.date, self.commitments),
            into_dates_rd: may_pay_dates_rd(account, row.amount_paise, self.commitments),
            ..RowFacts::default()
        };
        refile_allowed(target, &p.category, &facts).then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::day_of;

    /// Ruling T2-m1: one person's rows never answer for another's.
    #[tokio::test]
    async fn day_of_never_reads_another_persons_row() {
        let db = crate::test_support::db().await;
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('ua', 'ua', 'x', 'user'), ('ub', 'ub', 'x', 'user')",
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, source, dedupe_key)
             VALUES ('ta', 'ua', '2026-12-01', 'debit', 10000, 'sms', 'ka')",
        ] {
            sqlx::query(sql).execute(&db).await.unwrap();
        }
        let mut conn = db.acquire().await.unwrap();
        assert_eq!(day_of(&mut conn, "ua", "ta").await.ok().unwrap(), "2026-12-01");
        assert_eq!(day_of(&mut conn, "ub", "ta").await.ok().unwrap(), "");
    }
}
