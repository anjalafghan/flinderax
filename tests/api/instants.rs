//! Every instant the server sends is `YYYY-MM-DDTHH:MM:SSZ` (UTC), and every day is `YYYY-MM-DD`
//! (Stage 5, Task 4): the Date Jar's stored `DATETIME` text, its unix seconds and the money side
//! all leave in one shape, so the web never has to guess a zone.

use axum::http::Method;
use serde_json::{Value, json};

use crate::common::{COUNTER, Res, Session, TestApp, app};
use crate::read_routes::swept;

fn is_instant(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b[19] == b'Z'
        && b[10] == b'T'
        && [4, 7].iter().all(|&i| b[i] == b'-')
        && [13, 16].iter().all(|&i| b[i] == b':')
        && b.iter().enumerate().all(|(i, c)| matches!(i, 4 | 7 | 10 | 13 | 16 | 19) || c.is_ascii_digit())
}

fn is_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Every string under a key ending `_at`, `_as_of` or `as_of`: (path, value).
fn instants(v: &Value, path: &str, out: &mut Vec<(String, String)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let here = format!("{path}.{k}");
                match x {
                    Value::String(s) if k.ends_with("_at") || k.ends_with("as_of") => out.push((here, s.clone())),
                    _ => instants(x, &here, out),
                }
            }
        }
        Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| instants(x, &format!("{path}[{i}]"), out)),
        _ => {}
    }
}

async fn send(t: &TestApp, m: Method, p: &str, s: &Session, body: Option<Value>) -> Res {
    t.call(m, p, &[("authorization", &s.bearer())], body).await
}

#[tokio::test]
async fn every_instant_sent_is_utc() {
    let t = app().await;
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (a, b) = (t.sign_up(&format!("insa{n}")).await, t.sign_up(&format!("insb{n}")).await);
    assert!(send(&t, Method::POST, "/api/couple/create", &a, Some(json!({}))).await.status.is_success());
    let code = send(&t, Method::POST, "/api/couple/invite", &a, Some(json!({}))).await.json["code"].as_str().unwrap().to_string();
    assert!(send(&t, Method::POST, "/api/couple/join", &b, Some(json!({"code": code}))).await.status.is_success());
    let kept = send(&t, Method::POST, "/api/dates/history/custom", &a, Some(json!({"title": "Picnic", "on": "2026-03-14", "cost": "1,200"}))).await;
    assert!(kept.status.is_success(), "{}", kept.text);
    let reg = send(&t, Method::POST, "/api/dates/regulars", &a, Some(json!({"title": "Chai", "days": [2, 4], "cost": "300"}))).await;
    assert!(reg.status.is_success(), "{}", reg.text);
    let tok = send(&t, Method::POST, "/api/tokens", &a, Some(json!({"name": "probe", "scopes": ["money:read"]}))).await;
    assert!(tok.status.is_success(), "{}", tok.text);

    let mut seen = 0;
    for path in swept() {
        for who in [&a, &b] {
            let r = send(&t, Method::GET, &path, who, None).await;
            let mut found = Vec::new();
            instants(&r.json, "", &mut found);
            for (at, s) in found {
                assert!(is_instant(&s) || is_day(&s), "{path}{at} = {s:?}: not UTC `…Z` or a day");
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "the sweep found no instants at all: it checks nothing");
}
