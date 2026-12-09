//! T4: TypeScript types generated from the Rust API structs, so the web can't drift from them.
//! The test writes `web/src/services/generated.ts` with `UPDATE_GOLDEN=1` and fails when the file
//! is stale. Add a struct by deriving `ts_rs::TS` on it and listing it below; then use it from the
//! web instead of a hand-kept interface. Amounts are paise, well under 2^53, so `i64` is `number`.

use ts_rs::{Config, TS};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/web/src/services/generated.ts");

fn render() -> String {
    let cfg = Config::new().with_large_int("number");
    let decls = [
        crate::handlers::plan::Settings::decl(&cfg),
        crate::joy::api::BudgetView::decl(&cfg),
        crate::joy::api::Rollover::decl(&cfg),
        crate::joy::api::PastMonth::decl(&cfg),
    ];
    let mut out = String::from("// Generated from the Rust structs by `src/ts_bindings.rs`. Do not edit:\n// change the struct, then run `UPDATE_GOLDEN=1 cargo test ts_bindings`.\n\n");
    for d in decls {
        out += "export ";
        out += &d;
        out += "\n\n";
    }
    out.trim_end().to_string() + "\n"
}

#[test]
fn generated_types_match_the_rust_structs() {
    let now = render();
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(FILE, &now).unwrap();
        return;
    }
    let pinned = std::fs::read_to_string(FILE).unwrap_or_default();
    assert!(pinned == now, "web/src/services/generated.ts is stale; rerun with UPDATE_GOLDEN=1");
}
