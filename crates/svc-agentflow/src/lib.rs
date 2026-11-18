//! AgentFlow: a typed DAG run model and a dynamic executor.
//!
//! Run and node state are enums (not free-form strings/dicts), and the executor
//! derives execution order at runtime from each node's declared dependencies
//! (topological sort), skipping dependents of failed nodes.

pub mod api;

pub use api::{router, AgentFlowState, RunEvent};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// State of an individual DAG node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeState {
    Pending,
    Queued,
    Running,
    WaitingRetry,
    Succeeded,
    Failed,
    Skipped,
    Cancelled,
}

/// Run-level state (mirrors [`NodeState`] variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Pending,
    Queued,
    Running,
    WaitingRetry,
    Succeeded,
    Failed,
    Skipped,
    Cancelled,
}

impl RunState {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            RunState::Succeeded | RunState::Failed | RunState::Skipped | RunState::Cancelled
        )
    }
}

/// Result of a single node execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeResult {
    pub node_id: String,
    pub state: NodeState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Terminal report of a DAG run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub state: RunState,
    pub nodes: Vec<NodeResult>,
}

/// Input passed to each node: its own config plus outputs of completed deps.
#[derive(Debug, Default, Clone)]
pub struct ExecutionContext {
    /// Outputs of upstream nodes keyed by node id.
    pub upstream: HashMap<String, Value>,
}

#[derive(Debug, thiserror::Error)]
pub enum NodeError {
    #[error("node failed: {0}")]
    Failed(String),
    #[error("dependency failed: {0}")]
    Dependency(String),
}

#[async_trait]
pub trait DagNode: Send + Sync {
    fn id(&self) -> &str;
    /// Node ids that must complete successfully before this node runs.
    fn depends_on(&self) -> Vec<String>;
    async fn execute(&self, ctx: &ExecutionContext) -> Result<Value, NodeError>;
    /// Lifecycle hook invoked when a node is skipped due to a failed or skipped dependency.
    async fn on_skipped(&self, _reason: &str) {}
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DagError {
    #[error("duplicate node id: {0}")]
    DuplicateNode(String),
    #[error("unknown dependency: {0}")]
    UnknownDependency(String),
    #[error("cycle detected involving: {0}")]
    Cycle(String),
    #[error("empty graph")]
    Empty,
}

/// Executes a set of [`DagNode`]s honouring declared dependencies.
pub struct DagExecutor {
    nodes: Vec<Arc<dyn DagNode>>,
}

impl DagExecutor {
    pub fn new(nodes: Vec<Arc<dyn DagNode>>) -> Self {
        Self { nodes }
    }

