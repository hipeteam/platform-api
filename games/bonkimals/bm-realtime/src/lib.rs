pub mod cors;
pub mod http_auth;
pub mod http_routes;
pub mod leaderboard;
pub mod lobby_ops;
pub mod match_actor;
pub mod room_manager;
pub mod room_types;
pub mod simulation;
pub mod ws_dispatch;
pub mod ws_handler;

pub mod server {
    pub use crate::http_routes::{
        build_bm_router, build_bm_state, build_router, spawn_background_tasks, AppState,
    };
}

pub use core_auth::LoginRateLimiter;
pub use http_routes::{
    build_bm_router, build_bm_state, build_router, graceful_shutdown, spawn_background_tasks,
    AppState,
};
pub use match_actor::{
    build_sorted_match_player_records, sim_event_to_server_message, sort_players_for_match_result,
    spawn_room_actor, step_room_supervised,
};
pub use room_manager::RoomManager;
pub use room_types::{
    PlayerInfo, Room, RoomBroadcast, RoomError, RoomManagerConfig, RoomResult, RoomState,
};
pub use simulation::RoomSimulation;
pub use ws_handler::{clamp_mash_count, MAX_MASH_PER_MESSAGE};

use chrono::Utc;
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

pub type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub room_code: String,
    pub player_id: String,
    pub exp: usize,
    pub iat: usize,
    pub is_guest: bool,
}

pub fn create_jwt_token(
    player_id: Uuid,
    room_code: &str,
    is_guest: bool,
    secret: &[u8],
    expiry_hours: u64,
) -> std::result::Result<String, jsonwebtoken::errors::Error> {
    let now = Utc::now();
    let exp = now + chrono::Duration::hours(expiry_hours as i64);
    let claims = Claims {
        sub: player_id.to_string(),
        room_code: room_code.to_string(),
        player_id: player_id.to_string(),
        exp: exp.timestamp() as usize,
        iat: now.timestamp() as usize,
        is_guest,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret),
    )
}

pub fn validate_jwt_token(
    token: &str,
    secret: &[u8],
) -> std::result::Result<Claims, jsonwebtoken::errors::Error> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;
    let token_data = decode::<Claims>(token, &DecodingKey::from_secret(secret), &validation)?;
    Ok(token_data.claims)
}

pub fn create_guest_ticket(player_id: Uuid, room_code: &str, secret: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC can take key of any size");
    let payload = format!("{player_id}:{room_code}:{}", Utc::now().timestamp());
    mac.update(payload.as_bytes());
    let code = hex::encode(mac.finalize().into_bytes());
    format!("{payload}:{code}")
}

pub fn validate_guest_ticket(ticket: &str, secret: &[u8]) -> Option<(Uuid, String)> {
    let parts: Vec<&str> = ticket.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let (player_id_str, room_code, timestamp_str, provided_code) =
        (parts[0], parts[1], parts[2], parts[3]);
    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    let payload = format!("{player_id_str}:{room_code}:{timestamp_str}");
    mac.update(payload.as_bytes());
    let expected_code = hex::encode(mac.finalize().into_bytes());
    if !core_auth::constant_time_eq(expected_code.as_bytes(), provided_code.as_bytes()) {
        return None;
    }
    let timestamp: i64 = timestamp_str.parse().ok()?;
    if Utc::now().timestamp() - timestamp > 3600 {
        return None;
    }
    let player_id = Uuid::parse_str(player_id_str).ok()?;
    Some((player_id, room_code.to_string()))
}
