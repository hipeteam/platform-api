use af_protocol::ToolKind;
use serde_json::{json, Value};

pub(super) fn definitions(allowed: &[String]) -> Result<Vec<Value>, String> {
    let mut tools = Vec::new();
    for name in allowed {
        let (description, parameters) = match name.as_str() {
            "fs_read" => (
                "Read a file inside the workspace.",
                json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}),
            ),
            "fs_write" => (
                "Write a file inside the workspace.",
                json!({"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"],"additionalProperties":false}),
            ),
            "fs_list" => (
                "List files inside the workspace.",
                json!({"type":"object","properties":{"path":{"type":"string"}},"additionalProperties":false}),
            ),
            "exec" => (
                "Run an allowlisted program without a shell.",
                json!({"type":"object","properties":{"program":{"type":"string"},"args":{"type":"array","items":{"type":"string"}}},"required":["program","args"],"additionalProperties":false}),
            ),
            _ => {
                return Err(format!(
                    "Unsupported tool in permissions.tool_policy: {name}"
                ))
            }
        };
        tools.push(json!({
            "type": "function",
            "function": {"name": name, "description": description, "parameters": parameters}
        }));
    }
    Ok(tools)
}

pub(super) fn parse_kind(name: &str) -> Option<ToolKind> {
    match name {
        "fs_read" => Some(ToolKind::FsRead),
        "fs_write" => Some(ToolKind::FsWrite),
        "fs_list" => Some(ToolKind::FsList),
        "exec" => Some(ToolKind::Exec),
        _ => None,
    }
}

pub(super) fn tool_name(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::FsRead => "fs_read",
        ToolKind::FsWrite => "fs_write",
        ToolKind::FsList => "fs_list",
        ToolKind::Exec => "exec",
        ToolKind::Git => "git",
        ToolKind::WorktreeCreate => "worktree_create",
        ToolKind::WorktreeRemove => "worktree_remove",
        ToolKind::Verify => "verify",
        ToolKind::OpenIde => "open_ide",
        ToolKind::BuildReviewBundle => "build_review_bundle",
        ToolKind::McpCall => "mcp_call",
    }
}

pub(super) fn requires_approval(kind: ToolKind, args: &Value) -> bool {
    match kind {
        ToolKind::FsWrite | ToolKind::WorktreeRemove | ToolKind::McpCall => true,
        ToolKind::Exec => !is_read_only_exec(args),
        _ => false,
    }
}

fn is_read_only_exec(args: &Value) -> bool {
    let program = args.get("program").and_then(Value::as_str);
    let command_args: Vec<&str> = args
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    matches!(
        (program, command_args.as_slice()),
        (Some("git"), ["status" | "diff" | "log", ..])
            | (Some("cargo"), ["check" | "test" | "clippy", ..])
            | (Some("cargo"), ["fmt", "--check", ..])
    )
}

pub(super) fn parse_arguments(arguments: &Value) -> Result<Value, ()> {
    match arguments {
        Value::Object(_) => Ok(arguments.clone()),
        Value::String(raw) => serde_json::from_str(raw).map_err(|_| ()),
        _ => Err(()),
    }
}
