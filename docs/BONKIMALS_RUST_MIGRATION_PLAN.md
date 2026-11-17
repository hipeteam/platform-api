# Kế Hoạch Chuyển Đổi Toàn Diện Sang **Pure Rust** (`devnexus-backend` — Bỏ Hẳn Python, Không Hybrid)

> **Mục tiêu cốt lõi (Zero Python / Pure Rust):**
> - **Loại bỏ hoàn toàn Python (`FastAPI`) và KHÔNG dùng giải pháp lai (`PyO3` / `maturin`):** Mọi Game Engine và mọi Platform Service đều viết **100% bằng Rust thuần (`axum` + `tokio` + `sqlx` + `rapier3d`)**, đóng gói thành **1 binary duy nhất (`bin/devnexus-server`)** chạy trên Render Free (~30–50 MB RAM).
> - **Giữ nguyên `devnexus-frontend` (Vite + React 18 + Three.js + Daylight theme):** Giữ nguyên giao diện, Diorama 3D, `Plushie3DRig` và API/WebSocket contract; trình duyệt dùng `bm-sim-wasm` (biên dịch từ cùng crate `games/bonkimals/bm-sim`) để chạy Client-Side Prediction.

---

## 0. Quy Tắc Thực Thi & Nghiệm Thu Bắt Buộc (Strict Execution Contract)

Mọi Coding Agent khi thực hiện bất kỳ Phase nào trong tài liệu này **BẮT BUỘC** tuân thủ 5 nguyên tắc sau — nếu vi phạm dù chỉ 1 điều thì Phase đó bị tính là **CHƯA HOÀN TẤT**:

1. **Làm cuốn chiếu từng Phase (Sequential Gate):** Chỉ được phép làm **1 Phase tại một thời điểm**. Không chuyển sang Phase `N+1` khi **Gate N** chưa pass 100%.
2. **Không chấp nhận Stub / Placeholder:** Không được để lại `todo!()`, `unimplemented!()`, `let _ = _pid;`, hay trả về `None` giả lập (ví dụ `rig_poses: None`) cho các tính năng thuộc phạm vi của Phase hiện tại.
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
│   ├── Dockerfile                           # Multi-stage Rust build -> debian:bookworm-slim (~30 MB image)
│   ├── render.yaml                          # Chạy trực tiếp `/app/devnexus-server` (0 Python)
│   ├── .github/workflows/ci.yml             # Pipeline duy nhất: fmt, clippy, test, wasm-pack, docker
│   ├── migrations/                          # SQLx migrations (`sqlx migrate run`, thay thế `alembic/`)
│   │
│   ├── bin/
│   │   └── devnexus-server/                 # ENTRYPOINT DUY NHẤT (Axum + Tokio)
│   │       ├── Cargo.toml
│   │       └── src/{main.rs, state.rs}
│   │
│   ├── crates/                              # CORE PLATFORM & BUSINESS SERVICES (Pure Rust)
│   │   ├── core-common/                     # Env Config, Error Envelope, UTC DateTime, Tracing
│   │   ├── core-db/                         # SQLx Postgres/SQLite pool, repositories, transactions
│   │   ├── core-auth/                       # Unified Auth (/api/auth/*, /api/anima/*), JWT, Ticket Nonce
│   │   ├── svc-ai-hub/                      # AI Hub & Universal OpenAI Gateway (/api/ai-hub/*, /v1/*)
│   │   ├── svc-agentflow/                   # AgentFlow Orchestrator (/api/admin/agentflow/*, DAG, WS)
│   │   ├── svc-love-lab/                    # Love Lab Studio (/api/love-lab/*)
│   │   └── svc-versions/                    # Quản lý phiên bản (/api/versions/*)
│   │
│   ├── games/                               # NATIVE RUST GAME ENGINES & REALTIME SERVERS
│   │   ├── bonkimals/                       # Game 1: Bonkimals (chuyển từ ./bonkimals/ vào đây)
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
    └── src/features/bonkimals/             # Giữ thống nhất 1 feature folder (rebrand ở Phase 6)
        ├── api/, components/, pages/, three/
        ├── wasm/                            # Gói WASM xuất từ `wasm-pack` (`bm-sim-wasm`)
        ├── transport/                       # `types.ts`, `protocol.generated.ts`, `rustWasmTransport.ts`
        └── maps/
