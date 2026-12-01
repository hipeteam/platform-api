---
trigger: always_on
---

# Reusable CLI Scripts Convention

1. **Check existing scripts first**: Before writing ad-hoc shell commands or one-off scripts for maintenance, analysis, asset processing, or build/deploy helpers, check the `scripts/` folder (and `scripts/README.md`) to see if a reusable script already exists and run it instead.
2. **Save recurring scripts**: Whenever you run a non-trivial or recurring CLI command/script (e.g., analyzing heavy files, uploading assets, optimizing models/images, cleaning build caches), save it as a clean, reusable script under `scripts/` (prefer Node.js `.mjs` for cross-platform compatibility) and document its usage in `scripts/README.md`.
