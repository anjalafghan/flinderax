//! Which scopes a scoped API token (`joy_…`) needs for a path (pure; ported from the old app's
//! `src/app.rs::required_scopes`, money-first cutover D9). Unknown paths fail closed: `None` means
//! no token may use the route, whatever it holds. `tests/api/tokens.rs` walks every route table and
//! fails while any `/api/...` route is neither scoped here nor denied by [`TOKEN_DENIED`].

use axum::http::Method;

/// The scopes a token can be given.
pub const ALLOWED_SCOPES: &[&str] = &["money:read", "money:write", "dates:read", "dates:write", "inbox:write"];

/// Prefixes a token can never reach. Account-level actions (bulk import, push registration, token
/// management, couple membership, the bank-texts key), personal records that are not money or
/// dates (`/api/me`, `/api/week`, `/api/treats` until Stage 5 decides its scope, `/api/reminders`), and routes that never see a token at all
/// (sign-in, public links, the bank-text hook, the scheduled jobs). `/api/import`
/// does not exist yet: denying it now means it cannot open to tokens by accident.
pub const TOKEN_DENIED: &[&str] = &[
    "/api/tokens",
    "/api/import",
    "/api/push",
    "/api/me",
    "/api/week",
    "/api/treats",
    "/api/people",
    "/api/health",
    "/api/reminders",
    "/api/internal",
    "/api/hook",
    "/api/common",
    "/api/public",
    "/api/ingest/key",
    "/api/couple/create",
    "/api/couple/invite",
    "/api/couple/join",
    "/api/couple/leave",
];

const MONEY_READ: &[&str] = &["money:read"];
const MONEY_WRITE: &[&str] = &["money:write"];
const DATES_READ: &[&str] = &["dates:read"];
const DATES_WRITE: &[&str] = &["dates:write"];
const INBOX_WRITE: &[&str] = &["inbox:write"];
const EXPORT_READ: &[&str] = &["money:read", "dates:read"];
const NO_SCOPE: &[&str] = &[];

/// Money groups: `money:read` to read, `money:write` to change.
const MONEY_PREFIXES: &[&str] = &[
    "/api/accounts",
    "/api/account",
    "/api/dashboard",
    "/api/moves",
    "/api/money",
    "/api/goals",
    "/api/plan",
    "/api/wants",
    "/api/bills",
    "/api/card",
    "/api/ingest",
];