```

### 1.2 Ràng Buộc Hạ Tầng Deploy Thực Tế (`Render Free` + `Vercel Free` + `Supabase Free`)

Mọi thiết kế code, Dockerfile, DB pool và cấu hình mạng **bắt buộc** tuân thủ các giới hạn của 3 nền tảng Free sau:

| Nền tảng | Giới hạn thực tế | Yêu cầu kỹ thuật bắt buộc trong Code & CI/CD |
| :--- | :--- | :--- |
| **Render Free** (`devnexus-backend`) | - RAM **512 MB**, CPU chia sẻ.<br>- Ngủ sau 15 phút idle; disk ephemeral (mất in-memory state khi restart).<br>- Outbound ưu tiên **IPv4**. | 1. **Cấm compile Rust trực tiếp trên Render** (sẽ bị OOM Kill 512 MB). Bắt buộc build Docker image trước trên **GitHub Actions** (`ghcr.io`) rồi trigger Render Deploy Hook.<br>2. Chạy **1 binary Rust duy nhất** (`bin/devnexus-server`, runtime ~30–50 MB RAM) + cung cấp `/api/health` & `/api/ready` nhẹ.<br>3. Khi server restart/wake-up, FE tự nhận diện mất phòng và thông báo rõ ràng. |
| **Vercel Free** (`devnexus-frontend`) | - Static SPA (`vite build`), không hỗ trợ WebSocket proxy qua `rewrites`.<br>- Cần MIME `application/wasm` cho file `.wasm`. | 1. **WebSocket kết nối thẳng tới Render:** `VITE_API_URL` và `VITE_WS_HOST` trỏ trực tiếp tới `https://<app>.onrender.com` / `wss://<app>.onrender.com`.<br>2. Backend phải cấu hình **CORS** cho phép `https://*.vercel.app` (và custom domain) + `allow_credentials`.<br>3. File `bm-sim-wasm` phải được Vite bundle đúng chuẩn, `vercel.json` giữ SPA fallback và header `Content-Type: application/wasm`. |
| **Supabase Free** (PostgreSQL) | - Direct DB (`:5432`) mặc định dùng **IPv6** (Render Free lỗi kết nối).<br>- **Supavisor Transaction Pooler (`:6543`)** không hỗ trợ prepared statements qua các transaction.<br>- Giới hạn connection (~15–60) & 500 MB storage. | 1. Bắt buộc dùng **Supabase Pooler URL (IPv4)** (`*.pooler.supabase.com`).<br>2. Trong `crates/core-db` (`sqlx::PgPoolOptions`), cấu hình **`statement_cache_capacity(0)`** trên `PgConnectOptions` để chạy an toàn với Transaction Pooler (`:6543`) mà không lỗi `prepared statement already exists`.<br>3. Giới hạn `max_connections` nhỏ (mặc định `5–8`) và `acquire_timeout(10s)` để không chạm trần Supabase Free. |

---

## 2. Lộ Trình Chi Tiết & Gate Kiểm Chứng Từng Phase

### Phase 0 — Chuẩn Hóa Root Cargo Workspace, Toolchain WASM & CI/CD (2–3 ngày)
**Mục tiêu:** Đưa repo về đúng 100% cấu trúc `bin/` + `crates/` + `games/bonkimals/`, sạch Clippy, build được cả native binary lẫn `wasm32-unknown-unknown`.

- **Checklist bắt buộc:**
  - [x] Di chuyển toàn bộ mã nguồn từ `bonkimals/` cũ sang `games/bonkimals/{bm-protocol,bm-sim,bm-realtime,maps}` và tài liệu sang `docs/BONKIMALS_RUST_MIGRATION_PLAN.md`; **xóa thư mục `bonkimals/` cũ ở root** (và không để `bm-*` nằm ở `crates/`).
  - [x] Tạo `bin/devnexus-server/` và `crates/core-common/`; cấu hình `Cargo.toml` tại root chỉ trỏ tới `bin/*`, `crates/*`, `games/bonkimals/*` không còn `unused_workspace_dependencies`.
  - [x] Sửa toàn bộ cảnh báo Clippy ở tất cả crates (`cargo clippy --workspace --all-targets -- -D warnings` pass).
  - [x] Cài `wasm32-unknown-unknown` target (`cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown` pass).
  - [ ] Chạy `wasm-pack` build `games/bonkimals/bm-sim` (feature `wasm`) xuất thành công sang `devnexus-frontend/src/features/bonkimals/wasm/`.
  - [x] Sửa `#[ts(export_to = ...)]` trong `bm-protocol` xuất trực tiếp `protocol.generated.ts` sang `devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts`.
  - [ ] Hoàn thiện `.github/workflows/rust-ci.yml` và `Dockerfile.rust` tại root để chạy thêm `wasm-pack` + build Docker image `devnexus-server` đẩy lên GHCR (tránh OOM trên Render Free).
