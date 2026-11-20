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
