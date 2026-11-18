//! CORS allowlist integration delegating to [`bm_realtime::cors`] without duplication.

pub use bm_realtime::cors::{
    apply, build_cors_layer, cors_origins_from_env, is_origin_allowed, normalize_origin,
    parse_allowed_origins, ws_origin_allowed, DEFAULT_CORS_ORIGINS,
};