- **Gate 0 (Lệnh bắt buộc pass):**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  cargo build --release --bin devnexus-server
  ```

---

### Phase 1 — Core Auth/Ticket + Bonkimals Core Loop (Axum WS + Rapier3D + FE Bridge) (1–1.5 tuần)
**Mục tiêu:** Chạy trọn vẹn vòng lặp Auth/Ticket → Tạo/Vào phòng → WebSocket `/api/bonkimals/ws/v2` → Di chuyển & va chạm Rapier3D + WASM prediction.

- **Checklist bắt buộc:**
  - [x] **`crates/core-db` (Tương thích Supabase Pooler):** Cấu hình `PgConnectOptions` với `statement_cache_capacity(0)` và `max_connections` mặc định `5–8` (đọc từ `DB_MAX_CONNECTIONS`) để tương thích hoàn toàn với **Supabase Supavisor `:6543`**.
  - [x] **`crates/core-auth` & `crates/core-db`:** Hỗ trợ `/api/auth/login`, `/api/auth/me`, `issue_ticket`, `verify_and_consume_ticket` (single-use nonce trên `bonkimals_ticket_nonces`).
  - [x] **`games/bonkimals/bm-realtime`:**
    - Bật `CorsLayer` cho phép `devnexus-frontend` gọi HTTP/WS; bổ sung `/api/health` và `/api/ready`.
    - Bắt buộc xác thực ticket trong `handle_websocket`; dùng `player_id` từ ticket đã xác thực và ép `input.player_id = authenticated_pid`.
    - Bổ sung host migration grace-window `15s` và background task dọn phòng quá hạn (`stale_room_ttl`).
  - [x] **`games/bonkimals/bm-sim`:** Hỗ trợ `serialize_world()` / `restore_world()` và test determinism (`tests/determinism.rs` pass 13/13).
  - [ ] **`devnexus-frontend` — Wire snapshot server → Diorama 3D (ưu tiên cao nhất):**
    - `BonkimalsRoomPage.tsx` hiện vẫn khởi tạo `PartyPhysicsEngine` JS khi nhận `onSnapshot` từ server thay vì feed trực tiếp `RoomSnapshot` vào `BonkimalsDiorama3D`. Phải loại bỏ nhánh JS engine này khi `useBonkimalsSocket` đang hoạt động — chỉ dùng `PartyPhysicsEngine` cho local bot room.
    - Implement **snapshot interpolation**: giữ buffer 2–3 snapshot gần nhất, render tại `renderTime = serverTime − 100ms`, dùng `lerp` cho `position` và `slerp` cho `rotation`/`rig_poses` để tránh nhân vật teleport giữa các frame 50ms.
    - Chưa gắn `bm-sim-wasm` vào `BonkimalsRoomPage.tsx` / `BonkimalsDiorama3D.tsx` cho Client-Side Prediction; `VITE_USE_RUST_BACKEND` đang mặc định `false` — bật sau khi wasm-pack build xong ở Phase 0.
  - [ ] **`PlushieAnimationController` — bind `rig_poses` từ server:** Controller hiện drive animation bằng `AnimationState` enum tính từ velocity; khi `PlayerSnapshot.rig_poses` có giá trị (`Some`), phải bind trực tiếp 6 quaternion vào bone transforms của `Plushie3DRig` theo thứ tự `torso → head → left_arm → right_arm → left_foot → right_foot`. Giữ fallback procedural animation khi `rig_poses = None`.
- **Test bắt buộc phải có (> 0 tests mỗi crate):**
  - `core-auth`: `test_pbkdf2_verify`, `test_session_jwt_roundtrip`, `test_ticket_sign_verify_and_replay_rejection`.
  - `bm-sim`: `test_determinism_same_inputs_same_hash`, `test_world_serialize_restore_roundtrip`.
  - `bm-realtime`: `test_room_lifecycle_host_migration_and_ws_rejects_unauthenticated`.
- **Gate 1 (Lệnh bắt buộc pass):**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  # Phía devnexus-frontend:
  npm run typecheck && npm run build
  ```