    /// Validate ids, dependencies, and acyclicity (Kahn's algorithm).
    pub fn validate(&self) -> Result<Vec<String>, DagError> {
        if self.nodes.is_empty() {
            return Err(DagError::Empty);
        }
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if !ids.insert(node.id().to_string()) {
                return Err(DagError::DuplicateNode(node.id().to_string()));
            }
        }
        let mut indegree: HashMap<String, usize> = HashMap::new();
        let mut adjacency: HashMap<String, Vec<String>> = HashMap::new();
        for node in &self.nodes {
            indegree.entry(node.id().to_string()).or_insert(0);
            for dep in node.depends_on() {
                if !ids.contains(&dep) {
                    return Err(DagError::UnknownDependency(dep));
                }
                adjacency
                    .entry(dep)
                    .or_default()
                    .push(node.id().to_string());
                *indegree.entry(node.id().to_string()).or_insert(0) += 1;
            }
        }
        let mut queue: VecDeque<String> = self
            .nodes
            .iter()
            .map(|n| n.id().to_string())
            .filter(|id| indegree.get(id).copied().unwrap_or(0) == 0)
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = queue.pop_front() {
            order.push(id.clone());
            if let Some(children) = adjacency.get(&id) {
                for child in children {
                    let deg = indegree.get_mut(child).expect("child exists");
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(child.clone());
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            let cyclic: Vec<String> = indegree
                .into_iter()
                .filter(|(_, deg)| *deg > 0)
                .map(|(id, _)| id)
                .collect();
            return Err(DagError::Cycle(cyclic.join(", ")));
        }
        Ok(order)
    }

    /// Execute the DAG. Dependencies run before dependents; if a dependency
    /// failed or was skipped, the dependent is marked `Skipped` without running.
    pub async fn run(&self) -> Result<RunReport, DagError> {
        let order = self.validate()?;
        let by_id: HashMap<String, Arc<dyn DagNode>> = self
            .nodes
            .iter()
            .map(|node| (node.id().to_string(), node.clone()))
            .collect();

        let mut results: HashMap<String, NodeResult> = HashMap::new();
        let mut outputs: HashMap<String, Value> = HashMap::new();
        let mut failed = false;

        for id in &order {
            let node = &by_id[id];
            let deps = node.depends_on();
            let dep_failed = deps.iter().any(|dep| {
                matches!(
                    results.get(dep).map(|r| r.state),
                    Some(NodeState::Failed) | Some(NodeState::Skipped) | None
                )
            });

            if dep_failed {
                let reason = format!("dependency failed: {}", deps.join(", "));
                node.on_skipped(&reason).await;
                results.insert(
                    id.clone(),
                    NodeResult {
                        node_id: id.clone(),
                        state: NodeState::Skipped,
                        output: None,
                        error: Some(reason),
                    },
                );
                failed = true;
                continue;
            }

            let mut ctx = ExecutionContext::default();
            for dep in &deps {
                if let Some(value) = outputs.get(dep) {
                    ctx.upstream.insert(dep.clone(), value.clone());
                }
            }

            match node.execute(&ctx).await {
                Ok(output) => {
                    outputs.insert(id.clone(), output.clone());
                    results.insert(
                        id.clone(),
                        NodeResult {
                            node_id: id.clone(),
                            state: NodeState::Succeeded,
                            output: Some(output),
                            error: None,
                        },
                    );
                }
                Err(err) => {
                    failed = true;
                    results.insert(
                        id.clone(),
                        NodeResult {
                            node_id: id.clone(),
                            state: NodeState::Failed,
                            output: None,
                            error: Some(err.to_string()),
                        },
                    );
                }
            }
        }

        let state = if failed {
            RunState::Failed
        } else {
            RunState::Succeeded
        };
        let nodes = order
            .iter()
            .map(|id| results.remove(id).expect("every node has a result"))
            .collect();
        Ok(RunReport { state, nodes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockNode {
        id: String,
        deps: Vec<String>,
        fail: bool,
        calls: Arc<AtomicUsize>,
    }

    impl MockNode {
        fn new(id: &str, deps: &[&str], fail: bool, calls: Arc<AtomicUsize>) -> Arc<Self> {
            Arc::new(Self {
                id: id.to_string(),
                deps: deps.iter().map(|s| s.to_string()).collect(),
                fail,
                calls,
            })
        }
    }

    #[async_trait]
    impl DagNode for MockNode {
        fn id(&self) -> &str {
            &self.id
        }
        fn depends_on(&self) -> Vec<String> {
            self.deps.clone()
        }
        async fn execute(&self, _ctx: &ExecutionContext) -> Result<Value, NodeError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(NodeError::Failed("boom".into()))
            } else {
                Ok(Value::String(self.id.clone()))
            }
        }
    }

    fn topo(nodes: Vec<Arc<dyn DagNode>>) -> DagExecutor {
        DagExecutor::new(nodes)
    }

    #[tokio::test]
    async fn diamond_runs_all_in_order() {
        let calls = Arc::new(AtomicUsize::new(0));
        let nodes: Vec<Arc<dyn DagNode>> = vec![
            MockNode::new("a", &[], false, calls.clone()),
            MockNode::new("b", &["a"], false, calls.clone()),
            MockNode::new("c", &["a"], false, calls.clone()),
            MockNode::new("d", &["b", "c"], false, calls.clone()),
        ];
        let report = topo(nodes).run().await.unwrap();
        assert_eq!(report.state, RunState::Succeeded);
        assert_eq!(report.nodes.len(), 4);
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        // 'a' precedes its dependents.
        let pos = |id: &str| report.nodes.iter().position(|n| n.node_id == id).unwrap();
        assert!(pos("a") < pos("b"));
        assert!(pos("a") < pos("c"));
        assert!(pos("b") < pos("d"));
        assert!(pos("c") < pos("d"));
    }

    #[tokio::test]
    async fn failure_skips_dependents() {
        let calls = Arc::new(AtomicUsize::new(0));
        let nodes: Vec<Arc<dyn DagNode>> = vec![
            MockNode::new("a", &[], true, calls.clone()),
            MockNode::new("b", &["a"], false, calls.clone()),
            MockNode::new("c", &[], false, calls.clone()),
        ];
        let report = topo(nodes).run().await.unwrap();
        assert_eq!(report.state, RunState::Failed);
        let a = report.nodes.iter().find(|n| n.node_id == "a").unwrap();
        let b = report.nodes.iter().find(|n| n.node_id == "b").unwrap();
        let c = report.nodes.iter().find(|n| n.node_id == "c").unwrap();
        assert_eq!(a.state, NodeState::Failed);
        assert_eq!(b.state, NodeState::Skipped);
        assert_eq!(c.state, NodeState::Succeeded);
        // b must not execute.
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn rejects_cycle() {
        let calls = Arc::new(AtomicUsize::new(0));
        let nodes: Vec<Arc<dyn DagNode>> = vec![
            MockNode::new("a", &["b"], false, calls.clone()),
            MockNode::new("b", &["a"], false, calls),
        ];
        assert!(matches!(topo(nodes).validate(), Err(DagError::Cycle(_))));
    }

    #[test]
    fn rejects_unknown_dependency() {
        let calls = Arc::new(AtomicUsize::new(0));
        let nodes: Vec<Arc<dyn DagNode>> = vec![MockNode::new("a", &["missing"], false, calls)];
        assert!(matches!(
            topo(nodes).validate(),
            Err(DagError::UnknownDependency(_))
        ));
    }

    #[test]
    fn rejects_duplicate_ids() {
        let calls = Arc::new(AtomicUsize::new(0));
        let nodes: Vec<Arc<dyn DagNode>> = vec![
            MockNode::new("a", &[], false, calls.clone()),
            MockNode::new("a", &[], false, calls),
        ];
        assert!(matches!(
            topo(nodes).validate(),
            Err(DagError::DuplicateNode(_))
        ));
    }
}
