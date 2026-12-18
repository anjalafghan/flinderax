//! The API test suite, as one test binary: one link and one launch instead of one per file.
//! Each area is a module; the shared harness is `common`. Add new API tests as a module here.

mod common;

mod auth;
mod backup;
mod health;
mod health_marks;
mod import;
mod instants;
mod ingest;
mod jar;
mod lifecycle;
mod money;
mod push;
mod people;
mod read_routes;
mod reminders;
mod review;
mod route_contract;
mod schema;
mod today;
mod server_errors;
mod tokens;
mod week;