---

### Phase 2 — Bonkimals Feature 1: Đấu Trường `Plushie Knockout` & Maps JSON (1 tuần)
**Mục tiêu:** Chơi trọn vẹn 1 trận Đấu Trường hất văng đối thủ trên Rust + Rapier3D sử dụng config JSON dùng chung.

- **Checklist bắt buộc:**
  - [ ] **Không tường chặn 4 phía:** Đảm bảo `setup_arena()` không có `arena_walls`; rơi xuống dưới mép sàn (`y < -10.0`) chuyển sang `Eliminated`.
  - [ ] **Load Map JSON thật — 10 map còn thiếu file JSON riêng:** Hiện tại `load_map_config()` chỉ có file thật cho `SteamingDimsumTable` và `FloatingDuckyTub`; 10 map còn lại (`GummySpringBox`, `TetCandyTray`, `BobaMilkTeaFactory`, `ToyTrainStation`, `VelvetValley`, `SweetCanyon`, `MarshmallowMaze`, `GummyPlains`, `CottonPeaks`, `BouncyArena`) đều fallback về `steaming_dimsum_table.json`. Phải tạo đủ 10 file JSON trong `games/bonkimals/maps/` với spawn points, hazards và kích thước sàn riêng cho mỗi map.
  - [ ] **Tách nhịp Tick & Broadcast chuẩn:** Physics fixed timestep `60Hz` (`1/60s` accumulator), WebSocket broadcast snapshot `20Hz` (`50ms`), không gộp chạy `33ms` một lần.
  - [ ] **Đồng bộ FE 3D:** `BonkimalsDiorama3D.tsx` render đúng `hazards` (`steamer`, `moving_lid`, `tilt_platform`) khớp tọa độ từ snapshot.
- **Test bắt buộc phải có:**
  - `bm-sim`: `test_load_map_json_dimsum_and_ducky`, `test_knockout_out_of_bounds_eliminates_player`, `test_round_transition_countdown_to_round_end`.
- **Gate 2 (Lệnh bắt buộc pass):**
  ```bash
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  # Chạy thực nghiệm 2 tab trình duyệt kết nối devnexus-server: húc đối thủ rơi khỏi mép sàn -> tính thắng round.
  ```

---

### Phase 3 — Bonkimals Feature 2: Ragdoll 6 Xương, PD Upright Controller, Grab/Throw, Mash & Ledge Grab (1.5–2 tuần)
**Mục tiêu:** Đạt cảm giác vật lý *Party Animals* thật — nhân vật gồm 6 khớp xương, nghiêng ngã ragdoll, tóm ném, giãy đứt joint và bám mép leo lên.

