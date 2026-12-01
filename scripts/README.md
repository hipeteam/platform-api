# Project Scripts

Reusable CLI utility scripts for maintenance, analysis, and automation.

## Available Scripts

### `analyze-heavy-files.mjs`
Scans the repository (excluding `node_modules`, `.git`, `.next`, `dist`, `build`, `target`, `target-msvc`, etc.) to report total source size, heavy files grouped by extension, and the largest files.

```bash
# Default (>= 100 KB, top 20)
node scripts/analyze-heavy-files.mjs

# Custom threshold and limit
node scripts/analyze-heavy-files.mjs --min-kb=500 --top=30
```

### `af-runtime-smoke.mjs`
Runs a local end-to-end AgentFlow tool approval check. It builds `platform-api` and
`af-runtime`, starts a disposable PostgreSQL 16 Docker container bound to loopback,
and uses an in-process mock LLM (no external model/provider calls). It verifies
that a pending `fs_write` approval does not create a file or enqueue a runtime
command, then approves it and checks the exact file contents, successful run
status, and absence of pending/processing commands. The container and temporary
workspace/credentials are removed at exit. The runtime receives an explicit
temporary `--credentials-path`, keeping the smoke isolated from user profile data.

Prerequisites: Node.js, Cargo, and Docker with the `postgres:16-alpine` image
available.

```bash
node scripts/af-runtime-smoke.mjs
```

For the Phase 4 audit, run the command three times consecutively; every run
should print `SMOKE OK` and exit with code 0. The script does not read `.env` or
connect to a configured/production database.
