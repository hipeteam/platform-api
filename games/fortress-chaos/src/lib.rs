//! Fortress Chaos game crate.
//!
//! Mounted by `bin/platform-api` under `/api/fortress-chaos/*`. Provides a
//! server-authoritative 2D co-op castle defense (2-6 players, 20 Hz tick).

pub mod protocol;
pub mod room;
pub mod sim;
pub mod waves;
pub mod ws;
