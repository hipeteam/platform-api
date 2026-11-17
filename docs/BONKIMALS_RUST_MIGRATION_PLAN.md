# Kế Hoạch Chuyển Đổi **Bonkimals** & Toàn Bộ Hệ Thống Sang **Pure Rust** (`devnexus-backend` — Bỏ Hẳn Python, Không Hybrid)

> **Thương hiệu chính thức của game:** **Bonkimals** (nâng cấp từ tên cũ *Happy Club*).
> **Mục tiêu cốt lõi (Zero Python / Pure Rust):**
> - **Loại bỏ hoàn toàn Python (`FastAPI`) và KHÔNG dùng giải pháp lai (`PyO3` / `maturin`):** Mọi Game Engine và mọi Platform Service đều viết **100% bằng Rust thuần (`axum` + `tokio` + `sqlx` + `rapier3d`)**, đóng gói thành **1 binary duy nhất (`bin/devnexus-server`)** chạy trên Render Free (~30–50 MB RAM).
> - **Giữ nguyên `devnexus-frontend` (Vite + React 18 + Three.js + Daylight theme):** Giữ nguyên giao diện, Diorama 3D (`BonkimalsDiorama3D.tsx`), `Plushie3DRig` và API/WebSocket contract; trình duyệt dùng `bm-sim-wasm` (biên dịch từ cùng crate `games/bonkimals/bm-sim`) để chạy Client-Side Prediction.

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
├── devnexus-backend/                        # ROOT CARGO WORKSPACE (100% Pure Rust Target)
│   ├── Cargo.toml                           # [workspace] quản lý toàn bộ bin/*, crates/*, games/*
│   ├── Cargo.lock
│   ├── Dockerfile.rust                      # Multi-stage Rust build -> debian:bookworm-slim (~30 MB image)
│   ├── render.yaml                          # Chạy trực tiếp `/app/devnexus-server` (0 Python)
│   ├── .github/workflows/rust-ci.yml        # Pipeline duy nhất: fmt, clippy, test, wasm-pack, docker
│   ├── migrations/                          # SQLx migrations (`0001..0009`, thay thế `alembic/`)
│   │
│   ├── bin/
│   │   └── devnexus-server/                 # ENTRYPOINT DUY NHẤT (Axum + Tokio)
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
└── devnexus-frontend/                       # Repo Frontend (Vite + React 18 + Three.js + Daylight theme)
    └── src/features/bonkimals/              # Feature folder thống nhất cho Bonkimals
        ├── api/, components/, pages/, three/, wasm/, transport/, maps/
```

### 1.2 Ràng Buộc Hạ Tầng Deploy Thực Tế (`Render Free` + `Vercel Free` + `Supabase Free`)

| Nền tảng | Giới hạn thực tế | Yêu cầu kỹ thuật bắt buộc trong Code & CI/CD |
| :--- | :--- | :--- |
| **Render Free** (`devnexus-backend`) | - RAM **512 MB**, CPU chia sẻ.<br>- Ngủ sau 15 phút idle; disk ephemeral.<br>- Outbound ưu tiên **IPv4**. | 1. **Cấm compile Rust trực tiếp trên Render** (OOM Kill 512 MB). Build Docker image trước trên **GitHub Actions** (`ghcr.io`) rồi trigger Render Deploy Hook.<br>2. Chạy **1 binary Rust duy nhất** (`bin/devnexus-server`, runtime ~30–50 MB RAM) + `/api/health`, `/api/ready`.<br>3. FE tự nhận diện mất phòng khi server restart và thông báo rõ ràng. |
| **Vercel Free** (`devnexus-frontend`) | - Static SPA (`vite build`), không hỗ trợ WebSocket proxy qua `rewrites`.<br>- Cần MIME `application/wasm` cho file `.wasm`. | 1. **WebSocket kết nối thẳng tới Render:** `VITE_API_URL` và `VITE_WS_HOST` trỏ trực tiếp tới `https://<app>.onrender.com` / `wss://<app>.onrender.com`.<br>2. Backend mở **CORS** cho `https://*.vercel.app` (và custom domain) + `allow_credentials`.<br>3. `bm-sim-wasm` được Vite bundle chuẩn, `vercel.json` giữ SPA fallback và header `Content-Type: application/wasm`. |
| **Supabase Free** (PostgreSQL) | - Direct DB (`:5432`) mặc định dùng **IPv6** (Render Free lỗi kết nối).<br>- **Supavisor Transaction Pooler (`:6543`)** không hỗ trợ prepared statements qua các transaction.<br>- Giới hạn connection (~15–60) & 500 MB storage. | 1. Dùng **Supabase Pooler URL (IPv4)** (`*.pooler.supabase.com`).<br>2. Trong `crates/core-db`, cấu hình **`statement_cache_capacity(0)`** trên `PgConnectOptions` để chạy an toàn với Transaction Pooler (`:6543`).<br>3. Giới hạn `max_connections` nhỏ (`5–8`) và `acquire_timeout(10s)`. |

