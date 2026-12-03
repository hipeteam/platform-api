//! Rail Rush game crate.
//!
//! Mounted by `bin/platform-api` under `/api/rail-rush/*`. Provides a
//! server-authoritative 2D co-op train builder (2-6 players, 20 Hz tick).

pub mod map_gen;
pub mod protocol;
pub mod realtime;
pub mod room;
pub mod sim;
pub mod ws;