- **Trạng thái thực tế (đã kiểm tra source):** `ragdoll.rs` đã có `RigBuilder` tạo đủ 6 rigid-body (`torso`, `head`, `left_arm`, `right_arm`, `left_foot`, `right_foot`) với `SphericalJoint`, `RigBuilder::get_rig_poses()` trả về 6 quaternion, `apply_pd_upright()` hoạt động, `grab_joint`, `mash_accumulator`, `ledge_grab_state` đều có trong `PlayerPhysics`. Phần còn thiếu tập trung ở wire-up WS và animation FE.
- **Checklist bắt buộc:**
  - [ ] **Rig 6 rigid-body + joints trong `bm-sim` (`ragdoll.rs`):** Thay thế 1 Capsule bị `.lock_rotations()` bằng 6 rigid-body (`torso`, `head`, `left_arm`, `right_arm`, `left_foot`, `right_foot`) nối bằng `SphericalJoint`/`RevoluteJoint` của Rapier.
  - [ ] **PD Upright Controller:** Cài bộ điều khiển PD giữ thăng bằng cho `torso` ở trạng thái `Idle`/`Running`, tự động chuyển `Upright ⇄ Tumbling ⇄ Ragdoll ⇄ Recovering` khi bị đánh choáng hoặc nhận xung lực lớn.
  - [ ] **Xuất `rig_poses` thật:** `PlayerSnapshot::rig_poses` phải trả về `Some(Vec<[f32; 4]>)` gồm 6 quaternion của 6 xương (cấm để `None`); `BonkimalsDiorama3D.tsx` bind trực tiếp 6 quaternion này vào `Plushie3DRig`.
  - [ ] **Grab / Throw / Active Mash hoàn chỉnh:**
    - `Grab` tạo joint nối tay người tóm với `torso` nạn nhân.
    - `Mash` (`ClientMessageType::Mash` nối từ `bm-realtime` xuống `bm-sim`) thực sự giảm `stun_timer` và tích lũy lực làm **đứt `grab_joint`** khi đủ ngưỡng.
  - [ ] **Ledge Grab 4 pha hoàn chỉnh (`reach → hang → climb → fall`):** Hiện tại chỉ implement `Reach → Hang`; thiếu pha `Climb` (kéo body lên mép bằng joint lực dần) và `Fall` (release joint, apply downward impulse). Dùng raycast + joint bám mép thật vào cạnh sàn Đấu Trường — không dịch chuyển tọa độ tức thời kiểu teleport thô.
  - [ ] **Fix stub `UseSkill` trong `bm-realtime`:** Hiện tại `ClientMessageType::UseSkill` chỉ có `let _ = skill_id;` — không làm gì. Phải map `skill_id` vào `BMInputFlags::SKILL`, set `player.skill_cooldown` đúng và gọi `sim.process_input()` với player tương ứng.
  - [ ] **Xóa bỏ toàn bộ stub WS còn lại:** Nối `ClientMessageType::{UseSkill, Mash, Haunt}` trong `bm-realtime` xuống `RoomSimulation` (không để `let _ = _pid;`).
- **Test bắt buộc phải có:**
  - `bm-sim`: `test_rig6_spawn_and_rig_poses_len_6`, `test_pd_upright_recovers_after_slap`, `test_active_mash_breaks_grab_joint`, `test_ledge_grab_hang_and_climb`.
- **Gate 3 (Lệnh bắt buộc pass):**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  ```

---

### Phase 4 — Bonkimals Feature 3: `Ghost Toy (Haunt)` & 5 Ground Items Rigid-Body (1 tuần)
**Mục tiêu:** Người bị loại hóa ma phá rối qua mạng; 5 vật phẩm trên sân có tương tác va chạm/nổ ragdoll thật.

- **Checklist bắt buộc:**
  - [ ] **Ghost Toy (`Eliminated → Ghost`):** Di chuyển tự do quanh rìa sân; `Haunt` (cooldown `5s`) thả `banana` tại vị trí chỉ định qua WS, làm trượt người đang sống (`Friction` thấp + impulse ngã).
  - [ ] **5 Ground Items (`toy_hammer`, `bomb`, `banana`, `water_balloon`, `giant_candy`):** Đều là rigid-body thật trong Rapier có logic kích hoạt khi ném/va chạm (nổ hất văng ragdoll với `bomb`, đập choáng với `toy_hammer`, trượt ngã với `banana`, đẩy văng với `water_balloon`). **Lưu ý:** Bomb Rain chaos card hiện spawn bomb nhưng không cleanup bomb chưa nổ khi round kết thúc — phải xóa tất cả `GroundItemPhysics` loại `bomb` trong `reset_round()`.
  - [ ] **Phát event qua WS:** Gửi `ItemSpawned`, `ItemPickedUp`, `ItemDropped`, `GhostHaunt` tới FE để hiển thị VFX/UI; đồng thời trigger sound qua `AudioContextManager.ts`.
- **Test bắt buộc phải có:**
  - `bm-sim`: `test_ghost_haunt_cooldown_and_banana_spawn`, `test_bomb_explosion_applies_radial_impulse_to_ragdoll`, `test_pickup_and_throw_item_joint_lifecycle`.
- **Gate 4:** `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` pass + test 2 tab người bị loại ném chuối làm ngã người sống.

---

### Phase 5 — Bonkimals Feature 4: `8 Plushie Skills` & `Chaos Cards` (1 tuần)
**Mục tiêu:** Đủ 8 kỹ năng thú bông và bộ bài Chaos đồng bộ chuẩn xác.

- **Checklist bắt buộc:**
  - [ ] **8 Skill E (`bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`):** Tinh chỉnh hướng nhìn theo `look_yaw` của người chơi (không hardcode `dir.z > 0.3`), tác động lên `Rig 6` + phát `ServerMessageType::SkillTriggered` tới FE (`ParticleSystem.tsx`).
  - [ ] **Chaos Cards (`ChaosDeck` với `ChaCha8Rng`):** Low Gravity, Giant Plushies, Ice Floor, Bomb Rain, Turbo Stamina — **bắt buộc khôi phục lại giá trị gốc** (`gravity`, `floor friction`, `max_stamina`, scale) khi `chaos_card_timer` hết hạn hoặc sang round mới; phát `ServerMessageType::ChaosCard` tới `<ChaosCardOverlay />`.
- **Test bắt buộc phải có:**
  - `bm-sim`: `test_all_8_plushie_skills_cooldown_and_effect`, `test_chaos_card_apply_and_revert_on_expiry`.
- **Gate 5:** `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` pass + kiểm chứng cả 8 skill và Chaos Cards trên 2 tab.

---

### Phase 6 — Bonkimals Feature 5: Multi-Round Arena (Best-of-N), Podium 3D, DB Persistence & Rebrand `/bonkimals` (1 tuần)
**Mục tiêu:** Hoàn thiện trọn vẹn game Bonkimals trên `devnexus-server` Pure Rust và cắt bỏ code game JS/TS cũ.

- **Checklist bắt buộc:**
  - [x] **Best-of-3 / First-to-3 Wins (Backend):** `bm-sim` (`tests/match_flow.rs` pass 4/4) và `bm-realtime` (`tests/room_lifecycle.rs` pass 4/4) đã hỗ trợ `win_target`, podium và rematch.
  - [ ] **UI / Shader / Audio & Sửa Vitest FE:** Sửa lỗi Vitest `TypeError: Cannot read properties of undefined (reading 'config')` ở `bonkimalsHelpers.test.ts` & `partyPhysicsEngine.test.ts`; nâng cấp `ResultsPodium.tsx`, nối `PlushieMaterial.ts` và `AudioContextManager.ts`.
  - [ ] **Rebrand & Xóa legacy FE:** Đổi brand sang **Bonkimals** (route `/bonkimals`), xóa `partyPhysicsEngine.ts`, `bonkimalsLocalClient.ts`, `HostAuthoritativeRelay.ts`, và thư mục thừa `src/features/bonkimals/` cũ.
- **Test & Gate 6:**
  - `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
  - `devnexus-frontend`: `npm run typecheck && npm run lint && npm test -- --run && npm run build`
  - Live 2-tab Playwright E2E không mock (`lobby → ready → start → arena match → podium → rematch`) pass 100%.

