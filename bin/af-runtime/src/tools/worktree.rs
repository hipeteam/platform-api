use crate::jail::resolve;
use crate::tools::{resolve_worktree, ToolCtx, ToolError, ToolResult};
use af_protocol::{CommandOutcome, RuntimeCommand};
use dashmap::DashMap;
use once_cell::sync::Lazy;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::timeout;

const MAX_ACTIVE_WORKTREES_PER_REPO: usize = 2;
const SLUG_LEN: usize = 8;

// Per-repo mutex to serialize worktree creation and avoid race conditions (CR-07)
static WORKTREE_MUTEXES: Lazy<DashMap<String, Arc<Mutex<()>>>> = Lazy::new(DashMap::new);

fn get_worktree_mutex(repo_path: &Path) -> Arc<Mutex<()>> {
    let key = repo_path.to_string_lossy().to_string();
    WORKTREE_MUTEXES
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn strip_extended_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

fn slugify(task_slug: &str) -> String {
    let slug: String = task_slug
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-')
        .collect::<String>()
        .replace(' ', "-")
        .to_ascii_lowercase();
    let trimmed = slug.trim_matches('-');
    if trimmed.len() > SLUG_LEN {
        trimmed[..SLUG_LEN].to_string()
    } else if trimmed.is_empty() {
        "worktree".to_string()
    } else {
        trimmed.to_string()
    }
}

#[allow(dead_code)]
fn wt_parent(repo: &Path) -> PathBuf {
    repo.join(".wt")
}

pub async fn run_worktree_create(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let repo = cmd
        .args
        .get("repo")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'repo' argument".to_string()))?;
    let base_branch = cmd
        .args
        .get("base_branch")
        .and_then(|v| v.as_str())
        .unwrap_or("main");
    let task_slug = cmd
        .args
        .get("task_slug")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'task_slug' argument".to_string()))?;

    let safe_repo = strip_extended_prefix(&resolve(&ctx.root, repo)?);
    let parent_relative = Path::new(repo).join(".wt");
    let parent_relative = parent_relative
        .to_str()
        .ok_or_else(|| ToolError::InvalidArgs("Repo path is not valid UTF-8".to_string()))?;

    // Serialize check-and-create per repo to avoid race condition (CR-07)
    let mutex = get_worktree_mutex(&safe_repo);
    let _guard = mutex.lock().await;

    let mut parent = strip_extended_prefix(&resolve(&ctx.root, parent_relative)?);
    if parent != wt_parent(&safe_repo) {
        return Err(ToolError::NotAllowed(
            "Worktree directory must be the repository's .wt directory".to_string(),
        ));
    }
    let mut active = 0usize;
    if parent.exists() {
        for entry in std::fs::read_dir(&parent).map_err(ToolError::Io)? {
            let entry = entry.map_err(ToolError::Io)?;
            if entry.file_type().map_err(ToolError::Io)?.is_dir() {
                active += 1;
            }
        }
    }
    if active >= MAX_ACTIVE_WORKTREES_PER_REPO {
        return Ok(CommandOutcome::Err {
            code: "WORKTREE_LIMIT".to_string(),
            message: format!(
                "Maximum {} active worktrees per repo reached",
                MAX_ACTIVE_WORKTREES_PER_REPO
            ),
        });
    }

    let slug = slugify(task_slug);
    let branch = format!("task/{}", slug);

    std::fs::create_dir_all(&parent).map_err(ToolError::Io)?;
    parent = strip_extended_prefix(&resolve(&ctx.root, parent_relative)?);
    if parent != wt_parent(&safe_repo) {
        return Err(ToolError::NotAllowed(
            "Worktree directory must be the repository's .wt directory".to_string(),
        ));
    }
    let worktree_path = parent.join(&slug);
    let worktree_path_str: &str = worktree_path
        .to_str()
        .ok_or_else(|| ToolError::NotAllowed("worktree path is not valid UTF-8".to_string()))?;

    let output = Command::new("git")
        .args([
            "worktree",
            "add",
            worktree_path_str,
            "-b",
            &branch,
            base_branch,
        ])
        .current_dir(&safe_repo)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| ToolError::Execution(format!("git worktree add failed: {}", e)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(CommandOutcome::Err {
            code: "GIT_WORKTREE_FAILED".to_string(),
            message: format!(
                "git worktree add exited with code {}: {}",
                output.status.code().unwrap_or(-1),
                stderr.trim()
            ),
        });
    }

    let target_dir = parent.join("_target");
    std::fs::create_dir_all(&target_dir).map_err(ToolError::Io)?;

    Ok(CommandOutcome::Ok {
        output: json!({
            "worktree_path": worktree_path.to_string_lossy(),
            "branch": branch,
            "slug": slug,
            "cargo_target_dir": target_dir.to_string_lossy(),
        }),
        truncated: false,
    })
}

pub async fn run_worktree_remove(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let path = cmd
        .args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'path' argument".to_string()))?;
    let repo = cmd
        .args
        .get("repo")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'repo' argument".to_string()))?;
    let force = cmd
        .args
        .get("force")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let candidate_path = resolve(&ctx.root, path)?;
    let safe_repo = resolve(&ctx.root, repo)?;
    if !candidate_path.exists() {
        return Ok(CommandOutcome::Err {
            code: "NOT_FOUND".to_string(),
            message: format!("Worktree not found: {}", path),
        });
    }

    let safe_path = resolve_worktree(&ctx.root, path)?;
    let worktree_parent = wt_parent(&safe_repo);
    if safe_path == worktree_parent || !safe_path.starts_with(&worktree_parent) {
        return Err(ToolError::NotAllowed(
            "Worktree path must be inside the repository's .wt directory".to_string(),
        ));
    }

    if !force {
        let dirty = is_dirty(&safe_path).await;
        if dirty {
            return Ok(CommandOutcome::Err {
                code: "DIRTY_WORKTREE".to_string(),
                message: "Worktree has uncommitted changes; use force:true to remove".to_string(),
            });
        }
    }

    let mut args = vec!["worktree", "remove", safe_path.to_str().unwrap()];
    if force {
        args.push("--force");
    }

    let status = Command::new("git")
        .args(&args)
        .current_dir(&safe_repo)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .status()
        .await
        .map_err(|e| ToolError::Execution(format!("git worktree remove failed: {}", e)))?;

    if !status.success() {
        return Ok(CommandOutcome::Err {
            code: "GIT_WORKTREE_REMOVE_FAILED".to_string(),
            message: format!(
                "git worktree remove exited with code {}",
                status.code().unwrap_or(-1)
            ),
        });
    }

    Ok(CommandOutcome::Ok {
        output: json!({"removed": true, "path": path}),
        truncated: false,
    })
}

async fn is_dirty(repo_root: &std::path::Path) -> bool {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(repo_root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match timeout(Duration::from_secs(10), output).await {
        Ok(Ok(out)) if out.status.success() => !out.stdout.is_empty(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_protocol::{RuntimeCommand, ToolKind};
    use std::path::PathBuf;
    use tempfile::TempDir;
    use uuid::Uuid;

    fn test_ctx(root: PathBuf) -> ToolCtx {
        ToolCtx {
            root,
            runtime_id: Uuid::new_v4(),
            exec_allowlist: vec![],
            max_output_bytes: 256 * 1024,
            ide_cli: "code".to_string(),
        }
    }

    fn make_cmd(args: serde_json::Value, requires_approval: bool) -> RuntimeCommand {
        RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::WorktreeCreate,
            args,
            idempotency_key: "test-key".to_string(),
            requires_approval,
            timeout_secs: 30,
        }
    }

    fn init_git_repo(dir: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        run_git(dir, &["init", "--quiet"]);
        run_git(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        run_git(dir, &["config", "user.email", "test@test"]);
        run_git(dir, &["config", "user.name", "Test"]);
        run_git(dir, &["commit", "--quiet", "--allow-empty", "-m", "init"]);
    }

    fn run_git(dir: &std::path::Path, args: &[&str]) {
        let _ = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .status();
    }

    #[tokio::test]
    async fn worktree_create_basic() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "my-task"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Ok { output, .. } => {
                let path = output["worktree_path"].as_str().unwrap();
                assert!(path.contains(&format!(".wt{}", std::path::MAIN_SEPARATOR_STR)));
                assert!(path.contains("my-task"));
                assert!(std::path::Path::new(path).exists());
                let branch = output["branch"].as_str().unwrap();
                assert_eq!(branch, "task/my-task");
                let target = output["cargo_target_dir"].as_str().unwrap();
                assert!(target.contains(&format!(".wt{}_target", std::path::MAIN_SEPARATOR_STR)));
            }
            _ => panic!("expected Ok outcome"),
        }
    }

    #[tokio::test]
    async fn worktree_slug_sanitized() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "../Bad Task Name!!!"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Ok { output, .. } => {
                let slug = output["slug"].as_str().unwrap();
                assert!(slug.len() <= SLUG_LEN);
                assert!(!slug.contains(".."));
                assert!(!slug.contains(' '));
                let path = output["worktree_path"].as_str().unwrap();
                assert!(path.contains(&format!(".wt{}", std::path::MAIN_SEPARATOR_STR)));
                assert!(!path.contains(".."));
            }
            _ => panic!("expected Ok outcome"),
        }
    }

    #[tokio::test]
    async fn worktree_create_rejects_third_active() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);
        let parent = wt_parent(&repo);
        std::fs::create_dir_all(&parent).unwrap();
        std::fs::create_dir_all(parent.join("wt-one")).unwrap();
        std::fs::create_dir_all(parent.join("wt-two")).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "third"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "WORKTREE_LIMIT"),
            _ => panic!("expected WORKTREE_LIMIT error"),
        }
    }

    #[tokio::test]
    async fn worktree_path_stays_under_wt_dir() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "ok-slug"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Ok { output, .. } => {
                let path = output["worktree_path"].as_str().unwrap();
                let pb = PathBuf::from(path);
                assert!(pb.starts_with(temp.path().join("repo").join(".wt")));
            }
            _ => {
                panic!("expected Ok outcome, got {:?}", outcome);
            }
        }
    }

    #[tokio::test]
    async fn worktree_create_with_dot_repo_stays_in_jail() {
        // Test CR-04: repo="." should create worktree inside jail root, not outside
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);

        // Use ctx.root = repo, and repo="."
        let ctx = test_ctx(repo.clone());
        let cmd = make_cmd(
            serde_json::json!({"repo": ".", "base_branch": "main", "task_slug": "audit"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Ok { output, .. } => {
                let path = output["worktree_path"].as_str().unwrap();
                let pb = PathBuf::from(path);
                // Worktree should be inside the repo (ctx.root), not in parent
                assert!(
                    pb.starts_with(&repo),
                    "Worktree path should be within repo: {}",
                    path
                );
                assert!(
                    pb.starts_with(repo.join(".wt")),
                    "Worktree should be under .wt dir: {}",
                    path
                );
                assert!(
                    !path.contains(".."),
                    "Worktree path should not contain parent traversal"
                );
            }
            _ => panic!("expected Ok outcome, got {:?}", outcome),
        }
    }

    #[tokio::test]
    async fn worktree_create_rejects_junction_outside_jail() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("workspace");
        std::fs::create_dir_all(&root).unwrap();
        let repo = root.join("repo");
        let outside = temp.path().join("outside");
        init_git_repo(&repo);
        std::fs::create_dir_all(&outside).unwrap();
        let wt_parent = repo.join(".wt");

        #[cfg(windows)]
        {
            let output = std::process::Command::new("cmd")
                .args([
                    "/C",
                    "mklink",
                    "/J",
                    wt_parent.to_str().unwrap(),
                    outside.to_str().unwrap(),
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Failed to create junction: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &wt_parent).unwrap();

        let ctx = test_ctx(root);
        let cmd = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "escape"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(
            matches!(result, Err(ToolError::Jail(_))),
            "Expected jail rejection, got {result:?}"
        );
        assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
    }

    #[tokio::test]
    async fn worktree_remove_rejects_worktree_outside_repo_wt() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        let repo = root.join("repo");
        let outside = root.join("outside-task");
        init_git_repo(&repo);
        std::fs::create_dir_all(repo.join(".wt")).unwrap();

        let output = std::process::Command::new("git")
            .args([
                "worktree",
                "add",
                outside.to_str().unwrap(),
                "-b",
                "task/outside",
                "main",
            ])
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Failed to create linked worktree: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        let cmd = RuntimeCommand {
            id: uuid::Uuid::new_v4(),
            run_id: uuid::Uuid::new_v4(),
            step_id: uuid::Uuid::new_v4(),
            seq: 1,
            kind: af_protocol::ToolKind::WorktreeRemove,
            args: serde_json::json!({
                "path": "outside-task",
                "repo": "repo",
                "force": true
            }),
            idempotency_key: "remove-outside-worktree".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_worktree_remove(&cmd, &test_ctx(root.to_path_buf())).await;
        assert!(
            matches!(result, Err(ToolError::NotAllowed(_))),
            "Expected worktree removal rejection, got {result:?}"
        );
        assert!(outside.exists(), "Outside worktree must not be removed");
    }

    #[tokio::test]
    async fn worktree_remove_refuses_dirty_without_force() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);
        let parent = wt_parent(&repo);
        std::fs::create_dir_all(&parent).unwrap();
        let wt = parent.join("wt-remove");
        run_git(
            &repo,
            &[
                "worktree",
                "add",
                wt.to_str().unwrap(),
                "-b",
                "task/wt-remove",
                "main",
            ],
        );
        run_git(
            &wt,
            &["commit", "--quiet", "--allow-empty", "-m", "init-wt"],
        );
        std::fs::write(wt.join("dirty.txt"), "dirty").unwrap();

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"path": "repo/.wt/wt-remove", "repo": "repo", "force": false}),
            true,
        );

        let result = run_worktree_remove(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "DIRTY_WORKTREE"),
            _ => panic!("expected DIRTY_WORKTREE error"),
        }
    }

    #[tokio::test]
    async fn worktree_remove_not_found() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"path": ".wt/nonexistent", "repo": "repo", "force": true}),
            true,
        );

        let result = run_worktree_remove(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "NOT_FOUND"),
            _ => panic!("expected NOT_FOUND error"),
        }
    }

    #[tokio::test]
    async fn worktree_remove_force_succeeds() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);
        let parent = wt_parent(&repo);
        std::fs::create_dir_all(&parent).unwrap();
        let wt = parent.join("wt-remove");
        run_git(
            &repo,
            &[
                "worktree",
                "add",
                wt.to_str().unwrap(),
                "-b",
                "task/wt-remove",
                "main",
            ],
        );
        run_git(
            &wt,
            &["commit", "--quiet", "--allow-empty", "-m", "init-wt"],
        );

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"path": "repo/.wt/wt-remove", "repo": "repo", "force": true}),
            true,
        );

        let result = run_worktree_remove(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Ok { output, .. } => {
                assert_eq!(output["removed"], true);
                assert!(!wt.exists());
            }
            _ => {
                panic!("expected Ok outcome, got {:?}", outcome);
            }
        }
    }

    #[tokio::test]
    async fn shared_cargo_target_dir_created() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);

        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "target-test"}),
            false,
        );

        let result = run_worktree_create(&cmd, &ctx).await;
        assert!(result.is_ok());
        let target = temp.path().join("repo").join(".wt").join("_target");
        assert!(target.is_dir());
    }

    #[tokio::test]
    async fn worktree_create_serialized_per_repo_cr07() {
        // CR-07: Test that concurrent worktree creation for the same repo is serialized
        // and doesn't exceed the limit due to race conditions
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        init_git_repo(&repo);

        let ctx = test_ctx(temp.path().to_path_buf());

        // Pre-create one worktree to leave only 1 slot (MAX=2)
        let parent = repo.join(".wt");
        std::fs::create_dir_all(&parent).unwrap();
        run_git(
            &repo,
            &[
                "worktree",
                "add",
                parent.join("wt-existing").to_str().unwrap(),
                "-b",
                "task/wt-existing",
                "main",
            ],
        );

        // Now try to create two worktrees concurrently for the same repo
        // Both should see 1 active, but only one should succeed
        let cmd1 = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "concurrent-1"}),
            false,
        );
        let cmd2 = make_cmd(
            serde_json::json!({"repo": "repo", "base_branch": "main", "task_slug": "concurrent-2"}),
            false,
        );

        let ctx1 = ctx.clone();
        let ctx2 = ctx.clone();

        let handle1 = tokio::spawn(async move { run_worktree_create(&cmd1, &ctx1).await });
        let handle2 = tokio::spawn(async move { run_worktree_create(&cmd2, &ctx2).await });

        let (result1, result2) = tokio::join!(handle1, handle2);
        let result1 = result1.unwrap();
        let result2 = result2.unwrap();

        // One should succeed, one should fail with WORKTREE_LIMIT
        let outcomes: Vec<_> = vec![result1, result2];
        let ok_count = outcomes
            .iter()
            .filter(|r| matches!(r, Ok(CommandOutcome::Ok { .. })))
            .count();
        let limit_err_count = outcomes
            .iter()
            .filter(
                |r| matches!(r, Ok(CommandOutcome::Err { code, .. }) if code == "WORKTREE_LIMIT"),
            )
            .count();

        assert_eq!(ok_count, 1, "Exactly one worktree creation should succeed");
        assert_eq!(limit_err_count, 1, "One should fail with WORKTREE_LIMIT");

        // Verify only 2 worktrees total exist (the pre-existing + 1 new)
        // Exclude _target directory from count
        let mut active = 0;
        if parent.exists() {
            for entry in std::fs::read_dir(&parent).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name != "_target" {
                        active += 1;
                    }
                }
            }
        }
        assert_eq!(
            active, 2,
            "Should have exactly 2 active worktrees (pre-existing + 1 new)"
        );
    }
}
