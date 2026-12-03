# Fullstack System Index & Monorepo Architecture Directory
> **Author:** Universal Agent Framework (Superpowers Standard)
> **Generated:** 2026-11-21
> **Scope:** Toàn bộ hệ thống Monorepo: Backend Pure Rust (`platform-api/`) + Frontend Web (`platform-web/`)

---

## 1. Monorepo Structural Index

Hệ thống được tổ chức hoàn chỉnh thành 2 thư mục độc lập nhưng đồng bộ chặt chẽ qua contract và protocol nhị phân:

```
d:\Projects\dev-tool-platform\
├── platform-api/              # Pure Rust Target Architecture (Axum 0.8 + Tokio + Rapier3d + SQLx)
│   ├── AGENTS.md              # Authoritative Agent Policy cho Backend
│   ├── CLAUDE.md              # Claude Code Direct Shortcut
│   ├── .agents/skills/        # Rust backend skills (superpowers, verification-loop, etc.)
│   ├── bin/platform-api/      # Single binary entrypoint chạy production
│   ├── crates/                # Core platform crates (auth, db, common, ai-hub, agentflow, etc.)
│   ├── games/bonkimals/       # Game Bonkimals (bm-protocol, bm-sim, bm-realtime, maps)
│   ├── games/anima-arena/     # Game Anima Arena (backend routes & models)
│   ├── games/slither-arena/   # Game Slither Arena (backend routes & models)
│   ├── migrations/            # SQLx migrations từ 0001 đến 0014
│   └── docs/superpowers/      # Plans, Index, Gap Analysis documents
└── platform-web/              # Web Frontend (React 18 + Vite + MUI v5 + Three.js + Phaser 3)
    ├── AGENTS.md              # Authoritative Agent Policy cho Frontend
    ├── CLAUDE.md              # Claude Code Direct Shortcut
    ├── .agents/skills/        # Frontend skills (superpowers, ui-ux-pro-max, impeccable, etc.)
    ├── src/features/          # Modular domain features:
    │   ├── bonkimals/         # Bonkimals 3D Web/WASM Client & Three.js Pipeline
    │   ├── ai-hub/            # AI Gateway UI & Chat Playground
    │   ├── agentflow/         # Agent Workflow Designer & Execution UI
    │   ├── love-lab/          # Love Lab Companion UI
    │   ├── daylight/          # Capital Flow Analytics UI
    │   └── anima-arena/       # Anima Arena Phaser 3 WebGL UI
    ├── src/components/        # Shared UI components (Layout, AuthModal, ErrorBoundary)
    ├── src/routes/            # React Router Data Router (`app-router.tsx`)
    ├── src/services/          # API services (`api.ts` with AuthTokenStore)
    ├── src/types/             # Shared TypeScript API and domain types
    ├── public/assets/         # Static 3D models (GLB), sound SFX (.ogg), textures
    └── scripts/               # Blender rigging, asset optimization, CI validation scripts
```

---

## 2. Backend Crates Directory (`platform-api/`)

Toàn bộ backend là **100% Pure Rust Cargo Workspace**, biên dịch thành một file nhị phân duy nhất `bin/platform-api` chiếm ít hơn 50MB RAM trên máy chủ.