---

## 3. Chuyển Đổi Các Service & Game Còn Lại Sang Pure Rust (Xóa Sạch Python)

> **Nguyên tắc thiết kế (Idiomatic Rust):** Giữ nguyên 100% **HTTP/WebSocket API Contract** với `devnexus-frontend`, bên trong thiết kế lại thuần Rust (`enum`, `trait`, `tokio`, `sqlx`).

### Phase 7 — `crates/svc-ai-hub` & `crates/svc-versions` (1.5–2 tuần)
- **Checklist bắt buộc:**
  - [x] `crates/svc-ai-hub`: `trait LlmProvider`, Universal OpenAI-Compatible Connector (`/api/ai-hub/*`, `/v1/chat/completions`), SSE streaming, Cross-Provider Fallback Chain & Circuit Breaker (29 tests pass).
  - [x] `crates/svc-versions`: CRUD phiên bản, changelog items, thống kê qua `sqlx` (4 tests pass).
  - [x] Mount cả 2 router vào `bin/devnexus-server`.
  - [ ] Chạy kiểm chứng E2E đối chiếu parity AI Hub & Versions với `devnexus-frontend` trên `devnexus-server`.
- **Gate 7:** `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + E2E AI Hub & Versions pass trên `devnexus-server`.

---

### Phase 8 — `crates/svc-agentflow` (1.5–2 tuần)
- **Checklist bắt buộc:**
  - [x] Mô hình hóa DAG runner bằng `enum RunState` + `tokio::spawn` (5 tests pass) và mount router vào `bin/devnexus-server`.
  - [ ] Chạy `agentflow-admin.spec.ts` kiểm chứng 100% parity trên `devnexus-server`.
- **Gate 8:** `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + `agentflow-admin.spec.ts` pass 100% trên `devnexus-server`.

---

