//! Every signed-in GET route without a path parameter, read from the route tables themselves, must
//! answer a brand-new account (alone, then in a couple) without a server error. A new route joins
//! the sweep on its own. It catches the empty-state crashes and SQL mistakes a happy-path test
//! skips: a division by zero months, a `fetch_one` on no rows, an unwrap on a missing setting.

use crate::common::TestApp;
use serde_json::json;

const APP: &str = include_str!("../../src/app.rs");
const ROUTE_FILES: &[(&str, &str)] = &[
    ("account", include_str!("../../src/routes/account.rs")),
    ("activity", include_str!("../../src/routes/activity.rs")),
    ("analyses", include_str!("../../src/routes/analyses.rs")),
    ("api_tokens", include_str!("../../src/routes/api_tokens.rs")),
    ("bills", include_str!("../../src/routes/bills.rs")),
    ("card", include_str!("../../src/routes/card.rs")),
    ("checkin", include_str!("../../src/routes/checkin.rs")),
    ("common", include_str!("../../src/routes/common.rs")),
    ("couple", include_str!("../../src/routes/couple.rs")),
    ("couple_goals", include_str!("../../src/routes/couple_goals.rs")),
    ("dashboard", include_str!("../../src/routes/dashboard.rs")),
    ("dates", include_str!("../../src/routes/dates.rs")),
    ("diet", include_str!("../../src/routes/diet.rs")),
    ("goals", include_str!("../../src/routes/goals.rs")),
    ("ingest", include_str!("../../src/routes/ingest.rs")),
    ("joy", include_str!("../../src/routes/joy.rs")),
    ("moves", include_str!("../../src/routes/moves.rs")),
    ("people", include_str!("../../src/routes/people.rs")),
    ("plan", include_str!("../../src/routes/plan.rs")),
    ("push", include_str!("../../src/routes/push.rs")),
    ("reminders", include_str!("../../src/routes/reminders.rs")),
    ("review", include_str!("../../src/routes/review.rs")),
    ("rewards", include_str!("../../src/routes/rewards.rs")),
    ("work", include_str!("../../src/routes/work.rs")),
    ("year", include_str!("../../src/routes/year.rs")),
];

/// The text of the balanced `( ... )` that starts at `open`.
fn balanced(s: &str, open: usize) -> &str {
    let mut depth = 0;
    for (i, c) in s[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &s[open..=open + i];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced parentheses in app.rs")
}

/// The `get` paths in a block of `.route("...", get(...))` calls.
fn gets(block: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = block;
    while let Some(i) = rest.find(".route(") {
        let call = balanced(rest, i + ".route".len());
        let path = call.split('"').nth(1).unwrap_or_default();
        let after = call[call.find(path).unwrap() + path.len() + 1..].trim_start_matches([',', ' ', '\n']);
        if after.starts_with("get(") || after.starts_with("axum::routing::get(") {
            out.push(path.to_string());
        }
        rest = &rest[i + call.len()..];
    }
    out
}

/// The body of `pub fn routes(` in a route file (not its public or hook routes).
fn routes_fn(file: &str) -> &str {
    let start = file.find("pub fn routes(").expect("a routes() function");
    let end = file[start + 1..].find("\npub fn ").map_or(file.len(), |e| start + 1 + e);
    &file[start..end]
}

fn signed_in_get_paths() -> Vec<String> {
    let mut paths = Vec::new();
    let mut rest = APP;
    while let Some(i) = rest.find(".nest(") {
        let block = balanced(rest, i + ".nest".len());
        rest = &rest[i + block.len()..];
        if !block.contains("protected(") {
            continue;
        }
        let prefix = block.split('"').nth(1).unwrap();
        let inner = match block.split("routes::").nth(1).and_then(|r| r.split("::routes(").next()).filter(|n| !n.contains(|c: char| !c.is_alphanumeric() && c != '_')) {
            Some(name) => gets(routes_fn(ROUTE_FILES.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("add src/routes/{name}.rs to ROUTE_FILES")).1)),
            None => gets(block),
        };
        paths.extend(inner.into_iter().filter(|p| !p.contains('{')).map(|p| if p == "/" { prefix.to_string() } else { format!("{prefix}{p}") }));
    }
    paths
}

#[test]
fn the_sweep_finds_the_routes() {
    let paths = signed_in_get_paths();
    assert!(paths.len() >= 60, "only {} routes found; did app.rs change shape? {paths:?}", paths.len());
    for known in ["/api/brief", "/api/dashboard/streaks", "/api/plan/road", "/api/ingest/reconcile", "/api/export", "/api/coming-up"] {
        assert!(paths.iter().any(|p| p == known), "{known} missing from {paths:?}");
    }
}

#[tokio::test]
async fn no_read_route_fails_a_new_account_alone_or_in_a_couple() {
    let t = TestApp::new().await;
    let solo = t.session("sweep").await;
    let (a, b) = (t.session("sweepa").await, t.session("sweepb").await);
    t.post("/api/couple/create", &a.token, json!({})).await;
    let code = t.post("/api/couple/invite", &a.token, json!({})).await.json["code"].as_str().unwrap().to_string();
    assert!(t.post("/api/couple/join", &b.token, json!({"code": code})).await.status.is_success());

    let (mut failures, mut answered, paths) = (Vec::new(), 0, signed_in_get_paths());
    for path in &paths {
        for (who, token) in [("alone", &solo.token), ("in a couple", &a.token)] {
            let r = t.get(path, token).await;
            answered += usize::from(r.status.is_success());
            if r.status.is_server_error() {
                failures.push(format!("{path} ({who}): {} {}", r.status, r.text.chars().take(200).collect::<String>()));
            }
        }
    }
    assert!(failures.is_empty(), "server errors on a new account:\n{}", failures.join("\n"));
    // Guards the sweep itself: if most routes refused (a lost sign-in, a wrong prefix), it proved nothing.
    assert!(answered * 4 >= paths.len() * 2 * 3, "only {answered} of {} calls answered 2xx", paths.len() * 2);
}