| Crate | Path | Tech Stack | Vai Trò & Điểm Vào Chính |
|---|---|---|---|
| **`af-runtime`** | `bin/af-runtime` | `reqwest`, `tokio`, `jail` | Daemon local AgentFlow: long-poll claim, tool executor (fs/exec/git/worktree/verify/MCP), pairing, credential store. |
| **`af-protocol`** | `crates/af-protocol` | `serde`, `ts-rs`, `uuid` | Kiểu dùng chung server↔daemon: `RuntimeCommand`, `ToolKind`, `CommandOutcome`, `ClaimRequest`. |
| **`platform-api`** | `bin/platform-api` | `axum`, `tokio`, `tower-http` | Điểm vào chính production. Gắn kết toàn bộ HTTP routes và WebSocket endpoints vào cùng một cổng mạng. |
| **`core-common`** | `crates/core-common` | `serde`, `tracing`, `chrono` | `AppConfig` tải từ biến môi trường, định dạng lỗi chuẩn hóa `AppError`, telemetry tracing. |
| **`core-db`** | `crates/core-db` | `sqlx` (Postgres / SQLite) | Quản lý connection pool, helpers thực thi query và transaction an toàn. |
| **`core-auth`** | `crates/core-auth` | `jsonwebtoken`, `argon2`, `hmac` | Xác thực người dùng (`/api/auth/login`, `register`, `me`), JWT claims, single-use ticket nonces (`bonkimals_ticket_nonces`). |
| **`svc-ai-hub`** | `crates/svc-ai-hub` | `reqwest`, `sse` | Gateway kết nối các mô hình AI LLM, streaming completions, tracking tokens. |
| **`svc-agentflow`** | `crates/svc-agentflow` | `async-trait`, `sqlx` | Động cơ thực thi workflow agent theo đồ thị các bước. |
| **`svc-love-lab`** | `crates/svc-love-lab` | `axum`, `sqlx` | Backend nghiệp vụ Love Lab interactive features. |
| **`svc-versions`** | `crates/svc-versions` | `semver`, `sqlx` | Quản lý version, update manifest và link tải ứng dụng. |
| **`api-contracts`** | `crates/api-contracts` | `ts-rs`, `serde` | Contract DTOs dùng chung, tự động sinh TypeScript types sang `platform-web`. |
| **`bm-protocol`** | `games/bonkimals/bm-protocol` | `serde`, `ts-rs`, `bitflags` | Định nghĩa packet nhị phân, Snapshot 28 bones, Delta compression, và progression models. |
| **`bm-sim`** | `games/bonkimals/bm-sim` | `rapier3d`, `nalgebra`, `wasm-bindgen` | Bộ mô phỏng vật lý 60Hz, 28-bone ragdoll, AI bots, game modes, weapon movesets. Biên dịch được cho cả Native và WASM (`wasm32-unknown-unknown`). |
| **`bm-realtime`** | `games/bonkimals/bm-realtime` | `axum` (WebSocket), `tokio`, `dashmap` | Room Manager, Match Actor loop, đồng bộ nhịp tick, xử lý kết nối người chơi. |
| **`games/anima-arena`** | `games/anima-arena` | `axum`, `sqlx` | Routes và logic chiến đấu thú cưng 2D. |
| **`games/slither-arena`**| `games/slither-arena` | `axum`, `sqlx` | Routes và logic game đấu trường rắn nhiều người chơi. |

---

## 3. Frontend Architecture Directory (`platform-web/`)

Frontend xây dựng trên nền tảng React 18 Strict Mode, Vite, MUI v5, Three.js cho 3D, và Phaser 3 cho 2D.

### 3.1 Feature Domains (`src/features/`)
1. **`bonkimals/` (Trọng tâm game party 3D):**
   - **Rendering Engine:** `three/PlushieRigV2.ts` (28 bones SkinnedMesh), `three/shaders/PlushieMaterial.ts` (PBR Shader với fuzz/subsurface/rim/stitching), `three/PlushieFurShells.ts` (lông tơ đa lớp), `three/ArenaRenderer.ts`, `components/ObliqueArena25D.tsx` (2.5D Canvas fallback).
   - **Animation Pipeline:** `three/animation/PlushieAnimationController.ts` điều khiển 43-49 animation clips nhị phân `.bin`.
   - **Simulation & Networking:** `hooks/useBonkimalsSocket.ts`, `hooks/useSnapshotInterpolation.ts`, `lib/wasmPrediction.ts` (chạy `bm_sim.wasm` dự đoán bù lag ngay tại client).
   - **HUD & UI Overlays:** `components/MatchHudOverlay.tsx`, `components/ActiveMashOverlay.tsx`, `components/GhostToyHUD.tsx`, `components/PartyCupScoreboard.tsx`, `components/PartyCupBracket.tsx`, `components/ChaosCardOverlay.tsx`, `components/ResultsPodium.tsx`.
   - **Themes & Characters:** `theme.ts` định nghĩa bảng màu gôm kẹo, 14 loài thú bông và `skinType` (`fur`, `feather`, `smooth`).
