//! AgentFlow admin API: typed CRUD over the `agentflow_*` tables.
//!
//! The DAG execution engine lives in the crate root ([`crate::DagExecutor`]);
//! this module exposes the control-plane HTTP surface used by the admin UI to
//! manage agents, workflows, providers, workspaces, MCP servers, skills, and
//! runs.

pub mod model;
pub mod repo;
pub mod routes;

pub use routes::{router, AgentFlowState};
