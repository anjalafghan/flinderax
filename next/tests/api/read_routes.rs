//! Every signed-in GET route, called on a new account, answers without a server error (ported from
//! the old app's `tests/api/read_routes.rs`). The routes are read from the route tables themselves
//! (`ROUTE_FILES`), so a new GET is swept as soon as it is registered; a new route file joins the
//! list. `{param}` segments are sent as `x` (a 404 is fine, a 5xx is not).

use axum::http::{Method, StatusCode};

use crate::common::{app, COUNTER};

/// (route file under `src/`, the function whose routes sit under `prefix` or `None` for the
/// whole file, prefix). A router merged into another (`.merge(x::router())`) is listed on its own,
/// under the prefix it is merged at (preflight F-I7).
pub(crate) const ROUTE_FILES: &[(&str, Option<&str>, &str)] = &[
    ("http/tokens/mod.rs", None, ""),
    ("http/money/mod.rs", None, ""),
    ("http/accounts.rs", None, ""),
    ("http/export.rs", None, ""),
    ("http/auth.rs", None, ""),
    ("http/reminders.rs", None, ""),
    ("http/week.rs", None, ""),
    ("http/treats.rs", None, ""),
    ("http/push.rs", Some("routes"), ""),
    ("http/people.rs", None, ""),
    ("http/health.rs", None, ""),
    ("http/today.rs", None, ""),
    ("http/review.rs", None, ""),
    ("http/internal.rs", None, ""),
    ("http/ingest/mod.rs", Some("signed_in"), "/api/ingest"),
    ("http/ingest/mod.rs", Some("routes"), ""),
    ("http/jar.rs", Some("dates"), "/api/dates"),
    ("http/jar.rs", Some("joy"), "/api/joy"),
    ("http/jar.rs", Some("couple"), "/api/couple"),
    ("jar/api/history.rs", Some("router"), "/api/dates"),
    ("jar/api/regular.rs", Some("router"), "/api/dates"),
    ("jar/api/groups.rs", Some("router"), "/api/dates"),
    // No login: not swept (below), but the token decisions (`tokens.rs`) cover them too.
    ("http/jar.rs", Some("public_dates"), "/api/public/dates"),
    ("jar/api/history.rs", Some("public_router"), "/api/public/dates"),
    ("jar/api/regular.rs", Some("public_router"), "/api/public/dates"),
];

/// The body of `fn name` in `text`: from its signature to the next closing brace at column 0.
fn body<'a>(text: &'a str, name: &str) -> &'a str {
    let start = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
    let end = text[start..].find("\n}\n").map_or(text.len(), |e| start + e);
    &text[start..end]
}

/// Every `(path, method)` of `.route("…", get(…).post(…))` in `text`. The method router after the
/// path is read up to the `)` that closes `.route(`; at its own level, `get`/`post`/`put`/`patch`/
/// `delete` name methods (so `get(a).post(b)` is two, and `post(x).layer(…)` is one).
pub(crate) fn route_paths(text: &str) -> Vec<(String, Method)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(".route(\"") {
        rest = &rest[i + 8..];
        let Some(end) = rest.find('"') else { break };
        let path = rest[..end].to_string();
        let mut depth = 0usize;
        let mut word = String::new();
        for ch in rest[end + 1..].chars() {
            match ch {
                '(' if depth == 0 => {
                    let method = match word.as_str() {
                        "get" => Some(Method::GET),
                        "post" => Some(Method::POST),
                        "put" => Some(Method::PUT),
                        "patch" => Some(Method::PATCH),
                        "delete" => Some(Method::DELETE),
                        _ => None,
                    };
                    out.extend(method.map(|m| (path.clone(), m)));
                    depth = 1;
                }
                '(' => depth += 1,
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                c if depth == 0 && (c.is_ascii_alphanumeric() || c == '_') => word.push(c),
                _ if depth == 0 => word.clear(),
                _ => {}
            }
            if ch == '(' || ch == ')' {
                word.clear();
            }
        }
    }
    out
}

/// `path` nested under `prefix` as axum 0.8 joins them: a nest's `/` route is the prefix itself
/// (`/api/couple`, which is what axum matches and `MatchedPath` reports; `/api/couple/` is a 404).
fn nested(prefix: &str, path: &str) -> String {
    if path == "/" && !prefix.is_empty() { prefix.to_string() } else { format!("{prefix}{path}") }
}

/// Every `(full path, method)` in the route tables of `ROUTE_FILES`, with each file's prefix.
pub(crate) fn all_routes() -> Vec<(String, Method)> {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src/");
    let mut out = Vec::new();
    for (file, func, prefix) in ROUTE_FILES {
        let text = std::fs::read_to_string(format!("{src}{file}")).unwrap_or_else(|e| panic!("{file}: {e}"));
        let text = func.map_or(text.as_str(), |f| body(&text, f));
        out.extend(route_paths(text).into_iter().map(|(p, m)| (nested(prefix, &p), m)));
    }
    out
}

pub(crate) fn swept() -> Vec<String> {
    let mut out = Vec::new();
    for (path, method) in all_routes() {
        if method != Method::GET {
            continue;
        }
        let path = path.trim_end_matches('/').to_string();
        let path = path.split('/').map(|seg| if seg.starts_with('{') { "x" } else { seg }).collect::<Vec<_>>().join("/");
        if path.starts_with("/api/") && !path.starts_with("/api/public/") {
            out.push(path);
        }
    }
    out.sort();
    out.dedup();
    out
}

#[tokio::test]
async fn every_signed_in_get_answers_without_a_server_error() {
    let paths = swept();
    for must in ["/api/wants", "/api/week", "/api/dashboard/summary", "/api/goals", "/api/ingest/transactions", "/api/dates/jar", "/api/dates/groups", "/api/dates/kept"] {
        assert!(paths.iter().any(|p| p == must), "{must} is swept: {paths:?}");
    }
    let t = app().await;
    let s = t.sign_up(&format!("reads{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await;
    for path in &paths {
        let r = t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await;
        assert!(!r.status.is_server_error(), "{path}: {} {}", r.status, r.text);
        assert_ne!(r.status, StatusCode::UNAUTHORIZED, "{path}: signed in");
    }
}
