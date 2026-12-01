---
name: anti-overengineering
description: "Ponytail 'Ladder of Laziness' & YAGNI guardrails: prevent code bloat, unnecessary abstractions, and unapproved dependencies across all coding agents."
---

# Anti-Overengineering (Ponytail Ladder of Laziness)

## Purpose
Enforce the core philosophy of `DietrichGebert/ponytail` (*"The best code is the code you never wrote"*) across all coding agents. Prevent speculative abstractions, wrapper bloat, and unapproved package installations while strictly preserving security, validation, error handling, and accessibility.

## The 7-Rung "Ladder of Laziness" (Mandatory Pre-Code Check)

Before writing any new function, class, component, or file, walk down these 7 rungs in order and stop at the earliest rung that solves the problem:

1. **Rung 1 — Does this even need to exist? (YAGNI)**
   - Did the user explicitly ask for this, or are you inventing "nice-to-have" extra features, extra config flags, or speculative future extensibility? If unrequested, **do not build it**.
2. **Rung 2 — Is it already in this codebase?**
   - Search existing `app/services/`, `app/utils/`, `src/components/`, `src/lib/`, and `src/services/api.ts` first. Reuse existing helpers, schemas, and components instead of creating duplicates.
3. **Rung 3 — Does the language standard library do it?**
   - Use built-in Python (`datetime`, `pathlib`, `collections`, `hashlib`, `hmac`, `urllib`) or modern JS/TS (`Intl`, `URLSearchParams`, `AbortController`, `structuredClone`, `crypto.randomUUID()`) instead of custom utilities.
4. **Rung 4 — Is there a native platform / browser / database feature?**
   - Prefer native HTML5 attributes, CSS properties (`prefers-reduced-motion`, CSS grid/flex), and native SQL/SQLAlchemy constraints over complex JS/Python workarounds.
5. **Rung 5 — Does an already-installed dependency handle it?**
   - Use what is already in `requirements.txt` (FastAPI, Pydantic, SQLAlchemy) or `package.json` (React 18, MUI v5, TanStack Query, Axios, Phaser 3, Three.js, Motion). **Never install a new dependency without explicit user approval.**
6. **Rung 6 — Can it be done inline or in a few clear lines?**
   - Do not create a single-use helper file, abstract base class, or factory pattern for logic that is only used once. Three similar lines of code are better than a premature abstraction.
7. **Rung 7 — Write the bare minimum that works cleanly.**
   - Write direct, readable, well-typed code that satisfies the requirement and passes tests.

## Non-Negotiable Safety Floor (Never Cut These)
Being "lazy" about code volume **never** means skipping:
- Input validation and Pydantic/TypeScript type safety
- Proper error handling and user-safe error messages
- Authentication, authorization, and rate-limit checks
- Accessibility (`aria-*`, keyboard navigation, contrast, `prefers-reduced-motion`)
- Deterministic tests for the changed behavior
