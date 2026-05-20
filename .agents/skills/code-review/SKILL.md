# Code Review

## Name
code-review

## Description
Review backend changes for correctness, architecture, security, and project rules.

## When To Use
- The user asks for review, audit, risk check, or pre-merge validation.
- Backend files changed under `app/`, `alembic/`, `scripts/`, or config files.

## Concise Rules
- Review changed files first with `git diff` or focused file reads.
- Validate against `backend/AGENTS.md`, relevant backend skills, and existing source patterns.
- Load only relevant `.rules/*` files if a `.rules/` directory exists.
- Avoid full repo scans unless changed-file analysis leaves a concrete gap.
- Report risky refactors, architecture violations, security issues, and forbidden patterns.
- Do not rewrite unrelated files during review.
- Check for leaked secrets, unsafe CORS, full connection-string logging, and API contract breaks.
- Flag production startup schema creation and integration code missing settings or dependencies.

## Validation Checklist
- Findings are ordered by severity with file/line references.
- Route, service, schema, and model boundaries remain consistent.
- DB changes include migration impact.
- Frontend compatibility is considered for API response changes.
- Test or verification gaps are called out without inventing commands.
