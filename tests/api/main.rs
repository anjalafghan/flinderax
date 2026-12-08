//! The API test suite, as one test binary: one link and one launch instead of one per file.
//! Each file is a module; shared harness in `common`. Add new API tests as a module here.
//!
//! Two files stay binaries of their own because they change process-wide state:
//! `tests/backup_restore.rs` points `JOY_PHOTOS_DIR` and `BACKUP_DIR` at folders of its own, and
//! `tests/log_privacy.rs` captures logs, which other threads' requests would disturb (tracing caches
//! per call site, process-wide, whether anyone listens).

mod common;

mod api_tokens;
mod auth_integration;
mod dates_api;
mod dates_kept;
mod dates_pages_golden;
mod dates_regulars;
mod dates_sealed;
mod discipline;
mod lifecycle;
mod money_wiring;
mod transfers;
mod paseto_compat;
mod sms_fixtures;
mod spare;
mod sms_parse_golden;
mod wedding;
mod read_routes;
mod route_contract;
