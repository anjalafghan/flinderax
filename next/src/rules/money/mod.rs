//! The money engine's pure rules (Stage 2). No IO and no clock: `today` comes in.
//!
//! Foundations (Task 2): the input, the calendar, how lines, the month's budget, goals with draws,
//! and card figures. `plan()` is assembled from them in Task 3.

pub mod budget;
pub mod calendar;
pub mod cards;
pub mod goals;
pub mod how;
pub mod income;
pub mod input;

#[cfg(test)]
mod test_fixtures;
