//! AgentFlow admin API: typed CRUD over the `agentflow_*` tables, realtime
//! event streams, and background DAG execution.
//!
//! The DAG execution engine lives in the crate root ([`crate::DagExecutor`]);
//! this module exposes the control-plane HTTP/SSE/WS surface used by the admin UI
//! to manage agents, workflows, providers, runtimes, workspaces, MCP servers,
//! skills, approvals, settings, runtime commands, and runs.

pub mod command_queue;
pub mod executor;
pub mod llm_client;
pub mod model;
pub mod repo;
pub mod routes;

pub use model::RunEvent;
pub use routes::{router, AgentFlowState};
