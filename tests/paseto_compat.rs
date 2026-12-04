//! A session token issued by an older build must still sign in after a crate upgrade, or every
//! phone is signed out on deploy. The token below was issued by rusty_paseto 0.9 with a fixed test
//! key and an expiry in 2099; regenerate only on purpose with `GEN_PASETO=1 cargo test --test paseto_compat -- --nocapture`.

use std::sync::Arc;

use rusty_paseto::prelude::{Key, PasetoSymmetricKey};

const KEY: [u8; 32] = [42u8; 32];
const ISSUED_BY_0_9: &str = "v4.local.IOWODoMxHCx_CB5qv9If5_rkbTLpnfTtzzng6_-dLJ70iOhs7-GPF7L1lJuT8Fku0s07poGI6rNBX33zRBaeQQPKQw4pCZ4THVchoe5gu8TYBTe4LxpCeFPEeqo69I1DTyTrLmWKfz3o_HZSC6hu5b5BrZ0UE-hZYJyEL7ViTyeiaOpZID52r8JeEAP_DDJsa33r4E6uWkA1NJUDAAPWXzbKc4GZNt7Qvvra0xrbkOXH39v8M1WLnQlkuSCH5SdME0DAPUk1H7wYwEnR";

#[test]
fn tokens_issued_before_the_upgrade_still_parse() {
    let key = Arc::new(PasetoSymmetricKey::from(Key::from(&KEY)));
    if std::env::var("GEN_PASETO").is_ok() {
        let exp = time::OffsetDateTime::from_unix_timestamp(4_102_444_800).unwrap(); // 2100-01-01
        let t = joy::handlers::common::get_paseto_token("user-123", "user".into(), 3, &key, exp).ok().unwrap();
        println!("TOKEN={t}");
        return;
    }
    let claims = rusty_paseto::prelude::PasetoParser::<rusty_paseto::core::V4, rusty_paseto::core::Local>::default()
        .check_claim(rusty_paseto::prelude::ExpirationClaim::default())
        .parse(ISSUED_BY_0_9, &key)
        .expect("a token from the previous crate version must still parse");
    assert_eq!(claims["sub"], "user-123");
    assert_eq!(claims["role"], "user");
    assert_eq!(claims["tv"], 3);
}
