//! Stage 2's money engine through the API. Each area joins as a submodule here (summary, goals,
//! plan, moves, questions, cards, checks); the tables and their import are covered by
//! `import.rs`, `schema.rs` and `lifecycle.rs`.

mod balance;
mod bank_says;
mod bills;
mod card_art;
mod card_payments;
mod card_text;
mod cards;
mod checks;
mod duplicates;
mod goals;
mod months;
mod money_in;
mod moves;
mod moves_per_move;
mod plan;
mod probes;
mod shortfall;
mod questions;
mod recent;
mod summary;
mod take_backs;
mod treats;
mod typed;
mod wants;
mod taps;
mod tap_shapes;