2. **`ai-hub/`:** Quản lý danh sách model, presets chat, streaming completions, usage quota.
3. **`agentflow/`:** Trình trực quan hóa flow agent, theo dõi các step thực thi trong thời gian thực.
4. **`love-lab/`:** Giao diện tương tác đồng hành ảo với token xác thực độc lập.
5. **`daylight/`:** Phân tích dòng vốn và biểu đồ giao dịch tài chính.
6. **`anima-arena/`:** Đấu trường quái thú 2D chạy trên nền Phaser 3 WebGL.

### 3.2 Shared Architecture & Services
- **`src/services/api.ts`:** Axios client tập trung với `AuthTokenStore` singleton quản lý token, refresh session tự động.
- **`src/routes/app-router.tsx`:** Hệ thống định tuyến React Router v6 với lazy loading cho tất cả các trang.
- **`src/theme.ts`:** MUI v5 Design Token System sạch sẽ, hỗ trợ cả Dark Mode và Light Mode, chuẩn hóa font Inter.
- **`tests/playwright/`:** Bộ kiểm thử tự động E2E và kiểm tra accessibility `@axe-core/playwright`.

---

## 4. Nghiệp Vụ Chi Tiết Game Bonkimals (Deep Dive)

### 4.1 Mô Hình Khung Xương 28 Xương (28-Bone Ragdoll Rig)
Hệ thống khung xương chuẩn mực đồng bộ giữa `bm-sim` (Rust) và `PlushieRigV2` (Three.js):
- **Trục trung tâm (6 bones):** `pelvis` (0), `spine_01` (1), `spine_02` (2), `spine_03` (3), `neck` (4), `head` (5).
- **Tay trái (4 bones):** `clavicle_l` (6), `upper_arm_l` (7), `forearm_l` (8), `hand_l` (9).
- **Tay phải (4 bones):** `clavicle_r` (10), `upper_arm_r` (11), `forearm_r` (12), `hand_r` (13).
- **Chân trái (4 bones):** `thigh_l` (14), `shin_l` (15), `foot_l` (16), `toe_l` (17).
- **Chân phải (4 bones):** `thigh_r` (18), `shin_r` (19), `foot_r` (20), `toe_r` (21).
- **Chi tiết phụ & Đặc thù thú (6 bones):** `tail_01` (22), `tail_02` (23), `ear_l` (24), `ear_r` (25), `reserved_26` (26), `reserved_27` (27).

### 4.2 Thư Viện Animation & Server Pose Table (49 Clips .bin)
Lưu tại `platform-api/games/bonkimals/maps/anim/` và `platform-web/public/assets/bonkimals/anim/`:
- **Di chuyển:** `idle` (60f), `idle_bored` (90f), `walk` (24f), `run` (18f), `sprint` (14f).
- **Nhảy & Tiếp đất:** `jump_start` (10f), `jump_air` (20f), `land` (12f).
- **Chiến đấu:** `punch_l` (15f), `punch_r` (15f), `charge_punch` (30f), `headbutt` (18f), `kick` (18f), `dropkick` (24f).
- **Túm giữ & Ném:** `grab_reach_l` (16f), `grab_reach_r` (16f), `carry_overhead` (24f), `throw` (16f), `hang` (24f), `climb` (22f).
- **Trúng đòn & Ngất xỉu:** `stunned_loop` (24f), `ko_sleep` (30f), `get_up_front` (24f), `get_up_back` (24f), `wake_up_other` (20f).
- **Bóng ma & Biểu cảm:** `ghost_float` (36f), `celebrate_1..3` (36f), `emote_1..6` (30f).
- **14 Chiêu thức đặc trưng từng loài thú:** `skill_bo`, `skill_miu`, `skill_mochi`, `skill_bep`, `skill_com`, `skill_bong`, `skill_hatde`, `skill_bu`, `skill_bang`, `skill_suong`, `skill_gai`, `skill_bot`, `skill_li`, `skill_mai`.