---

## 2. Lộ Trình Chi Tiết & Gate Kiểm Chứng Từng Phase

### Phase 0 — Chuẩn Hóa Root Cargo Workspace, Toolchain WASM & CI/CD (2–3 ngày)
- **Checklist bắt buộc:**
  - [x] Di chuyển toàn bộ mã nguồn từ `bonkimals/` cũ sang `games/bonkimals/{bm-protocol,bm-sim,bm-realtime,maps}` và tài liệu về `docs/BONKIMALS_RUST_MIGRATION_PLAN.md`; **xóa thư mục `bonkimals/` cũ ở root**.
  - [x] Tạo `bin/devnexus-server/` và `crates/core-common/`; cấu hình `Cargo.toml` tại root sạch `unused_workspace_dependencies`.
  - [x] Sửa toàn bộ cảnh báo Clippy ở tất cả crates (`cargo clippy --workspace --all-targets -- -D warnings` pass, 0 warnings).
  - [x] Cài `wasm32-unknown-unknown` target + `wasm-pack`; xuất gói `bm-sim-wasm` sang `devnexus-frontend`.
  - [x] Sửa `#[ts(export_to = ...)]` trong `bm-protocol` xuất trực tiếp `protocol.generated.ts` sang `devnexus-frontend`.
  - [ ] Hoàn thiện `.github/workflows/rust-ci.yml` và `Dockerfile.rust`: tích hợp `wasm-pack`, build Docker image `devnexus-server` (< 40 MB) đẩy lên GHCR và trigger Render Deploy Hook (tránh OOM 512 MB trên Render Free).
  - [ ] Kiểm tra `devnexus-frontend/vercel.json`: đảm bảo có SPA fallback rewrite và header `Content-Type: application/wasm` cho file `.wasm`.
