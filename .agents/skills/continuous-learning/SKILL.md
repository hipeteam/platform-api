---
name: continuous-learning
description: "ECC Instincts & Self-Improvement loop: capture root causes of non-trivial bugs, user corrections, and project gotchas into persistent project rules."
---

# Continuous Learning & Instincts (ECC Self-Improvement)

## Purpose
Prevent any coding agent (Antigravity, Claude Code, Codex, Kilo Code, Cursor) from repeating the same mistake twice across sessions by turning debugging breakthroughs and user corrections into concise, permanent project instincts.

## When To Trigger
- After resolving a non-trivial bug that took multiple attempts or had a subtle root cause.
- Whenever the user corrects an assumption, architectural choice, or workflow mistake.
- When discovering an undocumented repository invariant (e.g., SQLite vs PostgreSQL quirk, auth session behavior, route contract).

## The Instinct Capture Workflow
1. **Identify the Lesson:** Distill the failure into a 1–2 sentence rule:
   - *Symptom / Mistake:* What went wrong?
   - *Root Cause:* Why did it happen?
   - *Preventive Instinct:* What exact rule prevents this in the future?
2. **Persist in Project Memory:**
   - If it is a domain-specific rule (e.g., FastAPI, SQLAlchemy, Frontend UI, Phaser 3), append it under `## Review invariants` or `## Concise Rules` in the corresponding `.agents/skills/<skill-name>/SKILL.md`.
   - If it is a repository-wide rule, add it to `AGENTS.md` (or `docs/INSTINCTS.md`).
3. **Keep Instincts Atomic & Token-Lean:**
   - Never dump raw chat logs or verbose essays into skill files.
   - Write actionable bullet points (max 2–3 lines per instinct) so all agents load them with minimal token overhead.
