//! Dates (Joy): the date jar for a couple, ported from the old app's `src/joy` (itself from the
//! standalone Joy app), without the savings jar, quiet marks, vetoes or Dates goals.
//!
//! Also here: `couple` (start, invite, join, leave; from `handlers/couple.rs`), `money` (the
//! `/api/joy/*` summary and settling up; from `handlers/joy.rs`), `pending` ("did it happen?";
//! from `handlers/pending_dates.rs`) and `common` (what these took from `handlers/common.rs`).

// The old crate allowed these crate-wide; the ported Jar code is kept as it was.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

pub mod api;
pub mod common;
pub mod couple;
pub mod ctx;
pub mod db;
pub mod hours;
pub mod names;
pub mod ics;
pub mod money;
pub mod pending;
pub mod photos;
pub mod picker;
pub mod schedule;
pub mod tags;
pub mod travel;
pub mod enrich;
pub mod taste;
pub mod weather;
