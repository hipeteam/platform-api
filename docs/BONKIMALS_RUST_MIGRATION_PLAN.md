# Kế Hoạch Chuyển Đổi **Bonkimals** & Toàn Bộ Hệ Thống Sang **Pure Rust** (`platform-api` — Bỏ Hẳn Python, Không Hybrid)

> **Thương hiệu chính thức của game:** **Bonkimals** (nâng cấp từ tên cũ *Happy Club*).
> **Mục tiêu cốt lõi (Zero Python / Pure Rust):**
> - **Loại bỏ hoàn toàn Python (`FastAPI`) và KHÔNG dùng giải pháp lai (`PyO3` / `maturin`):** Mọi Game Engine và mọi Platform Service đều viết **100% bằng Rust thuần (`axum` + `tokio` + `sqlx` + `rapier3d`)**, đóng gói thành **1 binary duy nhất (`bin/platform-api`)** chạy trên Render Free (~30–50 MB RAM).
> - **Giữ nguyên `platform-web` (Vite + React 18 + Three.js + Daylight theme):** Giữ nguyên giao diện, Diorama 3D (`BonkimalsDiorama3D.tsx`), `Plushie3DRig` và API/WebSocket contract; trình duyệt dùng `bm-sim-wasm` (biên dịch từ cùng crate `games/bonkimals/bm-sim`) để chạy Client-Side Prediction.

---

## 0. Quy Tắc Thực Thi & Nghiệm Thu Bắt Buộc (Strict Execution Contract)

Mọi Coding Agent khi thực hiện bất kỳ Phase nào trong tài liệu này **BẮT BUỘC** tuân thủ 5 nguyên tắc sau — nếu vi phạm dù chỉ 1 điều thì Phase đó bị tính là **CHƯA HOÀN TẤT**:

1. **Làm cuốn chiếu từng Phase (Sequential Gate):** Chỉ được phép làm **1 Phase tại một thời điểm**. Không chuyển sang Phase `N+1` khi **Gate N** chưa pass 100%.
2. **Không chấp nhận Stub / Placeholder:** Không được để lại `todo!()`, `unimplemented!()`, `let _ = _pid;`, hay trả về `None` giả lập cho các tính năng thuộc phạm vi của Phase hiện tại.
3. **Không chấp nhận `0 tests`:** Mọi crate được tạo mới hoặc chỉnh sửa trong Phase đều phải có **ít nhất 1 unit/integration test thực chất** chạy và pass. Kết quả `0 passed; 0 failed` KHÔNG được tính là đạt Gate.
4. **Zero-Warning Policy:** Mọi Phase đụng vào Rust đều phải pass:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
5. **Báo cáo bằng bằng chứng thực tế:** Chỉ được đánh dấu `[x]` khi đã chạy trực tiếp lệnh Gate sau lần sửa code cuối cùng và quan sát output pass hoàn toàn.

---

## 1. Kiến Trúc Pure Rust & Cấu Trúc Source Code Chuẩn Production

