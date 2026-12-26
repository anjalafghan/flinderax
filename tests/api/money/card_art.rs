//! A card's 3D pictures (`joy card-art`): on the list, served to the card's owner only, gone with the card.

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::common::{app_with, real_person};

#[tokio::test]
async fn pictures_are_for_the_cards_owner_only_and_go_with_it() {
    let photos = std::env::temp_dir().join(format!("joy-card-art-{:08x}", rand::random::<u32>()));
    let dir = photos.join("card-art");
    std::fs::create_dir_all(&dir).unwrap();
    let t = app_with(|mut s| { s.photos_dir = photos.clone().into(); s }, |_| axum::Router::new()).await;
    let (owner, other) = (real_person(&t, "cardart").await, real_person(&t, "cardartb").await);
    t.exec(&format!("INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('ca1', '{}', 'Blue', 'Bank', 1, 1)", owner.user_id)).await;
    let list = |bearer: String| { let t = &t; async move { t.call(Method::GET, "/api/card/get_all_cards", &[("authorization", &bearer)], None).await.json } };
    assert!(list(owner.bearer()).await["cards"][0]["art"].is_null(), "no pictures yet");

    t.exec("INSERT INTO card_art (card_id, file, name, width, height, moment, turn, created_at) VALUES ('ca1', 'cabc', 'A blue card', 6, 4, 2, 3, '2026-12-24T08:00:00Z')").await;
    for f in ["cabc.webp", "cabc.pack", "cother.webp"] { std::fs::write(dir.join(f), f).unwrap(); }
    let still = list(owner.bearer()).await["cards"][0]["art"]["still"].as_str().unwrap().to_string();
    assert_eq!(still, "/api/card/art/ca1/cabc.webp");

    let ask = |path: &str, bearer: Option<String>| { let (t, path) = (&t, path.to_string()); async move {
        let headers: Vec<(&str, &str)> = bearer.as_deref().map(|b| ("authorization", b)).into_iter().collect();
        t.call(Method::GET, &path, &headers, None).await
    } };
    let r = ask(&still, Some(owner.bearer())).await;
    assert_eq!((r.status, r.text.as_str(), r.headers["content-type"].to_str().unwrap()), (StatusCode::OK, "cabc.webp", "image/webp"));
    assert_eq!(ask(&still, Some(other.bearer())).await.status, StatusCode::NOT_FOUND, "someone else's card");
    assert_eq!(ask(&still, None).await.status, StatusCode::UNAUTHORIZED);
    for wrong in ["/api/card/art/ca1/cother.webp", "/api/card/art/ca1/cabc.db", "/api/card/art/ca1/..%2Fcabc.webp"] {
        assert_eq!(ask(wrong, Some(owner.bearer())).await.status, StatusCode::NOT_FOUND, "{wrong}");
    }

    let r = t.call(Method::POST, "/api/card/delete", &[("authorization", &owner.bearer())], Some(json!({ "card_id": "ca1" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "the pictures went with the card");
    std::fs::remove_dir_all(&photos).unwrap();
}
