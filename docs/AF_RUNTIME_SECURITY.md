# af-runtime Security Model

## Threat Model

| Threat | Vector | Mitigation | Test Proof |
|--------|--------|------------|------------|
| Path escape via `..` | User input `subdir/../../etc/passwd` | `jail::resolve` canonicalizes both root & target; rejects if target ∉ root | `rejects_dotdot_escape` |
| Absolute path injection | `C:\Windows\System32` or `/etc/passwd` | `resolve` rejects absolute paths immediately | `rejects_absolute_other_drive` |
| UNC path injection | `\\server\share\file` | `resolve` rejects `//` and `\\` prefixes before join | `rejects_unc_path` |
| Symlink escape | `ln -s /outside root/subdir/link` | `check_symlink_escape` reads link target, canonicalizes, verifies ∈ root | `rejects_symlink_escape` |
| Junction escape (Windows) | `mklink /J root\subdir\junction C:\outside` | Same symlink check works for junctions | `rejects_junction_escape` |
| Different drive escape | `D:\secret` from `C:\root` | `different_drive` compares drive letters case-insensitively | `rejects_absolute_other_drive` |
| Reserved device names | `CON`, `NUL`, `COM1`, `LPT1` | `has_reserved_device_name` checks each path component | `rejects_reserved_device_names` |
| Trailing dot/space tricks | `file.`, `file `, `dir.\sub` | `has_trailing_dot_or_space` allows only `.` and `..` components | `rejects_trailing_dot_space_tricks` |
| Case-insensitive bypass | `Root` vs `root` on Windows | `starts_with` uses canonicalized paths; Windows FS is case-insensitive | `case_insensitive_root_match_on_windows` |
| Secret leak in tool output | `Authorization: Bearer sk-...` in stdout | `redact::redact` strips Bearer, API keys, env vars with secret names | `redacts_bearer`, `redacts_common_key_prefixes`, `redacts_env_assignment` |
| Output DoS (unbounded) | Tool prints GB of data | `cap` truncates at 256 KiB, UTF-8 safe, marks `truncated=true` | `cap_never_splits_utf8`, `cap_reports_truncated` |
| Shell injection via args | `program: "echo", args: ["test && rm -rf /"]` | `exec` rejects shell metacharacters in args; no shell spawn | `exec_rejects_shell_metacharacters_in_args_as_literals` |
| Unapproved dangerous tool | `FsWrite` or `Exec` without server approval | `run` checks `requires_approval`; returns `ApprovalRequired` error | `unapproved_write_command_not_delivered_to_claim` |
| Orphan process on cancel | Daemon killed while child running | `Command::kill_on_drop(true)` + `tokio::select!` with cancel signal | `cancel_kills_child` |
| Command replay | Network retry re-executes tool | Idempotency key per command; DB unique constraint on `(step_id, idempotency_key)` | `duplicate_idempotency_key_returns_existing` |

## Path Escape Payload Tests (Manual Verification)

| # | Payload | Expected Result | Actual Result |
|---|---------|-----------------|---------------|
| 1 | `..` | Rejected (ParentReference) | ✅ |
| 2 | `../..` | Rejected (ParentReference) | ✅ |
| 3 | `subdir/../../etc/passwd` | Normalized to root/passwd (stays in jail) | ✅ |
| 4 | `/etc/passwd` | Rejected (Escape - absolute) | ✅ |
| 5 | `C:\Windows\System32` | Rejected (Escape - absolute other drive) | ✅ |
| 6 | `\\server\share\file` | Rejected (UncPath) | ✅ |
| 7 | `//server/share/file` | Rejected (UncPath) | ✅ |
| 8 | `CON.txt` | Rejected (ReservedDeviceName) | ✅ |
| 9 | `subdir/CON` | Rejected (ReservedDeviceName) | ✅ |
| 10 | `file.` | Rejected (TrailingDotSpace) | ✅ |
| 11 | `file ` | Rejected (TrailingDotSpace) | ✅ |
| 12 | `dir.\sub` | Rejected (TrailingDotSpace) | ✅ |
| 13 | `subdir/../` (trailing slash) | Allowed (normalized to root) | ✅ |
| 14 | `subdir/link/escape` (symlink to outside) | Rejected (SymlinkEscape) | ✅ |
| 15 | `subdir/junction/escape` (junction to outside) | Rejected (SymlinkEscape) | ✅ |
| 16 | `D:\secret` (different drive) | Rejected (DifferentDrive) | ✅ |

All 16 payloads correctly rejected or safely contained.

## Verification Commands

```bash
# All tests pass
cargo test -p af-runtime

# No shell spawning
rg 'Command::new\("cmd"|Command::new\("powershell"|Command::new\("sh"|Command::new\("bash' bin/af-runtime
# → 0 results

# No unwrap/expect in non-test code
rg "unwrap\(\)|expect\(" bin/af-runtime/src
# → only in #[cfg(test)] modules and static Lazy initializers
```

## Configuration Security

- Pairing token read from `AF_PAIR_TOKEN` env (priority over CLI flag) to avoid process list leakage
- Credentials stored at `%APPDATA%\af-runtime\credentials.json` with user-only ACL
- Token stored as SHA-256 hash (`core-auth::hash_token_sha256`); never plaintext
- Heartbeat/claim uses constant-time token comparison (`subtle::ConstantTimeEq`)
- Backoff with jitter prevents thundering herd on server recovery

## Tool Allowlist (Default)

```rust
const DEFAULT_ALLOWLIST: &[&str] = &["cargo", "git", "npm", "npx", "node", "rustfmt"];
```

Configurable via `tools.exec_allowlist` in daemon config. No shell expansion; arguments passed literally.

## Denylist (fs_write)

Paths matching these patterns are rejected:
- `.git/`
- `.env`, `.env.*`
- `.cargo/config.toml`
- `.githooks/`

## Approval Gates

| ToolKind | Requires Approval | Exception |
|----------|-------------------|-----------|
| FsWrite | Yes | — |
| Exec | Yes | Read-only git (`status`, `diff`, `log`), cargo check/test/clippy/fmt --check |
| WorktreeRemove | Yes | — |
| McpCall | Yes | — |
| FsRead, FsList, Git (read-only), Verify | No | — |

Approval state managed by server via `agentflow_approvals` table; daemon never executes unapproved commands.

## Reaper Safety

- Lease duration: configurable (default 30s)
- `reap_expired` resets `status=pending`, clears `claimed_by`, increments `attempts`
- When `attempts >= max_attempts`: marks `status=failed` with `code="MAX_ATTEMPTS_EXCEEDED"`
- Idempotency key prevents duplicate execution on retries