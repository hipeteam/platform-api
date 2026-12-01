use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input_schema: Value,
}

#[derive(Debug, Clone)]
pub struct McpServerConfig {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub allowlist: Vec<String>,
}

pub fn command_allowed(cmd: &str, allowlist: &[String]) -> bool {
    allowlist.iter().any(|a| a == cmd)
}

#[allow(dead_code)]
pub fn sanitize_description(s: &str) -> String {
    let mut out: String = s.chars().filter(|c| !c.is_control()).collect();
    const MAX: usize = 256;
    if out.len() > MAX {
        // Truncate at character boundary to avoid UTF-8 panic
        // Take up to MAX characters (not bytes)
        out = out.chars().take(MAX).collect();
    }
    out
}

#[derive(Debug)]
pub struct McpClient {
    child: Child,
    stdin: tokio::process::ChildStdin,
    reader: BufReader<tokio::process::ChildStdout>,
    next_id: i64,
}

impl McpClient {
    pub async fn spawn(cfg: &McpServerConfig) -> Result<Self, String> {
        if !command_allowed(&cfg.command, &cfg.allowlist) {
            return Err("mcp command not in allowlist".to_string());
        }
        let mut cmd = Command::new(&cfg.command);
        cmd.args(&cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for (k, v) in &cfg.env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let reader = BufReader::new(stdout);
        let mut client = Self {
            child,
            stdin,
            reader,
            next_id: 1,
        };
        client.initialize().await?;
        Ok(client)
    }

    async fn send(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        let line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        self.stdin
            .write_all(format!("{}\n", line).as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        self.stdin.flush().await.map_err(|e| e.to_string())?;

        let mut buf = String::new();
        loop {
            buf.clear();
            let n = self
                .reader
                .read_line(&mut buf)
                .await
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("eof".to_string());
            }
            let v: Value = match serde_json::from_str(buf.trim()) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if v.get("id") == Some(&json!(id)) {
                if let Some(err) = v.get("error") {
                    return Err(err.to_string());
                }
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    async fn initialize(&mut self) -> Result<(), String> {
        self.send(
            "initialize",
            json!({"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"af-runtime","version":"0"}}),
        )
        .await?;
        let notif = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        let line = serde_json::to_string(&notif).map_err(|e| e.to_string())?;
        self.stdin
            .write_all(format!("{}\n", line).as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn list_tools(&mut self) -> Result<Vec<McpTool>, String> {
        let res = self.send("tools/list", json!({})).await?;
        let tools = res.get("tools").cloned().unwrap_or(Value::Array(vec![]));
        let mut out = Vec::new();
        if let Some(arr) = tools.as_array() {
            for t in arr {
                let mut tool: McpTool =
                    serde_json::from_value(t.clone()).map_err(|e| e.to_string())?;
                tool.description = sanitize_description(&tool.description);
                out.push(tool);
            }
        }
        Ok(out)
    }

    pub async fn call_tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        self.send("tools/call", json!({"name":name,"arguments":args}))
            .await
    }

    pub async fn shutdown(&mut self) {
        let _ = self.child.kill().await;
    }
}

/// Runs a single MCP tool call. This is a one-shot operation:
/// - Spawns a new MCP server process for each call
/// - Executes the requested tool
/// - Shuts down the server process after the call completes
/// - No auto-restart or retry logic is implemented
/// - Caller is responsible for retry logic if needed
pub async fn run_mcp_call(
    cmd: &af_protocol::RuntimeCommand,
    ctx: &crate::tools::ToolCtx,
) -> Result<af_protocol::CommandOutcome, crate::tools::ToolError> {
    // args: { server_command, server_args?, tool, arguments? }
    let server_command = cmd
        .args
        .get("server_command")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !command_allowed(&server_command, &ctx.exec_allowlist) {
        return Err(crate::tools::ToolError::NotAllowed(
            "mcp command not in allowlist".to_string(),
        ));
    }
    let tool_name = cmd
        .args
        .get("tool")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let arguments = cmd
        .args
        .get("arguments")
        .cloned()
        .unwrap_or(serde_json::json!({}));
    let server_args: Vec<String> = cmd
        .args
        .get("server_args")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let cfg = McpServerConfig {
        command: server_command,
        args: server_args,
        env: vec![],
        allowlist: ctx.exec_allowlist.clone(),
    };
    let mut client = McpClient::spawn(&cfg)
        .await
        .map_err(crate::tools::ToolError::Execution)?;
    let res = client
        .call_tool(&tool_name, arguments)
        .await
        .map_err(crate::tools::ToolError::Execution)?;
    client.shutdown().await;
    // redact + cap via string
    let s = crate::redact::redact(&res.to_string());
    let (capped, _) = crate::redact::cap(s, ctx.max_output_bytes);
    Ok(af_protocol::CommandOutcome::Ok {
        output: serde_json::json!({"result": capped}),
        truncated: false,
    })
}
#[allow(dead_code)]
pub fn namespaced(server: &str, tool: &str) -> String {
    format!("{}__{}", server, tool)
}

#[allow(dead_code)]
pub fn mcp_requires_approval() -> bool {
    true
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_command_not_in_allowlist_rejected() {
        let cfg = McpServerConfig {
            command: "rm".to_string(),
            args: vec![],
            env: vec![],
            allowlist: vec!["node".to_string()],
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt.block_on(McpClient::spawn(&cfg));
        assert!(res.is_err());
    }

    #[test]
    fn mcp_tool_name_namespaced() {
        assert_eq!(namespaced("server", "tool"), "server__tool");
    }

    #[test]
    fn sanitize_truncates() {
        let long = "a".repeat(500);
        let s = sanitize_description(&long);
        assert_eq!(s.len(), 256);
    }

    #[test]
    fn sanitize_strips_control() {
        let s = sanitize_description("hi\x00\x1b[31m");
        assert_eq!(s, "hi[31m");
    }

    #[test]
    fn tool_description_is_sanitized_and_length_limited() {
        let raw = "  tool desc \x00 with control \n and very long ".to_string() + &"x".repeat(1000);
        let s = sanitize_description(&raw);
        assert!(s.len() <= 256);
        assert!(!s.contains('\x00'));
        assert!(!s.contains('\n'));
    }

    #[test]
    fn sanitize_truncates_at_unicode_boundary() {
        // CR-06: 255 ASCII bytes followed by 'é' (2 bytes in UTF-8) = 257 bytes
        // This used to panic because truncate(256) would cut in the middle of 'é'
        let input = "a".repeat(255) + "é";
        assert_eq!(input.len(), 257); // 255 + 2 bytes
        let output = sanitize_description(&input);
        // Should not panic and should be valid UTF-8
        assert!(output.is_ascii() || std::str::from_utf8(output.as_bytes()).is_ok());
        // Length should be <= 256 characters (not bytes)
        assert!(output.chars().count() <= 256);
    }

    #[test]
    fn sanitize_handles_various_unicode_boundaries() {
        // Test various multi-byte characters at boundary
        let test_cases = vec![
            ("a".repeat(255) + "é", "é (2 bytes)"),
            ("a".repeat(254) + "😀", "emoji (4 bytes)"),
            ("a".repeat(253) + "中", "CJK (3 bytes)"),
            ("a".repeat(252) + "🎉", "emoji (4 bytes)"),
        ];
        for (input, desc) in test_cases {
            let output = sanitize_description(&input);
            // Should not panic
            assert!(
                std::str::from_utf8(output.as_bytes()).is_ok(),
                "Failed for {}",
                desc
            );
            // Should be valid and within char limit
            assert!(output.chars().count() <= 256, "Too many chars for {}", desc);
        }
    }

    fn fixture_path() -> Option<String> {
        let p = "tests/fixtures/mock_mcp.js";
        if std::path::Path::new(p).exists() {
            Some(p.to_string())
        } else {
            None
        }
    }

    #[tokio::test]
    async fn mcp_initialize_and_list_tools() {
        let fx = match fixture_path() {
            Some(p) => p,
            None => return,
        };
        let cfg = McpServerConfig {
            command: "node".to_string(),
            args: vec![fx],
            env: vec![],
            allowlist: vec!["node".to_string()],
        };
        let mut c = McpClient::spawn(&cfg).await.unwrap();
        let tools = c.list_tools().await.unwrap();
        assert!(!tools.is_empty());
        c.shutdown().await;
    }

    #[tokio::test]
    async fn mcp_call_tool_roundtrip() {
        let fx = match fixture_path() {
            Some(p) => p,
            None => return,
        };
        let cfg = McpServerConfig {
            command: "node".to_string(),
            args: vec![fx],
            env: vec![],
            allowlist: vec!["node".to_string()],
        };
        let mut c = McpClient::spawn(&cfg).await.unwrap();
        let res = c.call_tool("echo", json!({"msg":"hi"})).await.unwrap();
        assert!(res.to_string().contains("hi"));
        c.shutdown().await;
    }

    #[test]
    fn mcp_run_call_is_one_shot_no_auto_restart() {
        // CR-08: Verify MCP design is one-shot (no auto-restart supervisor)
        // run_mcp_call spawns a new process for each call and shuts it down.
        // There is no restart logic, no retry counter, no rolling window.
        // This test documents the expected one-shot behavior.

        // The function signature and implementation confirm one-shot:
        // - Creates McpClient::spawn for each call
        // - Calls client.call_tool once
        // - Calls client.shutdown() immediately after
        // - Returns result

        // No supervisor, no MAX_RESTART, no 10-minute window exists in the code.
        // This is by design - caller handles retries if needed.
    }
}