- **Gate 0:** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown && cargo build --release --bin devnexus-server`

---

### Phase 1 — Core Auth/Ticket + Bonkimals Core Loop (Axum WS + Rapier3D + FE Bridge) (1–1.5 tuần)
- **Checklist bắt buộc:**
  - [x] **`crates/core-db`:** Cấu hình `statement_cache_capacity(0)` và `max_connections` (`5–8`) cho **Supabase Supavisor `:6543`**.
  - [x] **`crates/core-auth` & `crates/core-db`:** Hỗ trợ `/api/auth/login`, `/api/auth/register`, `/api/auth/refresh`, `/api/auth/me`, `issue_ticket`, `verify_and_consume_ticket`.
  - [x] **`games/bonkimals/bm-realtime`:** CORS, `/api/health`, `/api/ready`, xác thực ticket WS, host migration `15s`, cleanup task.
  - [x] **`games/bonkimals/bm-sim`:** `serialize_world()` / `restore_world()` và determinism tests (`tests/determinism.rs` pass 13/13).
  - [ ] **`devnexus-frontend`:** Xuất `bm-sim-wasm` vào `src/features/bonkimals/wasm/` (thay vì `happy-club/wasm/`), gắn WASM Client-Side Prediction vào `BonkimalsRoomPage.tsx`, nối WS `/api/bonkimals/ws/v2` qua `VITE_WS_HOST` thẳng tới Render.
- **Gate 1:** `cargo test --workspace` + `npm run typecheck && npm test -- --run && npm run build`

---

### Phase 2 — Bonkimals Feature 1: Đấu Trường `Plushie Knockout` & Maps JSON (1 tuần)
- **Checklist bắt buộc:**
  - [x] Không tường chặn 4 phía (`setup_arena()` không có `arena_walls`; rơi xuống `y < -10.0` chuyển sang `Eliminated`).
  - [x] `BMWorld` đọc cấu hình map JSON (`steaming_dimsum_table.json`, `floating_ducky_tub.json`).
  - [x] Tách fixed timestep `60Hz` / WebSocket broadcast `20Hz`.
  - [ ] Kiểm chứng 2 tab trình duyệt kết nối `devnexus-server`: húc đối thủ rơi khỏi mép sàn → tính thắng round, đồng bộ hazards (`steamer`, `moving_lid`, `tilt_platform`) trên `BonkimalsDiorama3D.tsx`.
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
**Mục tiêu:** Giải quyết dứt điểm 2 lỗi hiển thị thực tế trên `devnexus-frontend`: **(1) Thú bị rung/giật (jitter) khi di chuyển** và **(2) Các animation hành động chưa thể hiện lên giao diện 3D**.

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
- [x] `crates/svc-ai-hub` (Universal OpenAI Connector, SSE, Fallback Chain, Circuit Breaker — 29 tests pass) & `crates/svc-versions` (4 tests pass) đã mount vào `bin/devnexus-server`.
- [ ] Kiểm chứng E2E parity (HTTP status, JSON fields, SSE streaming, fallback) cho AI Hub & Versions trên `devnexus-server`.
- **Gate 7:** `cargo test -p svc-ai-hub -p svc-versions` + E2E AI Hub & Versions pass trên `devnexus-server`.

### Phase 8 — `crates/svc-agentflow` (1.5–2 tuần)
- [x] DAG runner (`enum RunState` + `tokio::spawn` — 5 tests pass) & Admin/WS routes đã mount vào `bin/devnexus-server`.
- [ ] Chạy `agentflow-admin.spec.ts` pass 100% trên `devnexus-server`.
- **Gate 8:** `cargo test -p svc-agentflow` + `npx playwright test tests/playwright/agentflow-admin.spec.ts` pass 100%.

### Phase 9 — `crates/svc-love-lab` & Các Game Còn Lại (`games/anima-arena`, `games/slither-arena`, `games/pet-world`) (1.5–2 tuần)
- [x] `crates/svc-love-lab` (4 tests pass), `games/anima-arena` (10 tests pass), `games/slither-arena`, `games/pet-world` đã mount vào `bin/devnexus-server` và pass `cargo test --workspace`.
- [ ] *(Không port `Faction Survival Warfare` — chính thức loại bỏ theo định hướng).*
- [ ] Chạy Playwright/integration tests đối chiếu parity toàn bộ các tính năng trên `devnexus-server`.
- **Gate 9:** `cargo test -p svc-love-lab -p anima-arena -p slither-arena -p pet-world` + Playwright/API parity tests pass.

### Phase 10 — Zero-Python Cutover & Dọn Sạch Repo (3–5 ngày)
- [x] Tạo bộ migration SQLx `migrations/0001` → `0009`.
- [ ] Kiểm chứng `sqlx migrate run` trên Supabase PostgreSQL sạch.
- [ ] Cập nhật `Dockerfile` (thay bằng `Dockerfile.rust`) và `render.yaml` (`env: docker`, `dockerfilePath: ./Dockerfile.rust`, chạy `/app/devnexus-server`, `healthCheckPath: /api/ready`), kiểm chứng `GET /api/ready` trả `200 OK` và RAM < 60 MB trên Render Free.
- [ ] **Xóa sạch toàn bộ file Python:** `app/`, `alembic/`, `tests/`, `scripts/`, `main.py`, `run.py`, `migrate.py`, `requirements*.txt`, `pyproject.toml`, `pytest.ini`, `alembic.ini`.
- **Gate 10:**
  ```bash
  cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --release --bin devnexus-server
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
