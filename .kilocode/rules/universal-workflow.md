# Universal Workflow & Cross-Agent Skill Rules (Kilo Code / Cline / Roo Code / All Agents)

Always follow the repository [`AGENTS.md`](../../AGENTS.md), [`platform-api/AGENTS.md`](../../platform-api/AGENTS.md), and [`platform-web/AGENTS.md`](../../platform-web/AGENTS.md).

## Mandatory Default Lifecycle (Always-On)

Even when the user prompt does **not** mention a specific skill name, you **MUST** execute every non-trivial task using this lifecycle:

1. **Plan & Anti-Overengineering First (`superpowers:brainstorming` + `superpowers:writing-plans` + `anti-overengineering`):**
   - Do not write production code immediately.
   - Check the Ponytail 7-Rung Ladder (`anti-overengineering/SKILL.md`): confirm YAGNI, reuse existing codebase modules, use standard library / native features / existing packages, and never add unapproved dependencies.
   - Formulate a clear, step-by-step implementation plan before editing files.
2. **Test-First / Root-Cause Debugging (`superpowers:test-driven-development` + `superpowers:systematic-debugging` + `build-error-resolver`):**
   - Reproduce bugs and verify root causes before fixing with minimal surgical diffs.
   - Add or update deterministic tests (`pytest` for backend, `vitest`/`playwright` for frontend).
3. **Automated Verification Loop (`verification-loop`):**
   - Backend (`platform-api/`): `python -m pytest -q -p no:cacheprovider tests`
   - Frontend (`platform-web/`): `npm run typecheck`, `npm run lint`, `npm test -- --run`, `npm run build`
   - Audit `git diff` for secrets, regressions, or unintended edits and report actual `PASS`/`FAIL` results.
4. **Continuous Learning (`continuous-learning`):**
   - Record non-trivial root causes and user corrections in `.agents/skills/<skill>/SKILL.md`.
