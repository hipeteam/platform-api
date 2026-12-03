# Nghiệm thu Local-First Agent Orchestrator — Kết quả UI/E2E

> Tài liệu này ghi **kết quả thật** của phần **UI/E2E** cho Task 9.1 (platform-web) và Task 9.2 (các kịch bản A1, A2, A8, A12) trong kế hoạch [`2026-12-01-local-first-agent-orchestrator.md`](./2026-12-01-local-first-agent-orchestrator.md).
> Các kịch bản cần backend/daemon sống (A3–A7, A9–A11) thuộc phạm vi Rust/smoke của agent backend, không nằm trong phần UI/E2E được ghi ở đây.

**Ngày chạy:** 2026-12-03
**Môi trường:** Windows (`win32`), PowerShell 5.1
**Commit:**
- `platform-api` HEAD: `d812573`
- `platform-web` HEAD: `afa1c97` (+ working tree: `templates.ts`, `templates.test.ts` chưa commit — bổ sung guard `validate_no_git_ops` cho A8)
**Playwright:** v1.60.0 (chromium 1223, sau khi chạy `npx playwright install chromium`)

---

## Task 9.1 — CI parity phần platform-web

### `npm run verify:ci` — **PASS**

| Bước | Lệnh | Kết quả |
|---|---|---|
| check:deps | `npm ci --dry-run --prefer-offline --ignore-scripts` | PASS (`up to date in 3s`) |
| typecheck | `tsc --noEmit` | PASS (0 lỗi) |
| lint | `eslint --cache "src/**/*.{ts,tsx}"` | PASS (0 warning) |
| test | `vitest run --run` | PASS — **30 file / 205 test** |
| build | `vite build` | PASS — `✓ built in 7.33s` (11778 modules) |

> Lưu ý build: cảnh báo chunk > 550 kB (`three-addons`, `ui-vendor`) là cảnh báo hiệu năng sẵn có, không phải lỗi.

### `npx playwright test` — **125 passed / 2 skipped / 5 failed** (4.4m)

Phân tích 5 test fail (không có test nào thuộc phạm vi orchestrator bị hỏng):

| Test fail | Số lần | Nguyên nhân | Kết luận |
|---|---|---|---|
| `auth-login.spec.ts:135` "save sync is unavailable" (chromium + mobile-320) | 2 | Không tìm thấy toast `getByRole('status')` "Backend unavailable" | **Pre-existing** — đã xác minh fail cả trên HEAD sạch `afa1c97` (stash thay đổi template rồi chạy lại). Ngoài phạm vi Task 9. |
| `auth-login.spec.ts:158` "cloud save returns 401" (chromium + mobile-320) | 2 | Không tìm thấy toast `getByRole('status')` "Cloud save token rejected" | **Pre-existing** — như trên. Ngoài phạm vi Task 9. |
| `agentflow-admin.spec.ts:331` "all agentflow sub-pages" (chromium) | 1 | Flaky | **PASS khi chạy lại** riêng lẻ (`1 passed`). |

- 2 test `skipped` là skip có chủ đích trong suite (không phải fail).
- Các spec liên quan orchestrator đều **PASS**: `agentflow-runtimes.spec.ts` 6/6 (chromium + mobile-320).

> Kết luận Task 9.1 (platform-web): `verify:ci` PASS toàn bộ; `playwright test` không có hồi quy do Task 9 — 4 fail còn lại là lỗi toast auth **có sẵn từ trước** trên nhánh, 1 fail là flaky đã pass khi retry.

---

## Task 9.2 — Kịch bản nghiệm thu (phần UI/E2E)

| # | Kịch bản | Kết quả UI/E2E (thật) | Trạng thái |
|---|---|---|---|
| A1 | Pair daemon → `online` ≤30s; tắt daemon → `offline` ≤60s | `agentflow-runtimes.spec.ts` PASS 6/6: trang Runtimes hiển thị trạng thái **Online** theo `last_heartbeat`, danh sách tool khả dụng (`fs_read`), và **pairing token hiển thị 1 lần** rồi đóng được. Phần timing online/offline thực tế do daemon/DB điều khiển (ngoài UI mock). | UI **PASS** (backend timing: phối hợp agent backend) |
| A2 | Agent có tools tạo file trong worktree qua approval; từ chối approval → file không tồn tại | `agentflow-runtimes.spec.ts` "worktree actions render at 320px and verify can be queued" PASS (chromium + mobile-320): nút **Verify** enqueue action và hiển thị `Action: succeeded`; nút Build review bundle / Open in IDE có mặt. Luồng approval→file thực tế chạy bởi `scripts/af-runtime-smoke.mjs` + Rust tests (agent backend). | UI **PASS** (approval→file: phối hợp backend) |
| A8 | Template Implement→Verify→Review: code trong IDE → Verify → bundle → model review → human approve; **không** tự push/merge | `templates.test.ts` PASS 5/5: DAG đúng thứ tự `create_worktree → handoff_or_auto_impl → verify → validate_no_git_ops → review_bundle → model_review → human_approval → merge_ready`; **không** tồn tại step `git_push`/`git_merge` và không step nào có `tool`/`command`; guard `validate_no_git_ops` chặn `git push`/`git merge`/`git rebase`; `model_review` chỉ phụ thuộc `verify` + `review_bundle`. | **PASS** |
| A12 | Provider AgentFlow cũ (không phải ai-hub) vẫn chạy như trước (tương thích ngược) | `schemas.test.ts` PASS: `accepts type "ai-hub"` (không cần config) và `validates config schema JSON for non-ai-hub types` (`gemini`) — provider legacy vẫn được validate như cũ. Tương thích ngược ở Rust (`llm_client::resolve_target`) thuộc test backend. | UI/schema **PASS** (runtime: phối hợp backend) |

### Bằng chứng lệnh (chạy thật)

```
# A1 + A2 (UI)
npx playwright test tests/playwright/agentflow-runtimes.spec.ts
  → 6 passed (19.3s)   [chromium + mobile-320]

# A8 + A12 (schema/template)
npx vitest run src/features/agentflow/templates.test.ts src/features/agentflow/schemas.test.ts
  → Test Files 2 passed (2) / Tests 16 passed (16)
```

---

## Ghi chú & tồn đọng

1. **Thay đổi chưa commit ở `platform-web`:** `templates.ts` + `templates.test.ts` thêm bước `validate_no_git_ops` (deterministic guard chống `git push|merge|rebase`) — trực tiếp củng cố A8. Cần commit trước khi chốt Phase 9.
2. **Lỗi auth pre-existing:** 4 test `auth-login` (save sync 502 / cloud save 401) fail trên cả HEAD sạch — nên mở issue riêng, ngoài phạm vi orchestrator.
3. **Phần backend của A1/A2/A8/A12** (daemon online/offline timing, approval→file, legacy provider runtime) được xác minh bởi Rust tests + `scripts/af-runtime-smoke.mjs` của agent backend; tài liệu này chỉ ghi phần UI/E2E theo yêu cầu.
4. **Toàn bộ `npx playwright test`** không có hồi quy mới do Task 9; các fail còn lại đã được phân loại ở trên.