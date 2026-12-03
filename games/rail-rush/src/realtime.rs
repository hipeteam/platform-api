//! Realtime router and shared state for Rail Rush.
//! Mounts WebSocket + ticket endpoints under `/api/rail-rush/*`.

use crate::room::RoomManager;
use crate::ws::{issue_ticket, ws_handler};
use axum::{
    routing::{get, post},
    Router,
};
use core_auth::AuthService;
use std::sync::Arc;

/// Shared state for the rail-rush realtime service.
#[derive(Clone)]
pub struct RailRushState {
    pub room_manager: RoomManager,
    pub auth_service: Arc<AuthService>,
}

impl RailRushState {
    pub fn new(auth_service: Arc<AuthService>) -> Self {
        Self {
            room_manager: RoomManager::new(),
            auth_service,
        }
    }
}

/// Build the rail-rush axum router.
pub fn router(state: Arc<RailRushState>) -> Router {
    Router::new()
        .route("/ws/:room_code", get(ws_handler))
        .route("/ticket", post(issue_ticket))
        .with_state(state)
}