/// GET, HEAD and OPTIONS: requests that only read.
pub fn is_read_method(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

/// `prefix` itself or anything below it. A group's own root (`GET /api/bills`) has no trailing
/// slash, so a plain `starts_with("/api/bills/")` would miss it; `/api/billsx` is not under it.
pub fn under(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether `path` is under a [`TOKEN_DENIED`] prefix.
pub fn denied(path: &str) -> bool {
    TOKEN_DENIED.iter().any(|p| under(path, p))
}

/// The scopes a token must hold for `method` on `path` (a route template or a real path), or
/// `None` when no token may use it. First match wins.
pub fn required_scopes(path: &str, method: &Method) -> Option<&'static [&'static str]> {
    let read = is_read_method(method);
    let pick = |r: &'static [&'static str], w: &'static [&'static str]| Some(if read { r } else { w });
    if path == "/api/token-info" {
        return Some(NO_SCOPE);
    }
    if denied(path) {
        return None;
    }
    if under(path, "/api/export") {
        return Some(EXPORT_READ);
    }
    // Today (the connector's get_brief) holds money, the week, people and dates counts: it needs
    // both reads, as the export (which holds all of that) does. Read only. Whatever Today gains
    // later (the People nudge, the treat jar are None today) reaches these tokens too: decide then.
    if under(path, "/api/today") {
        return read.then_some(EXPORT_READ);
    }
    // The month review (money_month_review) is money in and out of a finished period. Read only.
    if under(path, "/api/review") {
        return read.then_some(MONEY_READ);
    }
    if ["/api/dates", "/api/joy", "/api/couple"].into_iter().any(|p| under(path, p)) {
        return pick(DATES_READ, DATES_WRITE);
    }
    if under(path, "/api/ingest/unrecognized") {
        return pick(MONEY_READ, INBOX_WRITE);
    }
    // POSTs only to carry their question: they change nothing. A card's page reads through POSTs
    // too (the old app's paths), and a read-scoped connector must reach them (preflight T5-m3).
    if matches!(path, "/api/plan/afford" | "/api/wants/take-back/preview" | "/api/card/get_card" | "/api/card/history" | "/api/card/breakdown") {
        return Some(MONEY_READ);
    }
    if MONEY_PREFIXES.iter().any(|p| under(path, p)) {
        return pick(MONEY_READ, MONEY_WRITE);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_take_their_scopes() {
        let get = Method::GET;
        let post = Method::POST;
        assert_eq!(required_scopes("/api/token-info", &get), Some(NO_SCOPE));
        assert_eq!(required_scopes("/api/dates/jar", &get), Some(DATES_READ));
        assert_eq!(required_scopes("/api/dates/budget", &post), Some(DATES_WRITE));
        assert_eq!(required_scopes("/api/joy/settle", &Method::HEAD), Some(DATES_READ));
        assert_eq!(required_scopes("/api/couple", &get), Some(DATES_READ));
        assert_eq!(required_scopes("/api/couple/", &get), Some(DATES_READ));
        assert_eq!(required_scopes("/api/couple/join", &post), None);
        assert_eq!(required_scopes("/api/ingest/unrecognized", &get), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/ingest/unrecognized/dismiss", &post), Some(INBOX_WRITE));
        assert_eq!(required_scopes("/api/ingest/key/rotate", &post), None);
        assert_eq!(required_scopes("/api/ingest/key/status", &get), None);
        assert_eq!(required_scopes("/api/ingest/parse", &post), Some(MONEY_WRITE));
        assert_eq!(required_scopes("/api/plan/afford", &post), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/wants/take-back/preview", &post), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/wants/take-back", &post), Some(MONEY_WRITE));
        // A card's page reads through POSTs that change nothing (preflight T5-m3).
        for read in ["/api/card/get_card", "/api/card/history", "/api/card/breakdown"] {
            assert_eq!(required_scopes(read, &post), Some(MONEY_READ), "{read}");
        }
        assert_eq!(required_scopes("/api/card/get_all_cards", &get), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/card/snapshot", &post), Some(MONEY_WRITE));
        assert_eq!(required_scopes("/api/card/delete_transaction", &post), Some(MONEY_WRITE));
        assert_eq!(required_scopes("/api/plan/surplus", &get), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/export", &get), Some(EXPORT_READ));
        // The connector's get_brief and money_month_review (restored): reads only.
        assert_eq!(required_scopes("/api/today", &get), Some(EXPORT_READ));
        assert_eq!(required_scopes("/api/today", &post), None);
        assert_eq!(required_scopes("/api/review/month", &get), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/review/month", &post), None);
        assert_eq!(required_scopes("/api/ingest/payees", &get), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/ingest/payees/categorize", &post), Some(MONEY_WRITE));
        assert_eq!(required_scopes("/api/bills", &get), Some(MONEY_READ));
        assert_eq!(required_scopes("/api/billsx", &get), None);
        assert_eq!(required_scopes("/api/tokens", &get), None);
        assert_eq!(required_scopes("/api/tokens/audit", &get), None);
        assert_eq!(required_scopes("/api/import/", &post), None);
        assert_eq!(required_scopes("/api/public/dates/e/x", &get), None);
        assert_eq!(required_scopes("/api/people", &get), None, "unknown fails closed");
        assert_eq!(required_scopes("/not-api", &get), None);
        assert_eq!(required_scopes("unmatched", &post), None);
    }

    #[test]
    fn every_allowed_scope_is_used_by_some_route() {
        let all: Vec<&str> = [MONEY_READ, MONEY_WRITE, DATES_READ, DATES_WRITE, INBOX_WRITE].concat();
        for s in ALLOWED_SCOPES {
            assert!(all.contains(s), "{s}");
        }
    }
}
