---
name: token-optimization
description: "Keep investigation focused when tasks are large, vague, or review-heavy to save context window tokens."
---

# Token Optimization

## Name
token-optimization

## Description
Keep investigation focused when tasks are large, vague, or review-heavy.

## When To Use
- Starting broad debugging, reviews, or refactors.
- The likely context spans multiple routes, services, schemas, or UI features.
- The task may tempt loading every skill or opening generated folders.

## Concise Rules
- Search before opening files; use `rg` / `grep` for symbols, routes, models, and settings.
- Open only files directly relevant to the current question.
- Do not load all skills; choose the smallest applicable skill set.
- Prefer changed-file analysis before broad architecture review.
- Avoid generated/heavy paths: `venv/`, `node_modules/`, `dist/`, `__pycache__/`, `.pytest_cache/`, `*.pyc`, `playwright-report/`, `test-results/`, local `.db` files.
- Summarize findings before broad edits.
- Expand scope only when a specific dependency or call path requires it.

## Validation Checklist
- The task scope is stated before editing.
- Relevant files are identified by search or changed-file list.
- Generated/cache folders were not read as source.
- The final answer mentions any intentionally skipped broad scans.
