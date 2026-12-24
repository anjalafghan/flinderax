//! joy, rebuilt: one axum server over one SQLite file, serving the JSON API and the built web app.

pub mod cli;
pub mod config;
pub mod db;
pub mod http;
pub mod jar;
pub mod card_art;
pub mod keepsake;
pub mod memory;
pub mod rules;
pub mod state;
pub mod time;
pub mod validate;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

#[cfg(test)]
mod ts_bindings;
