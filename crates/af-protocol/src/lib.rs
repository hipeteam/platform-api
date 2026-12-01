use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    FsRead,
    FsWrite,
    FsList,
    Exec,
    Git,
    WorktreeCreate,
    WorktreeRemove,
    Verify,
    OpenIde,
    BuildReviewBundle,
    McpCall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeActionKind {
    Verify,
    BuildReviewBundle,
    OpenIde,
}

impl WorktreeActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::BuildReviewBundle => "build_review_bundle",
            Self::OpenIde => "open_ide",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeAction {
    pub id: Uuid,
    pub runtime_id: Uuid,
    pub worktree_id: Uuid,
    pub kind: WorktreeActionKind,
    pub worktree_path: String,
    pub args: Value,
    pub timeout_secs: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeCommand {
    pub id: Uuid,
    pub run_id: Uuid,
    pub step_id: Uuid,
    pub seq: i64,
    pub kind: ToolKind,
    pub args: Value,
    pub idempotency_key: String,
    pub requires_approval: bool,
    pub timeout_secs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRequest {
    pub runtime_id: Uuid,
    pub max: u8,
    pub wait_secs: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CommandOutcome {
    Ok { output: Value, truncated: bool },
    Err { code: String, message: String },
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{de::DeserializeOwned, Serialize};
    use serde_json::Value;
    use uuid::Uuid;

    fn round_trip<T>(value: T)
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let encoded = serde_json::to_value(&value).expect("serialization succeeds");
        let decoded: T = serde_json::from_value(encoded).expect("deserialization succeeds");
        assert_eq!(decoded, value);
    }

    #[test]
    fn tool_kind_serde_round_trip() {
        for kind in [
            ToolKind::FsRead,
            ToolKind::FsWrite,
            ToolKind::FsList,
            ToolKind::Exec,
            ToolKind::Git,
            ToolKind::WorktreeCreate,
            ToolKind::WorktreeRemove,
            ToolKind::Verify,
            ToolKind::OpenIde,
            ToolKind::BuildReviewBundle,
            ToolKind::McpCall,
        ] {
            round_trip(kind);
        }
    }

    #[test]
    fn command_outcome_serde_round_trip() {
        for outcome in [
            CommandOutcome::Ok {
                output: serde_json::json!({"ok": true}),
                truncated: false,
            },
            CommandOutcome::Err {
                code: "tool_failed".to_string(),
                message: "failed".to_string(),
            },
            CommandOutcome::Cancelled,
        ] {
            round_trip(outcome);
        }
    }

    #[test]
    fn runtime_command_serde_round_trip() {
        round_trip(RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 42,
            kind: ToolKind::FsRead,
            args: Value::Null,
            idempotency_key: "step-1".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        });
    }

    #[test]
    fn worktree_action_serde_round_trip() {
        let action = WorktreeAction {
            id: Uuid::new_v4(),
            runtime_id: Uuid::new_v4(),
            worktree_id: Uuid::new_v4(),
            kind: WorktreeActionKind::BuildReviewBundle,
            worktree_path: "C:\\repo\\.wt\\task".to_string(),
            args: serde_json::json!({"gates": []}),
            timeout_secs: 30,
        };
        let encoded = serde_json::to_value(&action).expect("serialization succeeds");
        assert_eq!(encoded["kind"], "build_review_bundle");
        round_trip(action);
    }
}