```text
c:/laragon/www/
├── platform-api/                        # ROOT CARGO WORKSPACE (100% Pure Rust Target)
│   ├── Cargo.toml                           # [workspace] quản lý toàn bộ bin/*, crates/*, games/*
│   ├── Cargo.lock
│   ├── Dockerfile.rust                      # Multi-stage Rust build -> debian:bookworm-slim (~30 MB image)
│   ├── render.yaml                          # Chạy trực tiếp `/app/platform-api` (0 Python)
│   ├── .github/workflows/rust-ci.yml        # Pipeline duy nhất: fmt, clippy, test, wasm-pack, docker
│   ├── migrations/                          # SQLx migrations (`0001..0009`, thay thế `alembic/`)
│   │
│   ├── bin/
│   │   └── platform-api/                 # ENTRYPOINT DUY NHẤT (Axum + Tokio)
│   │       ├── Cargo.toml
│   │       └── src/main.rs
│   │
│   ├── crates/                              # CORE PLATFORM & BUSINESS SERVICES (Pure Rust)
│   │   ├── core-common/                     # Env Config, Error Envelope, UTC DateTime, Tracing
│   │   ├── core-db/                         # SQLx Postgres pool (`statement_cache_capacity(0)`), repositories
│   │   ├── core-auth/                       # Unified Auth (/api/auth/*, /api/anima/*), JWT, Ticket Nonce
│   │   ├── svc-ai-hub/                      # AI Hub & Universal OpenAI Gateway (/api/ai-hub/*, /v1/*)
│   │   ├── svc-agentflow/                   # AgentFlow Orchestrator (/api/admin/agentflow/*, DAG, WS)
│   │   ├── svc-love-lab/                    # Love Lab Studio (/api/love-lab/*)
│   │   └── svc-versions/                    # Quản lý phiên bản (/api/versions/*)
│   │
│   ├── games/                               # NATIVE RUST GAME ENGINES & REALTIME SERVERS
│   │   ├── bonkimals/                       # Game 1: Bonkimals
│   │   │   ├── bm-protocol/                 # Structs/Enums mạng & snapshot + `ts-rs` xuất TS sang FE
│   │   │   ├── bm-sim/                      # Lõi vật lý Rapier3D (`enhanced-determinism`, native + wasm)
│   │   │   ├── bm-realtime/                 # Axum Router + WS RoomManager + 60Hz/20Hz MatchLoop
│   │   │   └── maps/                        # JSON config map Đấu Trường dùng chung Rust & Three.js
│   │   ├── anima-arena/                     # Game 2: Anima Arena / Battle Pets (`/api/battle-pets/*`)
│   │   ├── slither-arena/                   # Game 3: Slither Arena (`/api/slither/*`)
│   │   └── pet-world/                       # Game 4: Pet World (`/api/pet-world/*`)
│   │
│   ├── docs/BONKIMALS_RUST_MIGRATION_PLAN.md
│   └── app/ (Legacy Python)                 # Giữ tạm để đối chiếu parity -> XÓA HẲN ở Phase 10
│
└── platform-web/                       # Repo Frontend (Vite + React 18 + Three.js + Daylight theme)
    └── src/features/bonkimals/              # Feature folder thống nhất cho Bonkimals
        ├── api/, components/, pages/, three/, wasm/, transport/, maps/
```

### 1.2 Ràng Buộc Hạ Tầng Deploy Thực Tế (`Render Free` + `Vercel Free` + `Supabase Free`)

| Nền tảng | Giới hạn thực tế | Yêu cầu kỹ thuật bắt buộc trong Code & CI/CD |
| :--- | :--- | :--- |
| **Render Free** (`platform-api`) | - RAM **512 MB**, CPU chia sẻ.<br>- Ngủ sau 15 phút idle; disk ephemeral.<br>- Outbound ưu tiên **IPv4**. | 1. **Cấm compile Rust trực tiếp trên Render** (OOM Kill 512 MB). Build Docker image trước trên **GitHub Actions** (`ghcr.io`) rồi trigger Render Deploy Hook.<br>2. Chạy **1 binary Rust duy nhất** (`bin/platform-api`, runtime ~30–50 MB RAM) + `/api/health`, `/api/ready`.<br>3. FE tự nhận diện mất phòng khi server restart và thông báo rõ ràng. |
| **Vercel Free** (`platform-web`) | - Static SPA (`vite build`), không hỗ trợ WebSocket proxy qua `rewrites`.<br>- Cần MIME `application/wasm` cho file `.wasm`. | 1. **WebSocket kết nối thẳng tới Render:** `VITE_API_URL` và `VITE_WS_HOST` trỏ trực tiếp tới `https://<app>.onrender.com` / `wss://<app>.onrender.com`.<br>2. Backend mở **CORS** cho `https://*.vercel.app` (và custom domain) + `allow_credentials`.<br>3. `bm-sim-wasm` được Vite bundle chuẩn, `vercel.json` giữ SPA fallback và header `Content-Type: application/wasm`. |
| **Supabase Free** (PostgreSQL) | - Direct DB (`:5432`) mặc định dùng **IPv6** (Render Free lỗi kết nối).<br>- **Supavisor Transaction Pooler (`:6543`)** không hỗ trợ prepared statements qua các transaction.<br>- Giới hạn connection (~15–60) & 500 MB storage. | 1. Dùng **Supabase Pooler URL (IPv4)** (`*.pooler.supabase.com`).<br>2. Trong `crates/core-db`, cấu hình **`statement_cache_capacity(0)`** trên `PgConnectOptions` để chạy an toàn với Transaction Pooler (`:6543`).<br>3. Giới hạn `max_connections` nhỏ (`5–8`) và `acquire_timeout(10s)`. |

---

## 2. Lộ Trình Chi Tiết & Gate Kiểm Chứng Từng Phase

### Phase 0 — Chuẩn Hóa Root Cargo Workspace, Toolchain WASM & CI/CD (2–3 ngày)
- **Checklist bắt buộc:**
  - [x] Di chuyển toàn bộ mã nguồn từ `bonkimals/` cũ sang `games/bonkimals/{bm-protocol,bm-sim,bm-realtime,maps}` và tài liệu về `docs/BONKIMALS_RUST_MIGRATION_PLAN.md`; **xóa thư mục `bonkimals/` cũ ở root**.
  - [x] Tạo `bin/platform-api/` và `crates/core-common/`; cấu hình `Cargo.toml` tại root sạch `unused_workspace_dependencies`.
  - [x] Sửa toàn bộ cảnh báo Clippy ở tất cả crates (`cargo clippy --workspace --all-targets -- -D warnings` pass, 0 warnings).
  - [x] Cài `wasm32-unknown-unknown` target + `wasm-pack`; xuất gói `bm-sim-wasm` sang `platform-web`.
  - [x] Sửa `#[ts(export_to = ...)]` trong `bm-protocol` xuất trực tiếp `protocol.generated.ts` sang `platform-web`.
  - [ ] Hoàn thiện `.github/workflows/rust-ci.yml` và `Dockerfile.rust`: tích hợp `wasm-pack`, build Docker image `platform-api` (< 40 MB) đẩy lên GHCR và trigger Render Deploy Hook (tránh OOM 512 MB trên Render Free).
  - [x] Kiểm tra `platform-web/vercel.json`: đảm bảo có SPA fallback rewrite và header `Content-Type: application/wasm` cho file `.wasm`.
- **Gate 0:** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown && cargo build --release --bin platform-api`

---

### Phase 1 — Core Auth/Ticket + Bonkimals Core Loop (Axum WS + Rapier3D + FE Bridge) (1–1.5 tuần)
- **Checklist bắt buộc:**
  - [x] **`crates/core-db`:** Cấu hình `statement_cache_capacity(0)` và `max_connections` (`5–8`) cho **Supabase Supavisor `:6543`**.
  - [x] **`crates/core-auth` & `crates/core-db`:** Hỗ trợ `/api/auth/login`, `/api/auth/register`, `/api/auth/refresh`, `/api/auth/me`, `issue_ticket`, `verify_and_consume_ticket`.
  - [x] **`games/bonkimals/bm-realtime`:** CORS, `/api/health`, `/api/ready`, xác thực ticket WS, host migration `15s`, cleanup task.
  - [x] **`games/bonkimals/bm-sim`:** `serialize_world()` / `restore_world()` và determinism tests (`tests/determinism.rs` pass 13/13).
  - [x] **`platform-web`:** Xuất `bm-sim-wasm` vào `src/features/bonkimals/wasm/` (thay vì `happy-club/wasm/`), gắn WASM Client-Side Prediction vào `BonkimalsRoomPage.tsx`, nối WS `/api/bonkimals/ws/v2` qua `VITE_WS_HOST` thẳng tới Render.
- **Gate 1:** `cargo test --workspace` + `npm run typecheck && npm test -- --run && npm run build`

---

### Phase 2 — Bonkimals Feature 1: Đấu Trường `Plushie Knockout` & Maps JSON (1 tuần)
- **Checklist bắt buộc:**
  - [x] Không tường chặn 4 phía (`setup_arena()` không có `arena_walls`; rơi xuống `y < -10.0` chuyển sang `Eliminated`).
  - [x] `BMWorld` đọc cấu hình map JSON (`steaming_dimsum_table.json`, `floating_ducky_tub.json`).
  - [x] Tách fixed timestep `60Hz` / WebSocket broadcast `20Hz`.
  - [ ] Kiểm chứng 2 tab trình duyệt kết nối `platform-api`: húc đối thủ rơi khỏi mép sàn → tính thắng round, đồng bộ hazards (`steamer`, `moving_lid`, `tilt_platform`) trên `BonkimalsDiorama3D.tsx`.
- **Gate 2:** `cargo test -p bm-sim && cargo test -p bm-realtime` + test 2 tab chơi hết 1 round `Plushie Knockout`.

---

### Phase 3 — Bonkimals Feature 2: Ragdoll 6 Xương, PD Upright Controller, Grab/Throw, Mash & Ledge Grab (1.5–2 tuần)
- **Checklist bắt buộc:**
  - [x] Rig 6 rigid-body + joints (`ragdoll.rs`) + PD Upright Controller + xuất `rig_poses` 6 quaternion thật.
  - [x] Grab / Throw / Active Mash / Ledge Grab 4 pha + nối `UseSkill`, `Mash`, `Haunt` trong `bm-realtime`.
  - [ ] Bind `rig_poses` từ snapshot (sau `slerpQuat`) lên 6 xương của `Plushie3DRig` trên `BonkimalsDiorama3D.tsx`.
- **Gate 3:** `cargo test -p bm-sim --test determinism` + test 2 tab đánh choáng → ragdoll → tóm ném → giãy mash → bám mép leo lên.

---

### Phase 4 — Bonkimals Feature 3: `Ghost Toy (Haunt)` & 5 Ground Items Rigid-Body (1 tuần)
- **Checklist bắt buộc:**
  - [x] Ghost Toy (`Eliminated → Ghost`, `Haunt` thả `banana` cooldown `5s`) + 5 Ground Items rigid-body trong `bm-sim`.
  - [ ] Kiểm chứng 2 tab người bị loại bấm `[H]` ném chuối làm ngã người sống và `bomb`/`toy_hammer` tương tác ragdoll thật trên giao diện.
- **Gate 4:** `cargo test --workspace` + test 2 tab `GhostHaunt` & `GroundItems`.

---

### Phase 5 — Bonkimals Feature 4: `8 Plushie Skills` & `Chaos Cards` (1 tuần)
- **Checklist bắt buộc:**
  - [x] 8 Skill E (`bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`) + Chaos Cards (`ChaosDeck` với `ChaCha8Rng`, khôi phục thông số khi hết hạn).
  - [ ] Kiểm chứng VFX (`ParticleSystem.tsx`) & `<ChaosCardOverlay />` đồng bộ qua 2 tab.
- **Gate 5:** `cargo test --workspace` + test 2 tab đủ 8 skill và Chaos Cards.

---

### Phase 6 — Bonkimals Feature 5: Multi-Round Arena (Best-of-N), Podium 3D, DB Persistence & Rebrand `Bonkimals` (1 tuần)
- **Checklist bắt buộc:**
  - [x] Best-of-N / First-to-N Wins & Rematch trên Backend (`tests/match_flow.rs` pass 4/4, `tests/room_lifecycle.rs` pass 4/4).
  - [x] Sửa Vitest (`pool: 'forks'` — 66/66 files, 491/491 tests pass), `tsc --noEmit` (0 errors), `eslint` (0 errors), `vite build` pass.
  - [ ] Nâng cấp `ResultsPodium.tsx`, wire `PlushieMaterial.ts` & `AudioContextManager.ts`.
  - [ ] Dọn sạch thư mục thừa `src/features/happy-club/` cũ (chỉ giữ duy nhất `src/features/bonkimals/` và route `/bonkimals`).
  - [ ] Live 2-tab Playwright E2E không mock (`lobby → ready → start → arena match → podium → rematch`).
- **Gate 6:** `npm run typecheck && npm run lint && npm test -- --run && npm run build` + Playwright `bonkimals` pass 100%.

---

### Phase 6B — Fix Lỗi Rung Thú Khi Di Chuyển, Đồng Bộ Animation 3D & Blender GLB Pipeline (3–5 ngày)
**Mục tiêu:** Giải quyết dứt điểm 2 lỗi hiển thị thực tế trên `platform-web`: **(1) Thú bị rung/giật (jitter) khi di chuyển** và **(2) Các animation hành động chưa thể hiện lên giao diện 3D**.

#### 6B.1 Phân tích nguyên nhân & Phương án Fix Rung Thú (Anti-Jitter)
- [ ] **Chuẩn hóa trục tọa độ `x / y / z` (`snapshotToLiveFrame.ts`):**
  - *Nguyên nhân:* Rapier3D (`bm-sim`) dùng hệ tọa độ Y-up (`position = [x, y_up, z]`, `linear_velocity = [vx, vy_up, vz]`), nhưng `snapshotToLiveFrame.ts` đang map nhầm `y: p.position[1]` và `vy: p.linear_velocity[1]` vào `worldToScene(actor.x, actor.y)`.
  - *Cách sửa:* Map mặt phẳng ngang Three.js = `(position[0], position[2])`, độ cao = `position[1]`; vận tốc ngang = `(linear_velocity[0], linear_velocity[2])`, vận tốc nhảy = `linear_velocity[1]`.
- [ ] **Bật lại Snapshot Interpolation 20Hz (`BonkimalsRoomPage.tsx` & `useSnapshotInterpolation.ts`):**
  - *Nguyên nhân:* `useSnapshotInterpolation` (`pushSnapshot` / `getInterpolated`) chưa được nối vào vòng lặp render, làm nhân vật nhảy bậc thang mỗi `50ms` (20Hz) và bị `alpha = 1 - Math.exp(-18 * dt)` kéo giật cục.
  - *Cách sửa:* Khôi phục vòng `requestAnimationFrame` đọc `getInterpolated()` với `RENDER_DELAY_MS = 85–100ms`, thực hiện `lerp` vị trí và `slerpQuat` cho cả `rotation` lẫn 6 quaternion `rig_poses`; tránh double-damping trên `BonkimalsDiorama3D.tsx`.
- [ ] **Ổn định góc quay `yaw`, Camera & Client Prediction Reconciliation (`BonkimalsDiorama3D.tsx`):**
  - *Nguyên nhân:* `targetYaw` bị giật quanh ngưỡng `speed > 0.15` do micro-bounce của Rig 6 xương hoặc bị kéo về `p.yaw = 0` khi dừng; camera `lookAt` rung theo nhân vật; khi bật WASM prediction có thể bị giật nếu snap cứng theo server mỗi 50ms.
  - *Cách sửa:* Gửi `look_yaw` thật từ `bm-sim` (hoặc giữ `actor.yaw` cuối cùng khi `hypot(vx, vz) <= 0.35`, không reset về `0`); tách damping độc lập cho `camera.position` và `camera.lookAt`; với `isMe`, chỉ sửa sai số mượt trong `100ms` nếu lệch `0.08m–1.5m`, chỉ snap cứng khi lệch `> 1.5m`.

#### 6B.2 Đồng Bộ Đầy Đủ Animation Lên Giao Diện (`BonkimalsDiorama3D.tsx` & `PlushieAnimationController.ts`)
- [ ] **Map đủ 15 `BMPlayerState` từ Rust sang Animation & Expression:**
  - *Nguyên nhân:* `BonkimalsDiorama3D.tsx` đang ép tất cả 15 state của Rust thành 3 chữ `'stunned' | 'dash' | 'idle'`.
  - *Cách sửa:* Ánh xạ đầy đủ `idle`, `running`, `jumping`, `dashing`, `slapping`, `grabbing`, `throwing`, `tumbling`, `ragdoll`, `recovering`, `stunned`, `ledge_hanging`, `ledge_climbing`, `eliminated`, `ghost` + trigger `squashY` khi tiếp đất/bật nhảy.
- [ ] **Tách bạch `Physics Ragdoll` vs `Clip/Procedural Animation`:**
  - *Nguyên nhân:* `actor.controller.update(...)` và `actor.rig.update(...)` cùng chạy đè lên nhau mỗi frame, trong khi `actor.controller.applyRigPoses(p.rig_poses)` chưa được gọi.
  - *Cách sửa:* Khi `ragdoll` / `tumbling` / `ledge_hanging` / `ledge_climbing` và có `rig_poses` (đã `slerpQuat`), gọi `actor.controller.applyRigPoses(p.rig_poses)`; khi `idle` / `running` / `jumping` / `slapping` / `celebrating`, chạy `THREE.AnimationMixer` hoặc procedural controller (không gọi đè `actor.rig.update`).
- [ ] **VFX theo sự kiện mạng:** Kích hoạt `spawnHitSparks` khi `slap`/`bump`, dust trail khi `dashing`/`running`, `burstConfetti` khi `round_end`/`match_end`, hiệu ứng mờ cho `ghost`.

#### 6B.3 Tận Dụng **Blender Skills / MCP & `gltf-transform`** Cho Rig 6 Xương & GLB Animation Clips
- [ ] **Dựng & chuẩn hóa Armature 6 xương trong Blender (khớp 1:1 với `bm-sim` & `Plushie3DRig`):**
  - Bone hierarchy: `torso` (root) → `head`, `left_arm`, `right_arm`, `left_foot`, `right_foot`; hướng chuẩn `+Y` up, `+Z` forward, tâm gốc ở đáy chân (`y = 0`).
- [ ] **Bake bộ NLA Animation Clips chuẩn trong Blender (30fps):**
  - `idle`, `walk`, `run`, `jump`, `slap`, `grab`, `stunned`, `celebrate`, `skill`, `ledge_hang`, `ledge_climb`.
- [ ] **Tối ưu & Kiểm định tự động (`@gltf-transform/cli` + `gltf-validator`):**
  - Chạy `gltf-transform optimize` giữ mỗi file `public/models/plushies/*.glb` < 300 KB; chạy `gltf-validator` đạt 0 errors trước khi load qua `plushieGlbLoader.ts` + `THREE.AnimationMixer`.
- **Gate 6B:**
  ```bash
  npm run typecheck && npm run lint && npm test -- --run && npm run build
  # Nếu dùng Blender export .glb:
  npx gltf-validator public/models/plushies/*.glb
  ```
  - Nhân vật di chuyển mượt 60fps (**0 rung lắc**); đủ animation hành động thể hiện trên giao diện; toàn bộ `.glb` pass `gltf-validator`.

---

## 3. Chuyển Đổi Các Service & Game Còn Lại Sang Pure Rust (Xóa Sạch Python)

### Phase 7 — `crates/svc-ai-hub` & `crates/svc-versions` (1.5–2 tuần)
- [x] `crates/svc-ai-hub` (Universal OpenAI Connector, SSE, Fallback Chain, Circuit Breaker — 29 tests pass) & `crates/svc-versions` (4 tests pass) đã mount vào `bin/platform-api`.
- [ ] Kiểm chứng E2E parity (HTTP status, JSON fields, SSE streaming, fallback) cho AI Hub & Versions trên `platform-api`.
- **Gate 7:** `cargo test -p svc-ai-hub -p svc-versions` + E2E AI Hub & Versions pass trên `platform-api`.

### Phase 8 — `crates/svc-agentflow` (1.5–2 tuần)
- [x] DAG runner (`enum RunState` + `tokio::spawn` — 5 tests pass) & Admin/WS routes đã mount vào `bin/platform-api`.
- [ ] Chạy `agentflow-admin.spec.ts` pass 100% trên `platform-api`.
- **Gate 8:** `cargo test -p svc-agentflow` + `npx playwright test tests/playwright/agentflow-admin.spec.ts` pass 100%.

### Phase 9 — `crates/svc-love-lab` & Các Game Còn Lại (`games/anima-arena`, `games/slither-arena`, `games/pet-world`) (1.5–2 tuần)
- [x] `crates/svc-love-lab` (4 tests pass), `games/anima-arena` (10 tests pass), `games/slither-arena`, `games/pet-world` đã mount vào `bin/platform-api` và pass `cargo test --workspace`.
- [ ] *(Không port `Faction Survival Warfare` — chính thức loại bỏ theo định hướng).*
- [ ] Chạy Playwright/integration tests đối chiếu parity toàn bộ các tính năng trên `platform-api`.
- **Gate 9:** `cargo test -p svc-love-lab -p anima-arena -p slither-arena -p pet-world` + Playwright/API parity tests pass.

### Phase 10 — Zero-Python Cutover & Dọn Sạch Repo (3–5 ngày)
- [x] Tạo bộ migration SQLx `migrations/0001` → `0009`.
- [ ] Kiểm chứng `sqlx migrate run` trên Supabase PostgreSQL sạch.
- [ ] Cập nhật `Dockerfile` (thay bằng `Dockerfile.rust`) và `render.yaml` (`env: docker`, `dockerfilePath: ./Dockerfile.rust`, chạy `/app/platform-api`, `healthCheckPath: /api/ready`), kiểm chứng `GET /api/ready` trả `200 OK` và RAM < 60 MB trên Render Free.
- [ ] **Xóa sạch toàn bộ file Python:** `app/`, `alembic/`, `tests/`, `scripts/`, `main.py`, `run.py`, `migrate.py`, `requirements*.txt`, `pyproject.toml`, `pytest.ini`, `alembic.ini`.
- **Gate 10:**
  ```bash
  cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --release --bin platform-api
  # Xác nhận không còn file .py nào trong repo
  ```

---

## 4. Backlog Mở Rộng Cho Bonkimals (Sau Khi Đấu Trường Hoàn Thiện)

1. **`Color Rush`** (+ 2 map `gummy_spring_box.json`, `tet_candy_tray.json` & ký hiệu color-blind-safe).
2. **`Gummy Candy Rush`** (+ 2 map `boba_milk_tea_factory.json`, `toy_train_station.json`).
3. **`Party Cup`** (giải đấu xoay vòng cả 3 mode qua `PartyCupManager.tsx`).

---

## 5. Tổng Kết Thứ Tự Ưu Tiên & Thời Gian Dự Kiến

| Thứ tự | Phase | Hạng mục (Pure Rust Crates & Frontend) | Trạng thái |
| :---: | :--- | :--- | :---: |
| 1 | **Phase 0** | Chuẩn hóa Root Workspace (`bin/`, `crates/`, `games/bonkimals/`) + WASM + CI | Gần xong (còn CI/GHCR) |
| 2 | **Phase 1** | `core-auth` + `core-db` + `bonkimals` Core Loop (Axum WS + Rapier3D + FE WASM) | BE xong / FE chờ gắn WASM |
| 3 | **Phase 2** | **Bonkimals Feature 1:** Đấu Trường `Plushie Knockout` (void thật) + Load Maps JSON | BE xong / Chờ E2E |
| 4 | **Phase 3** | **Bonkimals Feature 2:** Ragdoll 6 xương + PD Upright + Grab/Throw + Mash + Ledge Grab | BE xong / Chờ bind FE |
| 5 | **Phase 4** | **Bonkimals Feature 3:** Ghost Toy (`Haunt`) + 5 Ground Items rigid-body | BE xong / Chờ E2E |
| 6 | **Phase 5** | **Bonkimals Feature 4:** 8 Plushie Skills + Chaos Cards (có revert) | BE xong / Chờ E2E |
| 7 | **Phase 6** | **Bonkimals Feature 5:** Best-of-N Arena, Podium 3D, DB & Rebrand `Bonkimals` | BE & Vitest xong / Chờ E2E |
| 8 | **Phase 6B** | **Visual & Rig Polish:** Fix rung thú (Anti-Jitter), 15 Animation States & Blender GLB Pipeline | **Ưu tiên kế tiếp** |
| 9 | **Phase 7** | **Platform Rust:** `crates/svc-ai-hub` & `crates/svc-versions` | BE xong / Chờ E2E parity |
| 10 | **Phase 8** | **Platform Rust:** `crates/svc-agentflow` | BE xong / Chờ E2E parity |
| 11 | **Phase 9** | **Platform & Games Rust:** `crates/svc-love-lab` + `games/{anima-arena,slither-arena,pet-world}` | BE xong / Chờ E2E parity |
| 12 | **Phase 10** | **Zero-Python Cutover:** `sqlx migrate`, xóa sạch `app/` & toàn bộ Python | Chờ cutover |


---
---

# PHỤ LỤC v2 (2026-11-18) — Gap Analysis vs **Party Animals** & Kế Hoạch Đạt ≥ 90% Visual/Animation Parity

> Phụ lục này **bổ sung** (không thay thế) các Phase ở trên. Thứ tự đề xuất: hoàn tất **6B** → **6C (Rig/Physics nâng cấp)** → **6D (Art pipeline)** → **6E (Rendering)** → **6F (Game feel)** → song song **10B (Rust BE hardening)**.

## A. Bảng So Sánh Với Party Animals & Các Game Cùng Thể Loại

| Hạng mục | Party Animals (Recreate Games, Unity) | Gang Beasts / Human Fall Flat / Fall Guys | Bonkimals hiện tại | Khoảng cách |
| :--- | :--- | :--- | :--- | :---: |
| **Ragdoll** | Active ragdoll toàn thân ~15–18 body (pelvis, spine, chest, head, upper/lower arm, hand ×2, thigh/shin/foot ×2), joints có motor bám pose animation | Gang Beasts: wobbly active ragdoll; HFF: tay điều khiển độc lập | **6 body** (torso, head, 2 arm, 2 foot), không có khuỷu/gối/hông | 🔴 Lớn |
| **Animation drive** | Animation clip → *target pose* → joint motors (PD) đuổi theo; blend physics ↔ animation theo `muscle strength` (khi choáng = 0) | Fall Guys: animation + procedural squash/stretch + secondary | Procedural + clip chạy đè nhau, ragdoll chỉ khi state ragdoll | 🔴 Lớn |
| **Grab** | Tay bám **bất kỳ bộ phận/vật thể** bằng joint động tại điểm tiếp xúc; 2 tay độc lập (LMB/RMB) | HFF: 2 tay độc lập, leo trèo | Grab 1 điểm theo range 1.5m | 🟠 |
| **Đòn đánh** | Punch, headbutt, kick, dropkick, charged punch, throw, wake-up, swing vũ khí | Gang Beasts: punch/kick/headbutt/lift | Slap, dash, grab/throw, 8 skill E | 🟠 |
| **Stamina/Knockout** | Đòn tích "dizzy meter" → KO (ngủ) vài giây, đồng đội có thể kéo | – | Stamina + stunned + mash | 🟡 |
| **Vũ khí/Item** | Gậy, súng nước, bom, ván, bóng... gắn vào tay bằng joint | – | 5 ground items | 🟡 |
| **Nhân vật** | Thú bông chibi (đầu to ~40% chiều cao), lông fur (shell), mắt to, biểu cảm, skin + costume | Fall Guys: blob, 1 mesh + costume layers | 8 GLB procedural ~95 KB, không fur, mắt tĩnh | 🔴 Lớn |
| **Render** | PBR mềm, fur shader, SSS giả, bloom nhẹ, AO, soft shadows, color grading pastel | Fall Guys: toon-PBR, rim light | Three.js MeshStandard cơ bản | 🔴 |
| **Secondary motion** | Tai, đuôi, má, bụng lắc (spring/jiggle) | Fall Guys: squash & stretch mạnh | Chỉ `squashY` | 🟠 |
| **Biểu cảm / Emote** | Mắt/miệng đổi theo state (đau, choáng X_X, vui), emote wheel | Fall Guys emotes | Chưa có | 🟠 |
| **Camera** | Third-person follow / shared camera auto-framing, shake khi va chạm | Gang Beasts: shared cam | Follow cam đơn giản, đang rung | 🟡 |
| **Audio** | SFX bông "poof", giọng thú, nhạc theo map | – | Chưa wire `AudioContextManager` | 🟠 |
| **Netcode** | Server-auth + client prediction, ~8 người | – | Rapier server 60Hz/20Hz, WASM prediction chưa nối | 🟡 |
| **Map/Hazard** | Map tương tác mạnh (tàu, băng chuyền, sóng, cửa sập), mode nhóm | Fall Guys: obstacle race | 12 map JSON, 3 hazard | 🟡 |

**Kết luận:** Gameplay loop đã gần đúng thể loại; **khoảng cách lớn nhất nằm ở (1) độ phân giải ragdoll, (2) cơ chế animation-driven active ragdoll, (3) chất lượng model/fur/shader**. Không thể đạt 90% "look & feel" chỉ bằng 6 xương.

---

## B. Phase 6C — Nâng Cấp Rig & Active Ragdoll (Kiến trúc 2 tầng) (1.5–2 tuần)

**Quyết định kiến trúc (quan trọng cho Render Free 512 MB / CPU chia sẻ):**
- **Tầng gameplay (Server-authoritative, `bm-sim`):** tăng từ 6 → **10 body**: `pelvis, chest, head, upper_arm_l/r, forearm_l/r(+hand), thigh_l/r, shin_l/r(+foot)` → thực tế 11–13 body tùy gộp. Đây là thứ quyết định va chạm, grab, KO.
- **Tầng hiển thị (Client-only, cosmetic):** skeleton render **~25–30 bone** (thêm spine2, neck, hand, toe, ear ×2, tail ×2–3, cheek, belly) được **suy ra** từ pose server + IK + spring bones. Không gửi qua mạng.

Checklist:
- [ ] **`ragdoll.rs` v2:** `RigHandles` → `Vec<RigidBodyHandle>` + `enum BoneId` (thứ tự cố định, dùng chung `bm-protocol` → `ts-rs`). Giữ backward-compat 6 bone qua feature flag `rig_v1` cho đến khi FE chuyển xong.
- [ ] **Joint limits thật:** `SphericalJoint` cho vai/hông (cone limit + twist), `RevoluteJoint` cho khuỷu/gối (0°–140°), cổ (cone 45°). Mass phân bố chibi: head 25%, chest 25%, pelvis 20%, mỗi chi ~3–5%.
- [ ] **Animation-driven Active Ragdoll:** mỗi joint có motor `set_motor_position(target, stiffness, damping)`; target lấy từ **pose clip baked dạng bảng quaternion** (xuất từ Blender → `maps/anim/*.bin`, nạp chung native + wasm để deterministic). Thêm `muscle_strength ∈ [0,1]` per-player: `normal=1.0`, `hit=0.3 trong 0.25s`, `stunned/KO=0.05`, `recovering` ramp 0→1 trong 0.8s.
- [ ] **Balance controller:** giữ PD upright cho pelvis/chest + "foot placement" đơn giản (đặt chân về dưới trọng tâm khi lệch > 0.15m). Khi lệch > 35° → ngã thật (không cần state machine giả).
- [ ] **Grab 2 tay độc lập:** input `grab_left` / `grab_right`; khi hand collider chạm body/item và nút đang giữ → tạo `FixedJoint`/`SphericalJoint` tại contact point (break force threshold → tuột tay). Thay thế grab-range 1.5m.
- [ ] **Đòn mới:** `punch_l/r` (vung tay bằng motor target), `headbutt`, `kick`, `dropkick` (dash + chân), `charged_punch` (giữ nút 0.6s), `wake_up` (lắc dậy đồng đội), `lift/throw` qua đầu.
- [ ] **Dizzy meter / KO:** damage tính theo **impulse tại head/chest** (`contact_force_events`), tích lũy → KO 3–5s (muscle=0), hồi giảm dần.
- [ ] **Snapshot pose nén:** quaternion *smallest-three* 3×10 bit + 2 bit index = 4 B/bone; 12 bone × 8 người ≈ **384 B** + root/vel → ~0.6 KB/snapshot × 20Hz ≈ **12 KB/s/client** (OK cho Render).
- [ ] **Perf budget:** đo `step()` với 8 người × 12 body + items ≤ **2.5 ms/tick** trên 1 vCPU chia sẻ (bench `criterion` trong `bm-sim/benches/`), nếu vượt → dùng `CCD` chỉ cho hand/head, `solver_iterations = 4`.
- [ ] **Tests:** `tests/ragdoll_v2.rs` (joint limits không vượt), `tests/active_ragdoll.rs` (đứng vững 10s không input; bị đấm ngã; tự dậy), determinism native vs wasm 600 tick pose hash khớp.
- **Gate 6C:** `cargo test -p bm-sim && cargo bench -p bm-sim -- step_8p` (≤ 2.5 ms) + 2-tab: đấm → ngã ragdoll mềm → bám tay đối thủ → ném qua mép.

---

## C. Phase 6D — Art & Animation Pipeline Đạt Chất Lượng Party Animals (2–3 tuần, phụ thuộc nhân lực art)

### C.1 Tool / Skill / MCP khuyến nghị (thị trường hiện có)

| Mục đích | Công cụ | Ghi chú dùng cho Bonkimals |
| :--- | :--- | :--- |
| **Agent điều khiển Blender** | **Blender MCP** (`ahujasid/blender-mcp`, addon + MCP server qua `uvx blender-mcp`) | Cho phép AI agent tạo/sửa mesh, chạy script bpy, export GLB. Cấu hình trong `mcp_config.json` của Antigravity. *(Marketplace Antigravity hiện chưa có plugin Blender — phải cài thủ công.)* |
| Sinh base mesh nhanh | **Hyper3D Rodin** (tích hợp sẵn trong Blender MCP), **Meshy**, **Tripo3D** | Sinh mẫu thú bông chibi từ concept art → **luôn retopo lại** (AI mesh topology xấu, không deform tốt). |
| Retopology | Blender **Quad Remesher** / **Instant Meshes** (free) | Mục tiêu 3–6k tris/nhân vật (LOD0), 1.5k (LOD1). |
| Rig | Blender **Rigify** (custom metarig) hoặc **Auto-Rig Pro** (trả phí, có export game engine sạch) | Không dùng Mixamo: tỉ lệ chibi đầu to làm auto-rig Mixamo lỗi. |
| Animation chất lượng physics | **Cascadeur** (free tier, AutoPhysics/AutoPosing) | Rất hợp cho punch/throw/fall/jump có trọng lượng thật — gần cảm giác Party Animals nhất. |
| Mocap tham khảo | **Rokoko Video / Move.ai / DeepMotion** | Chỉ làm tham khảo cho walk/emote, sau đó stylize lại cho chibi. |
| Fur | Blender **Hair Curves + Geometry Nodes** → bake normal/height/flow map; runtime dùng **shell texturing** | Party Animals dùng shell fur; web cần ≤ 16–24 shell. |
| Texture | **Substance Painter** hoặc Blender bake; **ArmorPaint** (free) | Fabric/felt, đường chỉ khâu (stitch) dạng normal map. |
| Tối ưu/validate | `@gltf-transform/cli` (meshopt, **KTX2/Basis** texture, prune, dedup), `gltf-validator`, `gltfpack` | Ngân sách ≤ 600 KB/nhân vật kể cả texture KTX2. |
| Agent skill nội bộ | `.agents/skills/bonkimals-3d-pipeline/SKILL.md` (**thư mục hiện đang rỗng** — cần viết) | Mô tả contract bone/clip/budget để mọi agent làm đúng. |

### C.2 Checklist
- [ ] **Viết `SKILL.md`** cho `.agents/skills/bonkimals-3d-pipeline/` (contract bone list v2, clip list, naming, budget, lệnh validate, cách gọi Blender MCP).
- [ ] **Style guide 1 trang** (bắt buộc trước khi dựng): tỉ lệ đầu:thân = 1:1.1, mắt hạt nút lớn, tay/chân tròn không ngón, palette pastel, 3 reference sheet (front/side/back) cho 8 thú.
- [ ] **Model 8 nhân vật**: base mesh (Rodin/Meshy hoặc tay) → retopo quad 3–6k tris → UV → bake. Loại bỏ `generate-bonkimals-glb.mjs` procedural khỏi pipeline chính (giữ làm fallback).
- [ ] **Rig v2** khớp 1:1 `BoneId` của `bm-sim` + bone cosmetic (ear/tail/cheek/belly có prefix `fx_`) ; weight paint mềm (plush không có góc cứng); **shape keys** cho biểu cảm: `blink`, `eyes_x` (KO), `eyes_happy`, `mouth_open`, `mouth_ouch`, `squash`, `stretch`.
- [ ] **Clip set ≥ 28** (30fps, root motion tắt, loop sạch): `idle, idle_bored, walk, run, sprint, jump_start, jump_air, land, punch_l, punch_r, charge_punch, headbutt, kick, dropkick, grab_reach_l/r, carry_overhead, throw, hang, climb, stunned_loop, ko_sleep, get_up_front, get_up_back, wake_up_other, celebrate_×3, emote_×6, skill_×8, ghost_float`.
- [ ] **Bake pose table cho server:** script Blender xuất mỗi clip → `anim/<clip>.bin` (quaternion cho 12 bone gameplay, 30fps) để `bm-sim` dùng làm motor target (đảm bảo client & server cùng nguồn).
- [ ] **Mở rộng `bake_bonkimals_glb.py`:** validate bone list v2, tris budget, texture size, clip đủ tên, scale 1 unit = 1 m, origin ở chân; exit code ≠ 0 khi sai → chạy trong CI (`blender --background`).
- [ ] **Costume/skin layer:** accessory là GLB riêng gắn vào bone socket (`socket_head`, `socket_back`, `socket_hand_r`).
- [ ] **Validate:** `gltf-transform inspect` + `gltf-validator` 0 error; mỗi nhân vật ≤ 600 KB; LOD1 tự sinh bằng `gltf-transform simplify`.
- **Gate 6D:** 8 GLB v2 pass validator + budget; review song song ảnh chụp turntable Bonkimals vs Party Animals (≥ 4/5 điểm trên rubric C.4).

### C.3 Phase 6E — Rendering & Shader (1–1.5 tuần, `platform-web`)
- [ ] **Plushie material:** `MeshPhysicalMaterial` với `sheen` (1.0, `sheenRoughness 0.8`, `sheenColor` sáng hơn base) — mô phỏng vải nỉ; thêm **fake SSS/wrap lighting** qua `onBeforeCompile`; normal map stitch.
- [ ] **Fur shell:** `InstancedMesh` 12–20 shell (desktop), 6 (mobile), noise + flow map, gió/chuyển động lệch theo velocity; tắt khi `prefers-reduced-motion` hoặc GPU yếu.
- [ ] **Mắt sống:** texture mắt có highlight, blink ngẫu nhiên 2–6s, nhìn về đối thủ gần nhất (eye target).
- [ ] **Lighting:** HDRI studio pastel (`RGBELoader` + PMREM), 1 directional + soft shadow (PCSS hoặc `VSMShadowMap`), **contact shadow** dưới chân.
- [ ] **Post-processing (`postprocessing` lib):** N8AO/SSAO, bloom nhẹ (threshold cao), tone mapping **AgX/ACES**, vignette nhẹ, LUT pastel. Tự động hạ chất lượng (adaptive DPR) để giữ 60fps.
- [ ] **Secondary motion client:** spring-bone (verlet) cho `fx_ear*`, `fx_tail*`, `fx_belly`; squash & stretch toàn thân khi land/hit theo impulse từ snapshot.
- [ ] **Hit feel:** hit-stop 40–60 ms (chỉ render), camera shake theo impulse, particle "bông gòn" bay ra, sao quay quanh đầu khi dizzy.
- [ ] **Perf budget:** ≤ 150 draw calls, ≤ 300k tris toàn cảnh, 60fps trên GPU tích hợp (Intel Iris Xe) ở 1080p; đo bằng `stats-gl` + Playwright perf trace.
- **Gate 6E:** FPS ≥ 55 avg/≥ 45 p1 trên máy tham chiếu với 8 nhân vật; snapshot visual regression (Playwright screenshot) ổn định.

### C.4 Rubric đo "90% giống Party Animals" (chấm 1–5, đạt khi tổng ≥ 36/40 ≈ 90%)
1. Silhouette & tỉ lệ chibi · 2. Chất liệu vải/fur · 3. Biểu cảm mắt/miệng · 4. Độ "wobbly" khi đi/đứng · 5. Ngã/ragdoll mềm tự nhiên · 6. Grab/throw cảm giác trọng lượng · 7. Hit feedback (hit-stop, shake, particle, SFX) · 8. Lighting/post-process pastel.
> Chấm bởi ≥ 3 người xem video 30s side-by-side; lưu kết quả vào `docs/visual-parity/<date>.md`.

### C.5 Phase 6F — Game Feel & Content
- [ ] Emote wheel (6 emote) + sync qua `bm-protocol`.
- [ ] Shared/auto-framing camera tùy chọn (local multi-player), follow cam có look-ahead.
- [ ] Audio: SFX theo material va chạm, giọng thú (pitch random ±10%), nhạc từng map, ducking khi KO.
- [ ] Vũ khí cầm tay (gậy, bóng, súng nước) gắn vào hand socket bằng joint.
- [ ] Hazard động mạnh hơn: băng chuyền, cửa sập, sóng nước, gió thổi; event map giữa round.
- [ ] Mode đội (2v2/4v4) + kéo đồng đội KO.
- [ ] Onboarding/tutorial 60s, accessibility (color-blind, remap phím, gamepad qua Gamepad API).

---

## D. Đánh Giá: Plan Chuyển Rust BE Đã Đủ Chưa? → **CHƯA ĐỦ**

Phần đã tốt: cấu trúc workspace, ràng buộc Render/Supabase/Vercel, gate fmt/clippy/test, phân phase theo service. Phần **còn thiếu** (đề xuất thành **Phase 10B — Production Hardening**, chạy trước khi xóa Python):

### D.1 Dữ liệu & Auth (rủi ro cao nhất)
- [ ] **Baseline migration cho DB production đang có Alembic:** không chạy `0001..0009` lên DB cũ; tạo `0000_baseline` + script đánh dấu `_sqlx_migrations` đã áp dụng; kiểm chứng schema diff (`pg_dump --schema-only` Python vs Rust = 0 diff).
- [ ] **Tương thích password hash:** Rust phải verify được hash cũ của Python (`passlib` bcrypt/argon2, kiểm tra prefix `$2b$`/`$argon2id$`), rehash on login nếu đổi thuật toán. Test với dump user thật (ẩn danh).
- [ ] **Tương thích JWT/refresh token** đang lưu ở client (cùng secret, cùng claim `sub/exp/iat`, cùng cookie name/flags) → user không bị logout khi cutover.
- [ ] Inventory toàn bộ **background job / cron / webhook / email / upload Supabase Storage** của Python (grep `APScheduler`, `BackgroundTasks`, `celery`, `smtp`) và có crate tương ứng — hiện plan chưa liệt kê.

### D.2 Contract & Parity
- [ ] Sinh **OpenAPI** từ Rust (`utoipa`) và diff với OpenAPI của FastAPI (`/openapi.json`) — tự động trong CI.
- [ ] **Golden-response tests:** ghi lại request/response từ Python (record) → replay vào Rust (so status, JSON shape, error envelope `detail`).
- [ ] `ts-rs` cho **mọi** service (không chỉ `bm-protocol`) → FE dùng type sinh tự động.

### D.3 Realtime / Netcode Bonkimals
- [ ] Input có `seq` + server **ack `last_processed_input`** trong snapshot để client reconcile (cần cho WASM prediction).
- [ ] **Binary protocol** (`postcard`/`bincode`, hoặc MessagePack) + quantization + delta snapshot thay JSON → giảm 5–10× băng thông.
- [ ] Input buffer/jitter buffer phía server (1–2 tick), chống speed-hack (giới hạn input rate, validate vector ≤ 1).
- [ ] **Cô lập room:** mỗi room 1 task; `catch_unwind`/supervisor để 1 room panic không làm sập process; giới hạn số room theo CPU đo được.
- [ ] **Graceful shutdown** (SIGTERM từ Render deploy): ngừng nhận room mới, broadcast `server_restarting`, drain 10s.
- [ ] **Cold start Render Free (~30–60s):** FE ping `/api/health` khi mở lobby + màn hình "đang đánh thức server"; tài liệu hóa rằng room mất khi idle sleep.
- [ ] Tách `server.rs` (> 1.600 dòng, đang chứa cả login/register) → auth thuộc `core-auth`, room/match/ws thành module riêng.
- [ ] **Load test:** `k6`/`goose` (Rust) mô phỏng N phòng × 8 bot WS trên container giới hạn `--cpus 0.1 --memory 512m`; ghi số phòng tối đa giữ tick ≤ 16.6 ms.

### D.4 Vận hành & Bảo mật
- [ ] Observability: `tracing` JSON + request-id, metrics (`tick_duration_p99`, rooms, ws_connections, db_pool) qua `/metrics` hoặc log; panic hook gửi log.
- [ ] Rate limit cho auth & AI Hub (không chỉ WS), giới hạn body size, timeout toàn cục (`tower::timeout`).
- [ ] Secret & config validate lúc boot (fail fast), CORS whitelist chính xác (không wildcard khi `allow_credentials`).
- [ ] `cargo audit` + `cargo deny` trong CI; Dependabot cho Cargo.
- [ ] **Rollback plan:** giữ image Python cuối cùng trên GHCR + Render có thể switch lại trong 5 phút trong 2 tuần sau cutover; DB migration phải backward-compatible trong giai đoạn này.
- [ ] Ngoại lệ "Zero Python": script tooling Blender (`platform-web/scripts/blender/*.py`) chạy trong Blender **không phải backend** → ghi rõ ngoại lệ trong Gate 10 (chỉ kiểm `platform-api/**/*.py`).

- **Gate 10B:** schema diff = 0, golden replay 100%, user cũ login được, load test đạt mục tiêu, shutdown/rollback đã diễn tập 1 lần.

---

## E. Bảng Ưu Tiên Cập Nhật

| # | Phase | Nội dung | Ước lượng |
| :-: | :--- | :--- | :--- |
| 1 | 6B | Anti-jitter + map 15 state + nối interpolation | 3–5 ngày |
| 2 | 10B (phần D.1, D.3 seq/ack) | Auth/DB compat + input ack (chặn rủi ro sớm) | 1 tuần |
| 3 | 6C | Rig 12 body + active ragdoll + 2 tay grab + đòn mới | 1.5–2 tuần |
| 4 | 6D | Model/rig/anim 8 nhân vật qua Blender MCP + Cascadeur | 2–3 tuần |
| 5 | 6E | Plush shader, fur shell, lighting, post, secondary motion | 1–1.5 tuần |
| 6 | 6F | Emote, audio, vũ khí, hazard, team mode | 2 tuần |
| 7 | 7–9 | E2E parity các service | như cũ |
| 8 | 10B còn lại → 10 | Hardening, load test, cutover, xóa Python | 1 tuần + 3–5 ngày |