### Phase 9 — `crates/svc-love-lab` & Các Game Còn Lại (`games/anima-arena`, `games/slither-arena`, `games/pet-world`) (1.5–2 tuần)
- **Checklist bắt buộc:**
  - [x] `crates/svc-love-lab` (4 tests pass), `games/anima-arena` (10 tests pass), `games/slither-arena`, `games/pet-world` đã tạo crate, mount vào `bin/devnexus-server` và pass `cargo test --workspace`.
  - [ ] Chạy Playwright/integration tests đối chiếu parity toàn bộ các tính năng trên `devnexus-server`.
- **Gate 9:** `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + toàn bộ Playwright/integration tests các tính năng trên pass trên `devnexus-server`.

---

### Phase 10 — Zero-Python Cutover & Dọn Sạch Repo (3–5 ngày)
**Mục tiêu:** Cắt 100% traffic sang `bin/devnexus-server`, xóa bỏ vĩnh viễn Python khỏi `devnexus-backend`.

- **Checklist bắt buộc:**
  - [x] Tạo bộ migration SQLx `migrations/0001` → `0009`.
  - [ ] Kiểm chứng `sqlx migrate run` trên Supabase PostgreSQL sạch.
  - [ ] **Xóa sạch toàn bộ file Python:** `app/`, `alembic/`, `tests/`, `scripts/`, `main.py`, `run.py`, `migrate.py`, `requirements*.txt`, `pyproject.toml`, `pytest.ini`, `alembic.ini`.
  - [ ] Cập nhật `Dockerfile` (thay bằng `Dockerfile.rust`) và `render.yaml` (chạy `/app/devnexus-server`, RAM thực tế < 60 MB trên Render Free).
- **Gate 10 (Lệnh bắt buộc pass):**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo build --release --bin devnexus-server
  # Xác nhận không còn file .py nào trong repo
  ```

---

## 4. Backlog Mở Rộng Cho Bonkimals (Sau Khi Đấu Trường Hoàn Thiện)

1. **`Color Rush`** (+ 2 map `gummy_spring_box.json`, `tet_candy_tray.json` & ký hiệu color-blind-safe).
2. **`Gummy Candy Rush`** (+ 2 map `boba_milk_tea_factory.json`, `toy_train_station.json`).
3. **`Party Cup`** (giải đấu xoay vòng cả 3 mode qua `PartyCupManager.tsx`).

---

## 5. Tổng Kết Thứ Tự Ưu Tiên & Thời Gian Dự Kiến

| Thứ tự | Phase | Hạng mục (Pure Rust Crates) | Thời gian ước tính |
| :---: | :--- | :--- | :---: |
| 1 | **Phase 0** | Chuẩn hóa Root Workspace (`bin/`, `crates/`, `games/bonkimals/`) + WASM + CI | 2–3 ngày |
| 2 | **Phase 1** | `core-auth` + `core-db` + `bonkimals` Core Loop (Axum WS + Rapier3D + FE WASM) | 1–1.5 tuần |
| 3 | **Phase 2** | **Bonkimals Feature 1:** Đấu Trường `Plushie Knockout` (void thật) + Load Maps JSON | 1 tuần |
| 4 | **Phase 3** | **Bonkimals Feature 2:** Ragdoll 6 xương + PD Upright + Grab/Throw + Mash + Ledge Grab | 1.5–2 tuần |
| 5 | **Phase 4** | **Bonkimals Feature 3:** Ghost Toy (`Haunt`) + 5 Ground Items rigid-body | 1 tuần |
| 6 | **Phase 5** | **Bonkimals Feature 4:** 8 Plushie Skills + Chaos Cards (có revert) | 1 tuần |
| 7 | **Phase 6** | **Bonkimals Feature 5:** Best-of-N Arena, Podium 3D, DB & Rebrand `/bonkimals` | 1 tuần |
| 8 | **Phase 7** | **Platform Rust:** `crates/svc-ai-hub` & `crates/svc-versions` | 1.5–2 tuần |
| 9 | **Phase 8** | **Platform Rust:** `crates/svc-agentflow` | 1.5–2 tuần |
| 10 | **Phase 9** | **Platform & Games Rust:** `crates/svc-love-lab` + `games/{anima-arena,slither-arena,pet-world}` | 1.5–2 tuần |
| 11 | **Phase 10** | **Zero-Python Cutover:** `sqlx migrate`, xóa sạch `app/` & toàn bộ Python | 3–5 ngày |
