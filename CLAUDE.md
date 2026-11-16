# DevNexus Backend — Universal Agent Instructions (Claude Code / Codex / Gemini / Kilo / Cursor)

Read and strictly follow [`AGENTS.md`](./AGENTS.md) and [`../AGENTS.md`](../AGENTS.md).

## Mandatory Default Workflow (Even When No Skill Is Named in Prompt)
1. **Plan First (`superpowers:writing-plans` + `anti-overengineering`):**
   - Never write production code before inspecting callers/schemas and formulating a step-by-step plan.
   - Follow the **Ponytail 7-Rung Ladder** (`.agents/skills/anti-overengineering/SKILL.md`): reuse existing services/schemas, use standard library or installed packages (`requirements.txt`), and do not add unapproved dependencies.
2. **Test-First / Reproduce First (`superpowers:test-driven-development` + `superpowers:systematic-debugging` + `build-error-resolver`):**
   - Reproduce bugs with a failing `pytest` test before applying a minimal surgical fix.
   - Write/update `pytest` tests for new routes, services, schemas, and auth boundaries.
3. **Verification Loop (`verification-loop`):**
   - Run `python -m pytest -q -p no:cacheprovider tests` and audit `git diff` for secrets, missing Alembic migrations, or unintended edits before completing the task.
4. **Continuous Learning (`continuous-learning`):**
   - Record non-trivial bug root causes and user corrections into `.agents/skills/<skill>/SKILL.md`.

## Available Universal Skills (`.agents/skills/`)
- `superpowers`: Structured lifecycle (`brainstorming`, `writing-plans`, `test-driven-development`, `subagent-driven-development`, `systematic-debugging`, `requesting-code-review`, `verification-before-completion`, `finishing-a-development-branch`).
- `verification-loop`: 6-phase quality gate before completion.
- `anti-overengineering`: Ponytail 7-rung YAGNI & simplicity guardrail.
- `build-error-resolver`: Minimal-diff resolution for startup, import, Alembic, and `pytest` errors.
- `continuous-learning`: Persist lessons learned and project instincts.
- `token-optimization`: Focused search-first context management.
- `fastapi-backend`: FastAPI route, service, and Pydantic schema patterns.
- `sqlalchemy-database`: SQLAlchemy ORM & Alembic migration rules.
- `security-auth`: CORS, headers, unified auth (`/api/auth/login`), rate limits, and secret safety.
- `security-testing`: Semgrep SAST, Schemathesis API fuzzing, and auth boundary tests.
- `code-review`: Severity-ordered diff and architecture review.
