//! Every signed-in GET route, called on a new account, answers without a server error (ported from
//! the old app's `tests/api/read_routes.rs`). The routes are read from the route tables themselves
//! (`ROUTE_FILES`), so a new GET is swept as soon as it is registered; a new route file joins the
//! list. `{param}` segments are sent as `x` (a 404 is fine, a 5xx is not).

use axum::http::{Method, StatusCode};

use crate::common::{app, COUNTER};

/// (route file under `src/`, the function whose routes sit under `prefix` or `None` for the
/// whole file, prefix). A router merged into another (`.merge(x::router())`) is listed on its own,
/// under the prefix it is merged at (preflight F-I7).
const ROUTE_FILES: &[(&str, Option<&str>, &str)] = &[
    ("http/money/mod.rs", None, ""),
    ("http/accounts.rs", None, ""),
    ("http/export.rs", None, ""),
    ("http/auth.rs", None, ""),
    ("http/reminders.rs", None, ""),
    ("http/week.rs", None, ""),
    ("http/ingest/mod.rs", Some("signed_in"), "/api/ingest"),
    ("http/jar.rs", Some("dates"), "/api/dates"),
    ("http/jar.rs", Some("joy"), "/api/joy"),
    ("http/jar.rs", Some("couple"), "/api/couple"),
    ("jar/api/history.rs", Some("router"), "/api/dates"),
    ("jar/api/regular.rs", Some("router"), "/api/dates"),
    ("jar/api/groups.rs", Some("router"), "/api/dates"),
];

/// The body of `fn name` in `text`: from its signature to the next closing brace at column 0.
fn body<'a>(text: &'a str, name: &str) -> &'a str {
    let start = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
    let end = text[start..].find("\n}\n").map_or(text.len(), |e| start + e);
    &text[start..end]
}

/// The GET paths of `.route("…", get(…))` in `text`.
fn get_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(".route(\"") {
        rest = &rest[i + 8..];
        let Some(end) = rest.find('"') else { break };
        let path = &rest[..end];
        let after = rest[end..].trim_start_matches(['"', ',', ' ', '\n']);
        if after.starts_with("get(") {
            out.push(path.to_string());
        }
    }
    out
}

fn swept() -> Vec<String> {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src/");
    let mut out = Vec::new();
    for (file, func, prefix) in ROUTE_FILES {
        let text = std::fs::read_to_string(format!("{src}{file}")).unwrap_or_else(|e| panic!("{file}: {e}"));
        let text = func.map_or(text.as_str(), |f| body(&text, f));
        for p in get_paths(text) {
            let path = format!("{prefix}{p}").trim_end_matches('/').to_string();
            let path = path.split('/').map(|seg| if seg.starts_with('{') { "x" } else { seg }).collect::<Vec<_>>().join("/");
            if path.starts_with("/api/") && !path.starts_with("/api/public/") {
                out.push(path);
            }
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
