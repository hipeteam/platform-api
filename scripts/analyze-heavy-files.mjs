#!/usr/bin/env node
/**
 * Analyze heavy files in the repository (excluding dependencies and build outputs).
 *
 * Usage:
 *   node scripts/analyze-heavy-files.mjs
 *   node scripts/analyze-heavy-files.mjs --min-kb=500 --top=30
 */

import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const IGNORE_DIRS = new Set([
  'node_modules',
  '.git',
  '.next',
  'dist',
  'build',
  'out',
  '.turbo',
  '.vercel',
  'coverage',
  'test-results',
  '.cache',
  'target',
  'target-msvc',
]);

const args = Object.fromEntries(
  process.argv.slice(2).map((arg) => {
    const [k, v] = arg.replace(/^--/, '').split('=');
    return [k, v ?? 'true'];
  })
);

const minKb = Number(args['min-kb'] ?? 100);
const topN = Number(args['top'] ?? 20);
const minBytes = minKb * 1024;

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 ** 3)).toFixed(2)} GB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 ** 2)).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(2)} KB`;
  return `${bytes} B`;
}

const allFiles = [];

function walk(dir) {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }

  for (const entry of entries) {
    if (entry.isDirectory()) {
      if (IGNORE_DIRS.has(entry.name)) continue;
      walk(path.join(dir, entry.name));
    } else if (entry.isFile()) {
      const fullPath = path.join(dir, entry.name);
      try {
        const stat = fs.statSync(fullPath);
        const relPath = path.relative(ROOT, fullPath).replace(/\\/g, '/');
        const ext = path.extname(entry.name).toLowerCase() || '(no-ext)';
        allFiles.push({ path: relPath, size: stat.size, ext });
      } catch {
        // skip unreadable files
      }
    }
  }
}

walk(ROOT);

const totalSourceBytes = allFiles.reduce((sum, f) => sum + f.size, 0);
const heavyFiles = allFiles.filter((f) => f.size >= minBytes).sort((a, b) => b.size - a.size);
const totalHeavyBytes = heavyFiles.reduce((sum, f) => sum + f.size, 0);

// Group heavy files by extension
const byExt = new Map();
for (const f of heavyFiles) {
  const cur = byExt.get(f.ext) ?? { count: 0, size: 0 };
  cur.count += 1;
  cur.size += f.size;
  byExt.set(f.ext, cur);
}

const extSummary = [...byExt.entries()].sort((a, b) => b[1].size - a[1].size);

console.log(`=== Source File Analysis (threshold >= ${minKb} KB) ===`);
console.log(`Total source files (excl. node_modules/build): ${allFiles.length} files (${formatBytes(totalSourceBytes)})`);
console.log(`Heavy files (>= ${minKb} KB): ${heavyFiles.length} files (${formatBytes(totalHeavyBytes)})`);
console.log('');

if (extSummary.length > 0) {
  console.log('--- Breakdown by Extension (Heavy Files) ---');
  for (const [ext, info] of extSummary) {
    console.log(`${ext.padEnd(12)} | ${String(info.count).padStart(4)} files | ${formatBytes(info.size)}`);
  }
  console.log('');
}

if (heavyFiles.length > 0) {
  console.log(`--- Top ${Math.min(topN, heavyFiles.length)} Largest Files ---`);
  for (const f of heavyFiles.slice(0, topN)) {
    console.log(`${formatBytes(f.size).padStart(10)} | ${f.path}`);
  }
}
