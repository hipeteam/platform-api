//! Anima Arena / Battle Pet World: species catalog, creature growth, server-
//! authoritative PvE combat, social tamers, realtime matchmaking tickets, and
//! the realtime PvP lobby WebSocket hub.
//!
//! Mirrors the Python `app/routes/battle_pets.py` REST surface
//! (`/api/battle-pets/*`) plus the `protocol: "v1"` realtime PvP lobby served at
//! `/api/battle-pets/ws/pvp/:room` (see [`ws`]).

pub mod battle;
pub mod repo;
pub mod routes;
pub mod security;
pub mod species;
pub mod ws;

pub use routes::{router, AnimaState};
pub use security::WsOriginGuard;
pub use ws::Hub;
