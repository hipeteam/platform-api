---
name: verification-loop
description: "ECC 6-phase automated quality gate: Build/Import check -> Type/Schema check -> Lint check -> Test suite -> Security/Secret diff audit -> Final PASS/FAIL report."
---

# Verification Loop (ECC Quality Gate — Backend)

## Purpose
Enforce a strict, repeatable 6-phase verification loop (inspired by `affaan-m/ecc` `verification-loop` and `superpowers:verification-before-completion`) before any task, bug fix, or feature is declared complete. Works identically across all coding agents (Antigravity/Gemini, Claude Code, Codex, Kilo Code, Cursor, OpenCode).

## When To Use
- Automatically at the end of every code change, bug fix, refactor, or migration.
- Before creating a commit, opening a PR, or reporting task completion to the user.

## The 6-Phase Verification Pipeline

### Phase 1: Syntax & Import / Startup Check
- Verify that modified Python modules compile and import cleanly without circular imports or syntax errors:
  ```bash
  python -c "import app.main"
  ```

### Phase 2: Schema & Migration Integrity Check
- Ensure Pydantic schemas (`app/schemas/`) match SQLAlchemy models (`app/models/`) and route `response_model` declarations.
- If any model changed, verify an Alembic migration exists under `alembic/versions/` and no `Base.metadata.create_all()` was added to production startup.

### Phase 3: Static Analysis / Lint (When Configured)
- Run `ruff check <changed_files>` or `mypy <changed_files>` if available in the active virtual environment (`venv`).

### Phase 4: Automated Test Suite Execution
- Run targeted tests for the changed module first, then the full backend test suite:
  ```bash
  python -m pytest -q -p no:cacheprovider tests
  ```
- Confirm 0 regressions introduced by the change.

### Phase 5: Security & Diff Audit (AgentShield Checklist)
- Inspect `git diff` on changed files:
  - [ ] No hardcoded secrets, API keys, tokens, `DATABASE_URL` credentials, or production URLs.
  - [ ] No debug print statements (`print(secret)`, `console.log`) left behind.
  - [ ] No unintended edits to unrelated files, `.db` files, or cache directories.
  - [ ] Auth and rate-limit decorators/dependencies remain intact on protected routes.

### Phase 6: Evidence-Based Verdict
- Output a concise verification summary with actual command results (`PASS` / `FAIL`) before concluding the response. Never claim a test passed without running it.