### 4.3 Danh Mục 16 Bản Đồ Thi Đấu (`maps/`)
Mỗi map được thiết kế với cơ chế vật lý và chướng ngại vật độc đáo:
1. `bouncy_arena.json` — Đệm cao su bật nảy viền võ đài.
2. `cotton_peaks.json` — Đỉnh núi bông gòn dốc đứng, gió cuốn trôi.
3. `gummy_plains.json` — Sàn kẹo màu rơi tự do (Color Rush).
4. `sweet_canyon.json` — Hẻm núi kẹo ngọt tranh kẹo khổng lồ (Candy Rush).
5. `marshmallow_maze.json` — Mê cung kẹo dẻo hạn chế tầm nhìn.
6. `velvet_valley.json` — Thung lũng nhung êm ái nhiều hố bẫy.
7. `boba_milk_tea_factory.json` — Băng chuyền và trân châu va đập.
8. `clockwork_pendulum_tower.json` — Con lắc khổng lồ quét sàn.
9. `floating_ducky_tub.json` — Bồn tắm nổi bập bênh theo sóng nước.
10. `gummy_spring_box.json` — Các ô sàn nảy bật lò xo ngẫu nhiên.
11. `laser_toy_foundry.json` — Tia laser đồ chơi quét ngắt quãng.
12. `sky_trampoline_circus.json` — Đấu trường nhún trên không nhiều tầng.
13. `slippery_ice_breaker.json` — Sàn băng vỡ dần từng mảng khi giẫm chân.
14. `steaming_dimsum_table.json` — Xửng hấp há cảo mở nắp bốc khói đẩy bay.
15. `tet_candy_tray.json` — Khay mứt Tết phân ô bàn tròn phong cách Á Đông.
16. `toy_train_station.json` — Đoàn tàu hỏa đồ chơi cán ngang sân đấu.

---

## 5. Danh Mục Database Schema (`platform-api/migrations/`)

| Migration File | Các Bảng Chính Được Tạo | Vai Trò Nghiệp Vụ |
|---|---|---|
| `0001_create_users.sql` | `users`, `user_identities`, `roles` | Hệ thống tài khoản người dùng, định danh SSO |
| `0002_create_bonkimals_core.sql` | `bonkimals_profiles`, `bonkimals_matches`, `bonkimals_match_players`, `bonkimals_unlocks` | Hồ sơ người chơi Bonkimals, lịch sử trận đấu, skin & phụ kiện đã mở khóa |
| `0003_create_ai_hub_core.sql` | `ai_hub_models`, `ai_hub_usage_logs` | Danh mục mô hình AI, nhật ký gọi token |
| `0004_create_agentflow_tables.sql` | `agentflow_runs`, `agentflow_steps` | Lưu vết quá trình chạy các workflow agent tự động |
| `0005_create_love_lab_tables.sql` | `love_lab_profiles`, `love_lab_memories` | Dữ liệu tương tác và bộ nhớ ngữ cảnh Love Lab |
| `0006_create_anima_arena_tables.sql`| `anima_characters`, `anima_matches` | Hồ sơ thú cưng, trận đấu Anima Arena |
| `0007_create_versions_tables.sql` | `product_versions`, `product_artifacts` | Quản lý phát hành các bản build phần mềm |
| `0010_auth_sessions_and_saves.sql` | `auth_sessions`, `game_save_states`, `bonkimals_ticket_nonces` | Phiên đăng nhập, save game, ticket bảo mật WebSocket single-use |
| `0011_ai_hub_complete.sql` | Preset prompts, model routing tables | Mở rộng tính năng AI Gateway |
| `0012_ai_gateway_presets_and_combos.sql`| Gateway combinations | Định tuyến prompt thông minh |
| `0013_drop_retired_games.sql` | *DROP TABLES* | Dọn dẹp sạch sẽ các game đã dừng (`pet-world`, `faction-survival`) |
| `0014_rls_and_index_hardening.sql` | Index & Security Policies | Bật Row Level Security và tăng tốc truy vấn |
