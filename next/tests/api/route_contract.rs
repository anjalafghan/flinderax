//! Every `/api/...` path the web app (`next/web/src`) and the Claude connector (`next/mcp/src`)
//! spell out must reach a route on the server, so a renamed or removed route fails here instead of
//! in a page or a tool (ported from the old app's test).
//!
//! Each path is sent as `OPTIONS`, so no handler runs: a known path answers 405 (or 401 before
//! that); an unknown one answers `api_not_found`'s 404 (or, under a nested area, the page).

use crate::common::{Res, app};
use axum::http::Method;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "node_modules" && name != "dist" {
                sources(&path, out);
            }
        } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.") {
            out.push(path);
        }
    }
}

/// Path bases a file builds its paths from: `const BASE = "/api/dates"` and
/// ``const base = (id: string) => `/api/couple-goals/${id}` ``, as (name, value).
fn bases(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().trim_start_matches("export ").strip_prefix("const ") else { continue };
        let Some((name, value)) = rest.split_once(" = ") else { continue };
        let value = value.split_once("=> ").map_or(value, |(_, v)| v).trim_end_matches(';');
        let quoted = value.len() > 2 && matches!(value.as_bytes()[0], b'"' | b'\'' | b'`') && value.ends_with(&value[..1]);
        if quoted && value[1..].starts_with("/api/") {
            out.push((name.trim().to_string(), value[1..value.len() - 1].to_string()));
        }
    }
    out
}

/// The `/api/...` string and template literals in one file, with a base constant written in
/// (`${BASE}/jar`, `${base(id)}/items`), each other `${...}` path segment as `1`, and any query
/// (`?...`, or a `${...}` glued to the end of a segment) dropped. A literal that ends in `/` is the
/// start of a concatenation, so it gets a `1` too. The bases themselves are prefixes, not paths.
fn api_paths(text: &str) -> Vec<String> {
    let bases = bases(text);
    let mut text = text.to_string();
    for (name, value) in &bases {
        let value = value.replace("${", "${__"); // keep its own parameters for the pass below
        text = text.replace(&format!("${{{name}}}"), &value);
        while let Some(i) = text.find(&format!("${{{name}(")) {
            let close = text[i..].find(")}").map_or(text.len(), |c| i + c + 2);
            text.replace_range(i..close, &value);
        }
    }
    let skip: Vec<&str> = bases.iter().map(|(_, v)| v.as_str()).collect();
    let mut out = Vec::new();
    for quote in ['"', '\'', '`'] {
        let needle = format!("{quote}/api/");
        let mut rest = text.as_str();
        while let Some(i) = rest.find(&needle) {
            let body = &rest[i + 1..];
            let end = body.find(quote).unwrap_or(body.len());
            let raw = &body[..end];
            rest = &body[end.min(body.len())..];
            if skip.contains(&raw.replace("${__", "${").as_str()) {
                continue;
            }
            let (mut lit, mut tail) = (String::new(), raw);
            while let Some(s) = tail.find("${") {
                lit.push_str(&tail[..s]);
                if !lit.ends_with('/') {
                    tail = ""; // a query glued onto the path: the path ends here
                    break;
                }
                lit.push('1');
                tail = &tail[tail[s..].find('}').map_or(tail.len(), |c| s + c + 1)..];
            }
            lit.push_str(tail);
            if let Some(q) = lit.find('?') {
                lit.truncate(q);
            }
            if lit == "/api/" || lit.contains(char::is_whitespace) {
                continue;
            }
            if lit.ends_with('/') {
                lit.push('1');
            }
            out.push(lit);
        }
    }
    out
}

#[tokio::test]
async fn every_api_path_the_clients_call_reaches_a_server_route() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("web/src"), &mut files);
    sources(&root.join("mcp/src"), &mut files);

    let mut paths: Vec<(String, String)> = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        for p in api_paths(&text) {
            paths.push((p, f.strip_prefix(root).unwrap().display().to_string()));
        }
    }
    paths.sort();
    paths.dedup_by(|a, b| a.0 == b.0);
    assert!(paths.len() > 40, "found only {} client paths; is the scan still reading the sources?", paths.len());
    for built in ["/api/dates/kept", "/api/common/login"] {
        assert!(paths.iter().any(|(p, _)| p == built), "{built} should come from a path base; is the scan still expanding them?");
    }
    // The connector is scanned too: its write tools and a templated read.
    for from_mcp in ["/api/dates/groups/confirm", "/api/dates/slips/1/dress", "/api/dates/year/1/1", "/api/card/get_all_cards"] {
        assert!(paths.iter().any(|(p, f)| p == from_mcp && f.starts_with("mcp/")), "{from_mcp} should be found in next/mcp/src");
    }

    let app = app().await;
    // No handler runs for OPTIONS, so a 404 (or the page) can only mean no route matched.
    let no_route = |res: &Res| {
        res.status == axum::http::StatusCode::NOT_FOUND
            || res.headers.get("content-type").is_some_and(|c| c.to_str().unwrap_or("").starts_with("text/html"))
    };
    // The check itself: made-up paths must be caught, or nothing below means anything.
    for bogus in ["/api/no-such-area/list", "/api/dates/no-such-route", "/api/dates/slips/1/want"] {
        let res = app.call(Method::OPTIONS, bogus, &[], None).await;
        assert!(no_route(&res), "{bogus} answered {} instead of no route", res.status);
    }
    let mut missing = Vec::new();
    for (path, file) in &paths {
        if no_route(&app.call(Method::OPTIONS, path, &[], None).await) {
            missing.push(format!("{path}  ({file})"));
        }
    }
    assert!(missing.is_empty(), "client paths with no server route:\n{}", missing.join("\n"));
}

#[test]
fn the_scan_reads_plain_template_and_concatenated_paths() {
    let src = r#"
const BASE = "/api/dates";
const base = (id: string) => `/api/goals/${id}`;
get("/api/a/list"); post(`/api/b/${id}/x?y=${z}`); "/api/c/" + id; '/api/d';
get(`${BASE}/jar`); get(`${base(goalId)}/budget`); get(`/api/e${q ? `?q=${q}` : ""}`);
if (!path.startsWith("/api/")) throw 1;
"#;
    let mut got = api_paths(src);
    got.sort();
    assert_eq!(got, ["/api/a/list", "/api/b/1/x", "/api/c/1", "/api/d", "/api/dates/jar", "/api/e", "/api/goals/1/budget"]);
}

/// Routes whose page is still to come (Stage 4's Me pages, Task 9) are held to the same contract
/// now: each answers as a route, never as "no route".
#[tokio::test]
async fn routes_ahead_of_their_pages_reach_the_server() {
    let app = app().await;
    for path in ["/api/week", "/api/week/tick", "/api/week/food", "/api/week/targets"] {
        let res = app.call(Method::OPTIONS, path, &[], None).await;
        let no_route = res.status == axum::http::StatusCode::NOT_FOUND || res.headers.get("content-type").is_some_and(|c| c.to_str().unwrap_or("").starts_with("text/html"));
        assert!(!no_route, "{path} has no server route ({})", res.status);
    }
}
