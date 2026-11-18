//! AI Hub: provider abstraction, an OpenAI-compatible gateway connector, and a
//! DB-backed gateway service (routing, circuit breaking, quotas, fallback).
//!
//! The transport layer ([`provider`], [`openai`], [`sse`]) is dependency-light;
//! the gateway layer ([`gateway`], [`gateway_stream`], [`repo`], [`routing`],
//! [`breaker`], [`quota`], [`fallback`], [`registry`], [`credentials`]) wires
//! it to PostgreSQL.

pub mod admin;
pub mod breaker;
pub mod credentials;
pub mod error;
pub mod fallback;
pub mod gateway;
pub mod gateway_stream;
pub mod openai;
pub mod provider;
pub mod quota;
pub mod registry;
pub mod repo;
pub mod routing;
pub mod sse;

pub use admin::{router as admin_router, AiHubAdminState};
pub use breaker::{BreakerState, CircuitBreaker};
pub use error::{classify_status, ErrorClassification, ProviderError};
pub use fallback::next_candidate;
pub use gateway::{router, AiHubState};
pub use openai::{join_url, OpenAiCompatibleProvider};
pub use provider::{
    ChatChoice, ChatMessage, ChatRequest, ChatResponse, Delta, LlmProvider, ModelInfo,
    ProviderStream, StreamChoice, StreamChunk, StreamOptions, Usage,
};
pub use quota::QuotaTracker;
pub use routing::{RoutingMode, RoutingState};
pub use sse::{SseDecoder, SseEvent};
