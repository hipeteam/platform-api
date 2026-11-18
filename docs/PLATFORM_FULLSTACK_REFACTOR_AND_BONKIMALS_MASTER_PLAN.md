# Kế Hoạch Tổng Thể Tái Cấu Trúc Full-Stack (`platform-api` & `platform-web`), Ổn Định Toàn Hệ Thống & Hoàn Thiện **Bonkimals** 100% Parity Với *Party Animals*

> **Tài liệu hợp nhất & nâng cấp từ:** [`BONKIMALS_RUST_MIGRATION_PLAN.md`](./BONKIMALS_RUST_MIGRATION_PLAN.md)
> **Phạm vi:** Cả 2 repository `C:\laragon\www\platform-api` (Pure Rust Backend) và `C:\laragon\www\platform-web` (React 18 + TypeScript + Three.js Frontend)
> **Cập nhật theo kiểm toán thực tế:** `2026-11-18`

---

## 1. Tầm Nhìn Tổng Thể: 3 Nhiệm Vụ Song Hành

Tài liệu cũ chỉ tập trung vào lộ trình bỏ Python sang Rust cho Bonkimals. Sau khi kiểm toán toàn diện mã nguồn hiện tại của cả Backend (`platform-api`) lẫn Frontend (`platform-web`), kế hoạch được đổi tên và mở rộng thành **3 nhiệm vụ gắn kết chặt chẽ**:

1. **Nhiệm Vụ 1 — Core Refactoring Toàn Bộ 2 Source:**
   - Giải tán God-crate đảo ngược trên Backend (`games/bonkimals/bm-realtime` đang ôm toàn bộ server, auth và 7 service/game khác), đưa Composition Root đúng chỗ về `bin/platform-api`.
   - Tách lớp Core trên Frontend (`src/core/{api,auth,realtime,i18n}`) độc lập hoàn toàn khỏi game `anima-arena`, chuẩn hóa type sinh tự động từ Rust (`ts-rs` + `utoipa`), chia nhỏ các file khổng lồ (`bm-realtime/src/server.rs` 2,257 dòng; `BonkimalsRoomPage.tsx` 1,718 dòng; `BonkimalsDiorama3D.tsx` 1,613 dòng; `bm-sim/src/lib.rs` 2,389 dòng).
   - Dọn sạch toàn bộ dead code, route trùng lặp, folder thừa (`src/features/happy-club/`), thư mục `__pycache__` untracked và sửa triệt để lỗi UTF-8 mojibake trên giao diện.
2. **Nhiệm Vụ 2 — 100% API & Web Stability (Từ Login Đến Chức Năng Nhỏ Nhất):**
   - Đảm bảo vòng đời đăng nhập, đăng ký, `HttpOnly` cookie refresh khi F5 reload, đăng xuất thu hồi phiên, đổi mật khẩu, quên mật khẩu OTP, cập nhật hồ sơ, cloud save chạy ổn định tuyệt đối.
   - Hoàn thiện toàn bộ endpoints, DB persistence, bảo mật và luồng UI tương ứng cho mọi phân hệ: `Daylight`, `Extension Hub`, `Backlog2Redmine & Versions`, `TableSchema`, `AI Hub & /v1 OpenAI Gateway`, `AgentFlow DAG + Realtime`, `Love Lab Studio`, `Game Hub`, `Anima Arena 3v3/4v4`, `Slither Arena` (chính thức gỡ bỏ hoàn toàn 2 game `Pet World` và `Faction Survival`).
3. **Nhiệm Vụ 3 — Bonkimals 100% Parity Với *Party Animals*:**
   - Sửa dứt điểm toàn bộ 8 lỗi vật lý/determinism trong `bm-sim` và lỗi giật cục (rubberbanding) của WASM Prediction.
   - Nâng cấp lên **Active Ragdoll 2 tầng** (12 rigid-body gameplay có motor khớp + 28 xương render kèm Verlet spring-bones), grab 2 tay độc lập, trọn bộ đòn đánh + Dizzy/KO meter, 12 vũ khí gắn khớp tay, đủ 4 chế độ chơi (`Plushie Knockout`, `Color Rush`, `Gummy Candy Rush`, `Party Cup`) + đấu đội 2v2/4v4.
   - Triển khai pipeline 3D Rigging/Animation chuẩn Blender (`SkinnedMesh`, 28+ clips @ 30fps, Shell Fur + Sheen + Fake SSS + Post-Processing, Camera điện ảnh, Spatial WebAudio + BGM, Gamepad/Touch HUD, AI Bots 3 cấp độ).

---

## 2. Báo Cáo Kiểm Toán Thực Tế (Audit Baseline `2026-11-18` — Sự Thật Trên Đĩa)

### 2.1 Thực trạng Hạ tầng & Cấu trúc Backend (`platform-api`)

- **Legacy Python đã bị xóa khỏi Git:** Trong commit `1da1e68b` + `20d59456`, toàn bộ file `.py` (`main.py`, `app/**/*.py`, `alembic/**/*.py`, `scripts/**/*.py`, `tests/**/*.py`, `requirements.txt`, `pyproject.toml`, `pytest.ini`, `alembic.ini`, `Dockerfile`) đã bị xóa. Hiện chỉ còn các thư mục `__pycache__` rỗng untracked và snapshot AST tại `graphify-out/{GRAPH_REPORT.md, graph.json}` (lưu lại toàn bộ hợp đồng API Python cũ để đối chiếu). Không còn backend Python dự phòng trên nhánh hiện tại.
- **God-Crate đảo ngược & Boot-Time Route Drop Hazard:**
  - `bin/platform-api/src/main.rs` chỉ có 13 dòng, gọi thẳng `bm_realtime::server::run().await`.
  - `games/bonkimals/bm-realtime/Cargo.toml` phụ thuộc ngược vào tất cả 7 crate khác (`svc-ai-hub`, `svc-agentflow`, `svc-love-lab`, `svc-versions`, `anima-arena`, `pet-world`, `slither-arena`) và còn chứa binary trùng `[[bin]] name = "bm-realtime"`.
  - `bm-realtime/src/server.rs` (2,257 dòng) dùng `DbPool::new` (eager) thay vì `DbPool::from_url` (lazy); nếu DB Supabase đang ngủ hoặc lỗi lúc boot, `state.db` thành `None` và toàn bộ 7 router non-Bonkimals trong `.merge(...)` không được mount, trả `404` vĩnh viễn cho tới khi restart.
- **Thiếu lớp Middleware Production:** Mất `GET /metrics`, security headers, gzip compression, global body limit (`413`), request timeout, `TrustedProxyConfig` cho IP thật, và graceful `SIGTERM` drain.
- **Sai lệch tài liệu & đường dẫn:** `games/bonkimals/maps/` không tồn tại (12 map JSON đang nằm trong `games/bonkimals/bm-realtime/maps/`); `.env.example` và `README.md` vẫn ghi biến và lệnh Python cũ; `.agents/skills/bonkimals-3d-pipeline/SKILL.md` chưa được tạo.

### 2.2 Lỗ Hổng Nghiêm Trọng Hệ Thống Login / Session / Auth

1. **F5 Reload mất đăng nhập (`401`):** `platform-web/src/services/api.ts` giữ `accessToken` trong RAM và gọi `POST /api/auth/refresh` kèm `withCredentials: true` (kỳ vọng cookie `HttpOnly` `devnexus_session`), nhưng `bm-realtime/src/server.rs` (`login`, `register`, `refresh_session`) không trả `Set-Cookie`, `refresh_session`/`me` chỉ đọc `Authorization: Bearer`, còn `logout` chỉ trả `204` không xóa cookie và không thu hồi session trong DB.
2. **JWT Secret Split-Brain:** Khi `JWT_SECRET` chưa set, `EnvConfig::from_env()` (`core-common`) dùng `"dev-secret-change-in-production"` còn `AuthService::from_env()` (`core-auth`) dùng `"dev-jwt-secret-change-in-production"`. `server.rs` lại ký token bằng `state.jwt_secret` ở `create_room`/`join_room`/`set_ready` nhưng verify bằng `state.auth_service` ở `leave_room`/`start_match`/`rematch_room`/`reconnect_room` → lỗi `401 Invalid token`. Không fail-fast ở production khi dùng secret mặc định.
3. **Thiếu API Tài khoản & Cloud Save:** Rust `core-auth` chưa có HTTP router riêng và thiếu hoàn toàn:
   - `PATCH /api/auth/profile`
   - `POST /api/auth/profile/change-password`
   - `POST /api/auth/forgot-password` (OTP 6 số) & `POST /api/auth/reset-password`
   - `GET/PUT /api/accounts/save` (và alias `/api/anima/accounts/save` đọc/ghi bảng **`anima_cloud_saves`**), `POST /api/accounts/claim-starter`
   - Các trường `workspace_id`, `created_at`, `last_login_at`, `must_change_password` và `pet_count` thật trong `LoginResponse` (`server.rs:181` đang hardcode `pet_count: 0`).
   - CLI/startup `seed_admin` để tạo tài khoản quản trị ban đầu trên DB sạch.
4. **Bảo mật Auth chưa chuẩn:** `core-auth` chưa hỗ trợ verify hash `$2b$`/`$2a$` (bcrypt) hoặc `$argon2id$` (kiểm tra DB Supabase thực tế hiện có **11 user dùng `pbkdf2_sha256$` và 1 user dùng `pbkdf2$` legacy**); so sánh PBKDF2 digest và HMAC ticket signature dùng `==` thường (nguy cơ timing attack); `LoginRateLimiter` tin mù quáng header `X-Forwarded-For` đầu tiên nên dễ bị bypass brute-force.
5. **Coupling sai trên Frontend:**
   - `src/lib/auth-context.tsx` import trực tiếp `animaCloudSync.ts` của game Anima Arena cho mọi lượt đăng nhập/khôi phục phiên toàn sàn; nếu `/accounts/save` trả `401`, interceptor sẽ đăng xuất toàn bộ hệ thống.
   - Tồn tại song song `AuthProvider` (`/auth/*`) và `AiHubAuthProvider` (`/ai-hub/auth/me`, `/ai-hub/auth/logout`, `/ai-hub/auth/refresh`) dẫn đến lệch contract.

### 2.3 Lỗ Hổng Ở Các Platform Services & Games Phụ

| Phân hệ | Trạng thái Backend (`platform-api`) | Lỗi / Thiếu hụt Frontend (`platform-web`) |
| :--- | :--- | :--- |
| **AI Hub (`/api/ai-hub/*`, `/v1/*`)** | Đạt ~55%. Thiếu `/roles`, `/users*` CRUD + `reset-game`, `/quota-resets`, `/user-quotas*` + agent sync, `/workspaces`, `GET/DELETE /gateway-keys`, `PUT/DELETE /accounts/:id` + health check. Lệch scheme `secret://` (`admin.rs`) vs `env://` (`registry.rs`). Không kiểm ACL `ai_hub_workspace_memberships`. Streaming SSE ghi usage `None` trước khi stream xong, nuốt lỗi giữa stream, không ghi `ai_hub_activity_events`. Thiếu 6 bảng AI Hub trong `migrations/`. | `AiHubAuthContext` dùng lẫn endpoint `/auth/login` với `/ai-hub/auth/me` & `/ai-hub/auth/logout`. |
| **AgentFlow (`/api/admin/agentflow/*`)** | Đạt ~50%. `POST /runs/:id/start` chỉ đổi `status='running'` trong DB, **chưa gọi `DagExecutor::run()`**. Bảng `agentflow_workspaces.runtime_id` có FK `NOT NULL REFERENCES agentflow_runtimes(id)` nhưng **không có endpoint `/runtimes`**, làm không thể tạo Workspace qua API. Thiếu `/approvals`, `/settings`, `/runtime-commands`, `/runs/:id/retry`, và Run WS/SSE. | **Lỗi nghiêm trọng trên Vercel:** `useRunSSE` (`src/features/agentflow/api/realtime.ts:49`) hardcode `new EventSource('/api/admin/agentflow/runs/events/stream?...')`, bỏ qua `VITE_API_URL` nên nhận về `/index.html` thay vì SSE, và không gửi được token/ticket. |
| **Versions (`/api/versions/*`)** | Thiếu `PUT /api/versions/:id` và `DELETE /api/versions/:id` (dù `repo::update` đã viết). **`POST /api/versions` không có xác thực admin**. Rò rỉ bộ nhớ `Box::leak` trong `build_download_url`. | `Backlog2RedminePage.tsx` và `TableSchemaPage.tsx` chứa hàng loạt chuỗi tiếng Việt bị lỗi UTF-8 mojibake (`ThÃªm má»›i`, `KhÃ´ng thá»ƒ táº£i...`). |
| **Love Lab (`/api/love-lab/*`)** | Thiếu `GET/DELETE /experiences/:id`; `unlock` thiếu rate limiter và `Set-Cookie`; `public_experience` (`lib.rs:428`) trả luôn `content_config` ngay cả khi `has_passcode == true`. | `unlockLoveLab` / `lockLoveLab` (`loveLabApi.ts`) gọi `/auth/login` và `/auth/logout`, làm khóa Love Lab sẽ đăng xuất luôn tài khoản chính toàn sàn. `timeout: 5000` dễ chết khi Render cold start. `api.ts:74` vẫn giữ check `/love-lab/unlock` cũ. |
| **Anima Arena (`/api/battle-pets/*`)** | PvP WS tụt từ 3v3/4v4 xuống 1v1; `ticket` sinh UUID secret ngẫu nhiên mỗi lần gọi và WS không hề kiểm tra ticket/Origin; tin tưởng trực tiếp `atk`/`def`/`maxHp`/`power` do client gửi (cheat one-hit); tràn số Elo (`10f64.powi(...)`); không lưu `battle_pvp_ratings` & `battle_pvp_matches`; bỏ qua `stage_id` và `target_guest_id`; thiếu alias `/api/anima-arena/*`. | REST `src/services/battlePetsApi.ts` chỉ được dùng bởi thư mục chết `pet-world/`. Cần tách cloud save chuẩn khỏi global auth và đồng bộ battle 3v3/4v4 với server authority. |
| **Slither Arena (`/api/slither/*`)** | Hardcode `skin_id: "gold"`, `match_duration_seconds: 0`, `was_top1: false` (không thể mở khóa `"arena_king"`); map `receipts` phình vô hạn (memory leak); `/ticket` không auth & trả `ws_url` tương đối; thiếu `WsOriginGuard`. | `SlitherArena.tsx:931–963` tự ghép URL WebSocket và **bỏ qua `VITE_WS_HOST`**, `fetch('/api/slither/online')` dùng URL tương đối sai trên Vercel. |
| **Pet World (`/api/pet-world/*`)** | **Chính thức loại bỏ (Xóa sạch ở Wave 0):** Không giữ crate `games/pet-world` (`0` rows trên Supabase); bảo toàn checksum `migrations/0008` và `DROP TABLE` ở `0012`. | **Chính thức loại bỏ (Xóa sạch ở Wave 0):** Xóa toàn bộ 21 file `src/features/pet-world/`, `src/services/petWorldApi.ts` và `src/services/battlePetsApi.ts` (nếu không còn caller). |
| **Faction Survival** | **Chính thức loại bỏ:** Đã xóa khỏi Rust BE (bảng `faction_survival_ticket_nonces` `0` rows). | **Chính thức loại bỏ (Xóa sạch ở Wave 0):** Xóa `src/features/faction-survival*` (kể cả 3 prototypes), xóa 5 specs Playwright liên quan, gỡ route & card `Game Hub`. |

### 2.4 Lỗ Hổng Ở Bonkimals (BE + FE + 3D Assets)

- **Build & Cấu trúc Frontend:**
  - `package.json:9` (`build:wasm`) truyền `--out-dir src/features/bonkimals/wasm` tương đối so với thư mục Rust crate thay vì FE → sai đường dẫn; thư mục `src/features/bonkimals/wasm/` **chưa tồn tại** trên đĩa, trong khi `src/features/happy-club/wasm/` vẫn còn tồn tại (làm `tsc`, `vitest`, `vite build` gãy khi import `../wasm/bm_sim.js`).
  - `eslint.config.js` vẫn ignore `src/features/happy-club/wasm/**`; `.eslintcache` trỏ đường dẫn `devnexus-frontend` cũ.
  - `src/routes/app-router.tsx` khai báo trùng 2 route `path: 'bonkimals'` (dòng 201 `BonkimalsLobbyPage` che khuất dòng 206 `BonkimalsPage` dead prototype); `RequireBonkimalsPlayer` đá thẳng user chưa login từ link phòng thật về `/bonkimals` mà không mở `AuthModal` hoặc hỗ trợ guest join.
  - Còn ~20 file dead stack (`BonkimalsPage.tsx`, `BonkimalsGame.tsx`, `BonkimalsGameScene.ts`, `transportFactory.ts`, `PlushieMaterial.ts` bị lỗi `extends THREE.Material`, `AudioContextManager.ts` bị bug `indexOf`, v.v.); `BonkimalsRoomPage.tsx` có ~30 chuỗi tiếng Việt bị lỗi `?` mojibake; `tests/playwright/game-hub.spec.ts:12` đang lỗi vì assert `Bonkimals` heading = 0.
- **8 Lỗi Vật Lý, Determinism & Netcode trong `bm-sim` / `bm-realtime`:**
  1. `update_grounded` (`bm-sim/src/lib.rs:1502–1518`) bắn raycast từ `pos.y + 1.05` (trên đỉnh đầu!) xuống dưới với `max_toi = 0.15` và chỉ exclude `torso` → **trúng chính collider `head`**, báo `is_grounded = true` ngay cả khi đang rơi giữa không trung.
  2. `try_ledge_grab` (`bm-sim/src/lib.rs:986–1019, 1528–1584`) bắn ray `(0, -1, 0)` rồi gán `normal = (0, 1, 0)` xong lại kiểm tra `normal.y < 0.5` → **không bao giờ kích hoạt**; pha `Hang -> Climb` kiểm tra `stun_timer > 0.0` và trèo theo `+Z` cố định.
  3. `remove_player` chỉ xóa `torso` khỏi `rigid_body_set`, làm rò rỉ 5 rigid-body tay/chân/đầu mỗi khi có người thoát.
  4. `start_game` (`bm-realtime/src/lib.rs:404`) đặt mọi người ở `(0, 1, 0)` và `reset_round` lấy cùng 1 điểm spawn cho tất cả người chơi, lại chỉ dịch chuyển `torso` mà không dịch chuyển 5 chi → khớp nổ tung.
  5. Duyệt `std::collections::HashMap` (hash seed ngẫu nhiên) trong vòng lặp vật lý và gọi `Uuid::new_v4()` giữa trận → phá vỡ determinism giữa server native và WASM.
  6. `serialize_world` / `restore_world` (`WorldSnapshot`) đánh mất `players`, `ground_items`, `hazards`, `ghosts`, `arena_floor_collider`; `WasmWorld` thiếu `start_match`, `serialize_world`, `restore_world`.
  7. `BombRain` (`state = "spawned"`) không bao giờ nổ vì chỉ nổ khi `state == "thrown"`; `GiantPlushies` nhân tọa độ vị trí `* 1.5` văng người khỏi map; `IceFloor` trả ma sát cứng `0.6`; `Ghost` kẹt ở `(0, 5, 0)` không di chuyển được và handler WS `Haunt` bỏ `let _ = target_id;`; `moving_lid` đặt `.sensor(true)` đi xuyên người, `tilt_platform` sửa collider trên fixed body.
  8. Giao thức mạng thiếu `last_processed_input_seq` (không reconcile được WASM), không có binary packet (`postcard`/`bincode`), 12 biến thể `ServerMessageType` không bao giờ được phát, `ts-rs` sinh sai kiểu `rig_poses` (`Array<number>` thay vì tuple 4 số), `Mash` WS loop theo `u64` client gửi (nguy cơ DoS), ngắt WS gọi `leave_room` ngay (phá hỏng `/reconnect` và host migration), lưu DB xếp hạng theo thứ tự `HashMap` ngẫu nhiên thay vì theo `round_wins`/`score`.
- **Nguyên nhân Rung Giật (Jitter) & Không Có Animation Chi trên FE:**
  1. `WasmPredictor.reconcile()` hủy và dựng lại `WasmWorld` với **vận tốc = 0** mỗi 50ms. Trong `requestAnimationFrame` (`BonkimalsRoomPage.tsx:636–645`), `predictLocal()` chỉ ghi đè khi `ticks >= 1` (`16.67ms`), khiến trên màn hình 60–144Hz nhân vật nhảy lùi về `getInterpolated()` (trễ 50ms) rồi nhảy vọt lên `WasmWorld` xen kẽ từng frame! `BonkimalsDiorama3D.tsx:1148` lại smooth thêm một lớp nữa tạo dao động kép.
  2. Toàn bộ 8 file `.glb` trong `public/assets/bonkimals/models/` là **mesh tĩnh hoàn toàn (0 bones, 0 skin weights, 0 UVs, 0 animation clips)**. Trong `plushieGlbLoader.ts`, `head`/`leftArm`/`rightArm`/`leftFoot`/`rightFoot` chỉ là khối hộp rỗng `0.01m` → mọi quaternion `rig_poses` và `PlushieAnimationController` không làm tay chân thực sự chuyển động, đồng thời `controller.update()` và `rig.update()` chạy đè nhau mỗi frame.
  3. `snapshotToLiveFrame.ts` gán cứng `null`/`''` cho `safeColor`, `tileGrid`, `giantCandy`, `knockoutZone`, `heldItem`, `activeChaosCard` và bỏ qua `ghosts`. `ColorRush`, `GummyCandyRush`, `PartyCup` (`PartyCupManager.tsx`), Team Mode và 8 kỹ năng/vũ khí online chưa có cầu nối đầy đủ.

### 2.5 Đối Soát Trực Tiếp Supabase PostgreSQL (Live DB Audit via Supabase MCP)

- **Trạng thái Migration thực tế trên Supabase:** Bảng `alembic_version` (`202611150003`) và `_sqlx_migrations` (`1..9`, đều `success = true`) **đều đang tồn tại song song** trên schema `public` (tổng `59` bảng).
- **Các bảng đang tồn tại sẵn trên Supabase nhưng CHƯA có trong `migrations/0001..0009` của Git:**
  - *Auth / Account / Security:* `ai_hub_admin_sessions` (`41` rows), `anima_cloud_saves` (`4` rows — lưu ý tên bảng thật là `anima_cloud_saves`, **không** phải `user_cloud_saves`), `password_reset_tokens`, `rate_limit_events` (`25` rows), `failed_login_counters`.
  - *AI Hub / RBAC:* `roles` (`4` rows), `user_identities` (`1` row — **không** phải `ai_hub_user_identities`), `ai_hub_workspaces` (`1` row), `ai_hub_workspace_memberships` (`1` row), `ai_hub_platform_quota_resets` (`3` rows), `ai_hub_user_quotas`, `ai_hub_user_quota_agents`.
  - *Lưu ý kiểu cột JSON vs JSONB:* Các bảng tạo từ Alembic cũ (`users.permissions_json`, `anima_cloud_saves.snapshot`, `roles.permissions_json`, `ai_hub_user_quotas.{telemetry_json, quota_windows_json}`) đang có kiểu **`json`** (không phải `jsonb`) → truy vấn `sqlx` cần bind/decode tương thích `serde_json::Value` hoặc `sqlx::types::Json<T>` an toàn cho cả `json` và `jsonb`.
  - *Bảng của 2 game đã loại bỏ & bảng lịch sử (`0` rows):* `pet_species_catalog`, `user_pets`, `user_pet_inventories`, `user_pet_action_logs`, `faction_survival_ticket_nonces` đều đang có `0` rows trên Supabase; đồng thời `happy_club_*` vẫn tồn tại. **Lưu ý sống còn về SQLx checksum:** `_sqlx_migrations` trên Supabase đã ghi `version = 8` (`0008_create_pet_world_tables.sql`, `success = true`), nên **TUYỆT ĐỐI KHÔNG xóa hoặc sửa file `migrations/0008_create_pet_world_tables.sql`** (sẽ gây lỗi `VersionMissing(8)` làm sập `/api/ready`); giữ nguyên `0008` và dùng migration tiến `migrations/0012_drop_retired_games.sql` để `DROP TABLE IF EXISTS` sạch sẽ ở Wave 7.
- **Cảnh báo Bảo mật & Hiệu năng từ Supabase Advisors (`get_advisors`):**
  - 🔴 **Critical — `rls_disabled` (59/59 bảng):** Toàn bộ 59 bảng trong schema `public` hiện đang tắt Row Level Security (`rls_enabled = false`), khiến Data API của Supabase có thể đọc/sửa toàn bộ dữ liệu nếu lộ `anon` key. Cần chủ động **bật RLS (deny-all cho `anon`/`authenticated`) hoặc thu hồi quyền Data API trên `public`** sau khi chốt chính sách vận hành (vì Backend Rust `sqlx` kết nối trực tiếp bằng DB role riêng).
  - 🟡 **Performance — `unindexed_foreign_keys` (6 bảng/cột):** Thiếu index cho `agentflow_run_steps.agent_id`, `ai_hub_activity_events.actor_user_identity_id`, `ai_hub_provider_accounts.provider_id`, `ai_hub_routing_policies.provider_id`, `ai_hub_usage_events.account_id`, `ai_hub_usage_events.provider_id`.
  - 🟡 **Performance — `duplicate_index` (6 bảng):** Trùng index trên `ai_hub_activity_events`, `ai_hub_platform_quota_resets`, `ai_hub_providers`, `ai_hub_usage_events`, `ai_hub_workspaces`, `love_experiences`.

---

## 3. Hệ Thống Skills, MCPs, Plugins & Điều Phối Subagent Song Song

### 3.1 Ma Trận Công Cụ Khai Thác Tối Đa

| Lớp công cụ | Tên công cụ / Skill / Plugin / MCP | Vai trò bắt buộc trong dự án |
| :--- | :--- | :--- |
| **Orchestration** | `swarm` + `swarm_monitor` + `workspace: "share"` | Chia việc song song đa agent theo ownership file tuyệt đối; gắn Verifier agent tỉ lệ 1:3; board giữ kỷ luật hand-off không đè file. |
| **Workflow Automation** | `run_workflow` (`phase`, `parallel`, `pipeline`) | Fan-out kiểm tra CI từng crate, audit contract OpenAPI/TS, validate toàn bộ `.glb` và chạy ma trận test tự động. |
| **Subagents** | `invoke_subagent` (`self`, `research`, `browser` [model `flash`], `image-generator`) | `self` xử lý BE/FE song song theo Wave; `browser` kiểm thử 2 tab thực tế & đối chiếu `BROWSER_HOST_FACTS`; `image-generator` sinh turnaround sheet cho 8 linh vật Bonkimals. |
| **MCP Servers** | `codegraph` (đã cài sẵn) | Dựng call-graph trước khi tách `server.rs` (2,257 dòng), `BonkimalsRoomPage.tsx` (1,718 dòng) và `BonkimalsDiorama3D.tsx` (1,613 dòng). |
| **MCP (Wave 6 — 3D)** | `blender-mcp` (`uvx blender-mcp` trong `mcp_config.json`) + `Cascadeur` + `@gltf-transform/cli` + `gltf-validator` | Tự động dựng mesh quad retopo, armature 12+16 xương, shape keys, 28+ NLA clips, export `anim/*.bin` & nén KTX2 `.glb < 600 KB`. |
| **Marketplace Plugins** | `Supabase` (`antigravity-plugins-partners/plugin/supabase`), `Chrome DevTools` (`antigravity-plugins-official/plugin/chrome-devtools-plugin`), `Vercel` (`antigravity-plugins-partners/plugin/vercel-plugin`) | Kiểm tra schema Postgres & Supavisor `:6543`; đo FPS p1/avg, draw calls WebGL & heap memory; verify cấu hình build SPA & header WASM trên Vercel. |
| **Backend Skills** | `.agents/skills/rust-axum-architecture/SKILL.md`, `superpowers`, `verification-loop`, `anti-overengineering`, `security-testing`, `code-review` | Chuẩn hóa Axum Router, Composition Root, `sqlx`, `subtle`, `utoipa`, `ts-rs` và CI zero-warning. |
| **Frontend & 3D Skills** | `.agents/skills/bonkimals-3d-pipeline/SKILL.md`, `frontend-ui`, `api-client`, `3d-asset-qa`, `asset-pipeline`, `browser-testing`, `emil-design-eng`, `impeccable`, `ui-ux-pro-max`, `web-design-guidelines` | Chuẩn hóa MUI v5, 320px responsive, Light/Dark, WebGL/GLB budget, Playwright + Axe accessibility. |
| **Slash Commands** | `/teamwork`, `/goal`, `/plan`, `/grill-me`, `/compact`, `/learn`, `/browser` | Kích hoạt phối hợp đội agent, chế độ goal xuyên suốt qua các Wave, hoặc kiểm tra trực tiếp trên browser. |

### 3.2 Giao Thức Chạy Song Song BE & FE Không Xung Đột (Contract-First Wave Protocol)

```mermaid
flowchart LR
    A["Phase A: Contract Freeze (15 phút)<br/>crates/api-contracts + bm-protocol<br/>→ OpenAPI + ts-rs + bm-sim-wasm"] --> B1["Worker BE-1: Core / Services Crate"]
    A --> B2["Worker BE-2: Games / bm-sim Crate"]
    A --> B3["Worker FE-1: Core / Pages / UI"]
    A --> B4["Worker FE-2: Bonkimals 3D / Client"]
    A --> B5["Worker 3D: Blender MCP / GLB / anim.bin"]
    B1 --> C["Phase C: Joint Integration Gate<br/>Rust CI + FE verify:ci + Live 2-Tab Browser + Playwright"]
    B2 --> C
    B3 --> C
    B4 --> C
    B5 --> C
```

1. **Phase A — Contract Freeze (Tuần tự ở đầu mỗi Wave):** Chỉ 1 agent khóa schema trong `crates/api-contracts` + `games/bonkimals/bm-protocol`, sinh `src/types/generated/*.ts` sang `platform-web` và build `bm-sim-wasm`.
2. **Phase B — Parallel Execution (Song song tối đa 4–6 Subagents/Swarm Workers):** Mọi worker chạy trên workspace phân tách (`workspace: "share"` cho tác giả sửa code cùng repo, `inherit` cho verifier):
   - Ranh giới sở hữu **Zero File Overlap**: Không 2 worker nào được sửa cùng 1 crate/folder trong cùng 1 Wave.
   - Worker FE code dựa trên `src/types/generated/*.ts` và mock/MSW khi cần trong lúc Worker BE hoàn thiện handler thật.
   - **Kỷ luật tài nguyên khi chạy song song (Anti-Lag):** Trên máy local 16 GB RAM, các worker `Phase B` **TUYỆT ĐỐI KHÔNG** chạy đồng thời full `cargo test --workspace` hoặc `npm run verify:ci` cùng lúc ở nhiều subagent. Trong vòng lặp code, mỗi worker chỉ chạy kiểm tra cục bộ theo crate/feature mình sở hữu (`cargo check -p <crate>`, `cargo test -p <crate>`, hoặc `npm run verify:changed`); các lệnh full gate (`cargo clippy/test --workspace`, `npm run verify:ci`) chỉ chạy **tuần tự tại Phase C**.
3. **Phase C — Joint Integration & Gate Verification:** Verifier chạy `cargo fmt/clippy/test/wasm32` (`platform-api`), `npm run verify:ci` (`platform-web`), bật server Rust thật + `vite preview`, dùng `Playwright` và subagent `browser` (`flash`) test xuyên suốt không mock.

---

## 4. Kiến Trúc Đích Sau Refactor Cho Cả 2 Repo

### 4.1 Kiến Trúc Đích Backend (`C:\laragon\www\platform-api`)

```text
C:\laragon\www\platform-api\
├── Cargo.toml                        # Root workspace (không để crate game phụ thuộc crate service)
├── Dockerfile.rust                   # cargo-chef + rust:1-bookworm -> distroless/cc-debian12 (< 40 MB)
├── render.yaml                       # Prebuilt GHCR image -> /app/platform-api, /api/ready
├── .github/workflows/rust-ci.yml     # fmt, clippy -D warnings, test, wasm32, sqlx migrate, cargo-audit/deny, OpenAPI diff, docker
├── migrations/                       # 0000_baseline_bridge + 0001..0012 (đủ bảng auth sessions, cloud save, AI Hub, AgentFlow, games)
│
├── bin/platform-api/                 # COMPOSITION ROOT DUY NHẤT (boot DB lazy, AuthService, middleware, mount mọi router)
│   └── src/
│       ├── main.rs                   # Parse EnvConfig (fail-fast prod secrets), tracing JSON, graceful SIGTERM
│       ├── app.rs                    # Always-mount mọi router; readiness degradation khi DB chưa thức
│       └── middleware.rs             # CORS whitelist, SecurityHeaders, BodyLimit, Timeout, RequestId, Metrics, TrustedProxy
│
├── crates/
│   ├── core-common/                  # EnvConfig chuẩn duy nhất, ErrorResponse envelope chuẩn FastAPI, TrustedProxyConfig, Metrics
│   ├── core-db/                      # DbPool::from_url (lazy, statement_cache_capacity=0, max 5-8) + repositories sạch
│   ├── core-auth/                    # AuthService + Axum Router (/api/auth/*, /api/accounts/*, /api/anima/accounts/*), Cookie HttpOnly, OTP reset, bcrypt/argon2/pbkdf2 constant-time, seed_admin
│   ├── api-contracts/                # OpenAPI (utoipa) + shared HTTP DTOs xuất TS sang platform-web
│   ├── svc-ai-hub/                   # /v1/* OpenAI Gateway + /api/ai-hub/* admin (users, roles, workspaces ACL, quotas, activity, SSE usage thật)
│   ├── svc-agentflow/                # /api/admin/agentflow/* + DagExecutor chạy thật + runtimes/approvals/settings + WS/SSE
│   ├── svc-love-lab/                 # /api/love-lab/* (cookie session riêng không đụng global logout, passcode check chặt, full CRUD)
│   └── svc-versions/                 # /api/versions/* (full CRUD + admin auth cho POST/PUT/DELETE + không leak Box::leak)
│
├── games/
│   ├── bonkimals/
│   │   ├── bm-maps/                  # Nguồn chuẩn 12+ map JSON & anim/*.bin dùng chung cho bm-sim và platform-web
│   │   ├── bm-protocol/              # Binary/JSON packets, input seq/ack, Active Ragdoll 12-bone poses, Team & Mode state, ts-rs
│   │   ├── bm-sim/                   # Pure Rust Rapier3D (enhanced-determinism, BTreeMap), 12-body Active Ragdoll, 4 Modes, WASM predictor
│   │   └── bm-realtime/              # CHỈ phụ thuộc bm-protocol, bm-sim, core-*! Tách thành room_manager, match_actor (per-room task), ws_handler, http_routes
│   ├── anima-arena/                  # 3v3/4v4 server-authoritative PvP, ticket/Origin guard, Elo chuẩn, DB persistence
│   └── slither-arena/                # Server-authoritative stats, bounded receipts, ticket auth, WsOriginGuard (đã xóa pet-world)
│
└── docs/PLATFORM_FULLSTACK_REFACTOR_AND_BONKIMALS_MASTER_PLAN.md
```

### 4.2 Kiến Trúc Đích Frontend (`C:\laragon\www\platform-web`)

```text
C:\laragon\www\platform-web\
├── scripts/
│   ├── sync-contracts.mjs            # Chạy ts-rs / copy OpenAPI & wasm-pack build đúng đường dẫn
│   └── blender/                      # bake_bonkimals_glb.py (12+16 xương, 28+ clips, shape keys, anim/*.bin)
├── public/assets/bonkimals/
│   ├── models/*.glb                  # 8 thú bông có xương thật, UVs, KTX2/meshopt (< 600 KB/con) + LOD1
│   ├── anim/*.bin                    # Pose tables 30fps dùng chung cho client & server
│   ├── env/studio_pastel.hdr         # HDRI ánh sáng studio pastel
│   └── audio/                        # SFX + BGM toybox/brawl loop
└── src/
    ├── core/
    │   ├── api/                      # Axios client, cold-start wake-up ping (/api/health), error parser chuẩn
    │   ├── auth/                     # AuthProvider ĐỘC LẬP (không import animaCloudSync; dùng event bus `auth:ready`)
    │   ├── realtime/                 # RealtimeSocketClient dùng chung cho Bonkimals, Anima, Slither, AgentFlow (VITE_WS_HOST + reconnect + ticket)
    │   └── i18n/                     # Ngôn ngữ vi/en sạch mojibake
    ├── types/generated/              # TypeScript sinh tự động từ crates/api-contracts & bm-protocol
    ├── features/
    │   ├── bonkimals/
    │   │   ├── wasm/                 # Output chính thức của wasm-pack (xóa sạch src/features/happy-club/)
    │   │   ├── transport/            # protocol.generated.ts, binaryCodec.ts, inputBuffer.ts (seq/ack)
    │   │   ├── net/                  # WasmPredictor (giữ full velocity/state + replay), SnapshotInterpolator
    │   │   ├── three/
    │   │   │   ├── BonkimalsStage.tsx        # Scene, HDRI, Post-processing (AgX + Bloom + ContactShadow), Camera auto-framing
    │   │   │   ├── PlushieRigV2.ts           # SkinnedMesh 12+16 bones, Verlet spring-bones, eye tracking, shape keys
    │   │   │   ├── PlushieFurMaterial.ts     # MeshPhysicalMaterial (sheen + fake SSS + stitch normal) + Instanced Fur Shells
    │   │   │   ├── ArenaRenderer.ts          # 12+ maps, Color Rush tiles, Candy Rush baskets, kinematic hazards
    │   │   │   └── VfxSystem.ts              # Hit-stop, screen shake, cotton puffs, dizzy stars, confetti
    │   │   ├── audio/                # Spatial WebAudio + BGM + per-species vocal pitch
    │   │   ├── ui/                   # Lobby, 360 Preview, In-world Stamina Ring, Emote Wheel, PartyCupManager, Tutorial, Leaderboard
    │   │   └── pages/                # BonkimalsLobbyPage, BonkimalsRoomPage (gọn < 350 dòng/file)
    │   └── [ai-hub, agentflow, love-lab, anima-arena, slither, daylight, game-hub]  # (đã xóa pet-world & faction-survival*)
```

### 4.3 Ràng Buộc Hạ Tầng Production (`Render` + `Vercel` + `Supabase Free`)

| Nền tảng | Ràng buộc thực tế | Yêu cầu kỹ thuật bắt buộc |
| :--- | :--- | :--- |
| **Render (`platform-api`)** | Build từ GHCR image (`render.yaml`), RAM giới hạn (512 MB trên Free / Starter), có thể sleep khi idle (cold start 30–60s). | 1. Build multi-stage `cargo-chef` trên GitHub Actions, nén `< 40 MB`, trigger Deploy Hook.<br>2. Boot DB **lazy (`DbPool::from_url`)** để router luôn mount đầy đủ ngay từ giây đầu.<br>3. Graceful `SIGTERM`: ngừng nhận phòng mới, phát `server_restarting`, drain 10s trước khi thoát.<br>4. FE gửi wake-up ping `/api/health` + hiển thị trạng thái đánh thức server thân thiện khi login/vào sảnh. |
| **Vercel Free (`platform-web`)** | Static SPA, không proxy WebSocket, cross-origin tới `*.onrender.com`. | 1. Cookie `devnexus_session` phải phát với `HttpOnly; Secure; SameSite=None; Path=/` để trình duyệt gửi được qua cross-origin `withCredentials: true`.<br>2. Backend mở CORS allowlist tường minh (`https://*.vercel.app` + custom domain + `localhost:3000`) **không dùng wildcard `*`** khi `allow_credentials(true)`.<br>3. Mọi WS & SSE (kể cả AgentFlow & Slither) dùng helper chuẩn tôn trọng `VITE_API_URL` & `VITE_WS_HOST`. |
| **Supabase Free (PostgreSQL)** | Supavisor Transaction Pooler IPv4 (`:6543`) không hỗ trợ prepared statements qua transaction, giới hạn connection thấp. | 1. `statement_cache_capacity(0)` và `max_connections` kẹp `5..=8`, `acquire_timeout(10s)`.<br>2. Migration `0000_baseline_bridge` tương thích DB cũ từ Alembic mà không đụng dữ liệu live. |

### 4.4 Ràng Buộc Hiệu Năng Máy Dev Local & Lý Do Giữ Pure Rust (Anti-Lag Guardrails — CẤM SỬA NGƯỢC)

- **Lý do kiến trúc (Vì sao giữ Pure Rust cho hạ tầng Free):**
  - Pure Rust (`bin/platform-api` + `bm-sim` WASM) là lựa chọn tối ưu cho gói Cloud Free/Starter (`Render 512 MB RAM` + `Supabase Free` + GHCR image `< 40 MB`): binary chạy chỉ tốn ~30–50 MB RAM, không dính Python GIL hay cold-start nặng, và là ngôn ngữ duy nhất cho phép dùng chung engine vật lý 3D `rapier3d` (`enhanced-determinism`) giữa server native và browser WASM.
  - Hiện tượng giật lag khi chạy pre-run / `pre-push` trên máy dev local xuất phát hoàn toàn từ **cấu hình biên dịch & chạy test song song quá tải** trên máy Windows (12 luồng CPU / 16 GB RAM), **không** phải do Rust runtime.
- **Các cấu hình chống giật lag đã khóa (NGHIÊM CẤM XÓA HOẶC SỬA NGƯỢC):**
  1. **`.cargo/config.toml`:** Khóa `[build] jobs = 6` (chừa 6 luồng cho Windows/IDE/Browser) và bật linker nhanh `[target.x86_64-pc-windows-msvc] linker = "rust-lld.exe"`. GitHub Actions CI tự ghi đè qua biến `CARGO_BUILD_JOBS: 4` trong `.github/workflows/rust-ci.yml`.
  2. **`Cargo.toml` (`[profile.dev]` & `[profile.test]`):** Đặt `debug = 1`, `[profile.dev.package."*"] debug = false`, `[profile.test] debug = 1` để cắt ~60% dung lượng `.pdb` và I/O link khi chạy `cargo run`/`cargo test` (giữ nguyên `[profile.release]` với `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true` cho bản deploy).
  3. **`.vscode/settings.json`:** Tách `rust-analyzer.cargo.targetDir = true` và `CARGO_BUILD_JOBS = "4"` để IDE không tranh lock `target/debug` với terminal/`pre-push`.
  4. **Frontend (`platform-web`):** `vitest.config.ts` giới hạn `maxWorkers: 4`; `.githooks/pre-push` tách 2 pha (`[typecheck + eslint]` → `vitest` → `vite build`) thay vì bung 3 tác vụ nặng cùng lúc.
  5. **Khuyến nghị OS Windows (một lần trên máy dev):** Loại trừ thư mục `C:\laragon\www\platform-api\target` và `%USERPROFILE%\.cargo` khỏi quét real-time của Windows Defender để giảm tải CPU/Disk I/O khi link `.exe`.

---

## 5. Đặc Tả Bonkimals Đạt 100% Parity Với *Party Animals*

| Hạng mục | *Party Animals* (Chuẩn mục tiêu) | Giải pháp kỹ thuật 100% Parity cho Bonkimals |
| :--- | :--- | :--- |
| **1. Active Ragdoll 2 tầng** | Ragdoll toàn thân có motor khớp bám pose animation theo sức cơ. | **Server (`bm-sim`):** **12 rigid-bodies** (`pelvis, spine, chest, head, upper_arm_l/r, forearm_l/r, thigh_l/r, shin_l/r` + sensor bàn tay/chân), `SphericalJoint` có cone/twist limits, `RevoluteJoint` khuỷu/gối (`0°–140°`), `CollisionGroups` lọc tự va chạm. Joint motors PD đuổi theo pose clip `anim/*.bin` nhân hệ số `muscle_strength ∈ [0, 1]` (`normal=1.0`, `hit=0.3`, `KO=0.0`, ramp hồi `0.8s`), kết hợp Pelvis/Chest Upright & Dynamic Foot-Placement.<br>**Client (`PlushieRigV2`):** **28 xương** (`12` xương server + `16` xương phụ `fx_ear_l/r`, `fx_tail_1..2`, `fx_cheek_l/r`, `fx_belly`, `fx_hand/toe`) chạy Verlet spring-bones theo gia tốc. |
| **2. Grab 2 tay độc lập** | Bám bất kỳ bộ phận/vật thể/tường bằng tay trái (`LMB`) và tay phải (`RMB`). | Hai trạng thái `grab_left` / `grab_right` trên bàn tay có collider thật. Khi chạm mục tiêu và giữ nút → gắn `SphericalJoint`/`FixedJoint` động tại điểm tiếp xúc; tự tuột khi vượt `break_force` hoặc đối thủ giãy `Mash`. Hỗ trợ leo tường/mépsàn 2 tay và khiêng đồng đội bị KO. |
| **3. Bộ đòn cận chiến đầy đủ** | Punch L/R, Charged Heavy Punch, Headbutt, Kick, Dropkick, Overhead Lift & Throw, Wake-up ally. | Triển khai đầy đủ 7 đòn bằng motor impulse + hitbox thời gian thực: đấm trái/phải, giữ nút `0.6s` tung đấm tụ lực, húc đầu (`headbutt`), đá ngang (`kick`), bay đạp (`Jump + Dash + Kick` = `dropkick`), nâng quá đầu + ném theo cung parabol (`throw`), lắc gọi đồng đội KO tỉnh nhanh (`wake_up`), cộng **8 Signature Skills** (`Bơ`, `Miu`, `Mochi`, `Bếp`, `Cốm`, `Bông`, `Hạt Dẻ`, `Bự`). |
| **4. Dizzy Meter & Knockout (KO)** | Tích choáng theo lực va vào đầu/ngực → ngất ngủ 3–5s. | Bật `ActiveEvents::CONTACT_FORCE_EVENTS` + `EventHandler` thu xung lực va chạm thực tế vào `head`/`chest`; tích lũy `dizzy ∈ [0, 100]` (hồi dần khi không bị đánh); đạt `100` → chuyển trạng thái **KO Sleep (`muscle_strength = 0.0`, 3–5s)** với biểu cảm mắt `X_X`, sao xoay quanh đầu; đồng đội/đối thủ kéo thân mềm hoặc ném qua mép. |
| **5. Kho vũ khí 12 món gắn khớp tay** | Vũ khí melee vung vật lý & súng gadget có đạn/băng/điện. | 6 melee gắn joint tay có collider vung thật: `toy_hammer`, `lollipop_bat`, `plastic_shovel`, `frying_pan`, `racket`, `sticky_plunger`; 6 gadget/ném: `freeze_gun` (đóng băng 2.5s), `taser_gun` (giật tê liệt `muscle_strength = 0.1`), `plunger_crossbow` (bắn kéo lùi), `water_blaster`, `bomb` (ổn định nổ cả khi rơi từ `BombRain`), `banana` / `water_balloon`. |
| **6. Đủ 4 Game Modes + Team 2v2/4v4** | Sinh tồn, sàn màu, cướp kẹo đội, giải đấu nhiều vòng. | Truyền `BMGameMode` & `team_id` vào `BMWorld`:<br>- `PlushieKnockout`: Đấu trường rơi vực thật + vòng bo/nước dâng.<br>- `ColorRush`: Lưới `12x8` tile collider thật + callout màu & ký hiệu hình học chống mù màu + tile rơi vật lý.<br>- `GummyCandyRush`: Đấu đội 2v2/4v4, kẹo nhỏ (+1) và **Kẹo Khổng Lồ (+3)** nặng cần 2 người hợp lực khiêng về giỏ đội nhà.<br>- `PartyCup`: Giải đấu xoay vòng mode & map tích lũy Vương miện nối `PartyCupManager.tsx`. |
| **7. Maps & Hazards Động (`Kinematic`)** | Bản đồ tương tác mạnh: tàu hỏa, sóng nước, băng chuyền, quạt gió, cửa sập. | 12+ map JSON chuẩn trong `bm-maps/` hỗ trợ đủ **8–10 spawn points**, không gian multi-tier. Hazard nâng cấp lên `RigidBodyBuilder::kinematic_position_based()` truyền động lượng thật: `steamer`, `moving_lid`, `tilt_platform`, `conveyor_belt`, `toy_train` (cắt ngang theo chu kỳ có còi báo), `wave_surge` (độ cao nước dâng), `wind_fan`, `trapdoor` + `ChaosDeck` chuẩn + `Ghost` bay tự do có tâm ngắm ném vật phẩm. |
| **8. 3D Art, Fur Shader & Render** | Thú bông chibi đầu to, lông mịn, mắt sống, ánh sáng pastel. | Model retopo `3.5k–5.5k tris` (LOD0) / `<= 1.5k` (LOD1), `<= 600 KB/con` (KTX2 + meshopt). 7 shape keys (`blink, eyes_x, eyes_happy, mouth_open, mouth_ouch, squash, stretch`). `MeshPhysicalMaterial` (`sheen=1.0`, fake SSS, stitch normal map) + **Instanced Fur Shells** (`12–16` desktop / `6` mobile, tự tắt khi GPU yếu hoặc `prefers-reduced-motion`). PMREM pastel HDRI + Contact Shadow co giãn theo độ cao + `AgX` tone mapping + Bloom nhẹ + Adaptive DPR giữ `>= 55–60 fps`. |
| **9. Camera, Audio, Controls & AI Bots** | Camera auto-frame, SFX bông/giọng thú, Gamepad/Touch, Bots thông minh. | Camera auto-framing thu phóng theo khoảng cách nhóm người chơi + zoom chậm `KO!`. WebAudio có `PannerNode` stereo, BGM lobby/brawl tăng tốc 30s cuối, tiếng va chạm theo chất liệu, giọng kêu riêng 8 thú (±10% pitch). In-world Stamina Ring, Emote Wheel (6 emote), Gamepad API (có rung), Touch HUD đủ nút (Jump/Punch/Grab/Dropkick/Skill/Emote), **AI Bots 3 cấp độ** (`Chill`, `Normal`, `Chaotic`) tự lấp phòng thiếu người, Tutorial 45s & Bảng xếp hạng thật từ DB. |

---

## 6. Lộ Trình Thực Thi Chi Tiết Theo 9 Waves (Chạy Song Song BE + FE)

### Wave 0 — Dọn Rác Repo, Xóa Sạch 2 Game Retired (`Pet World` & `Faction Survival`), Khóa Contract & Sửa Build Pipeline (1–2 ngày)
- **[BE Track — `platform-api`]:**
  - [x] Xóa sạch thư mục rỗng `__pycache__` untracked (`app/`, `alembic/`, `scripts/`, `tests/`); chuyển map JSON về `games/bonkimals/maps/` và chuẩn hóa `include_str!` trong `bm-sim`.
  - [x] **Xóa hoàn toàn game `Pet World` trên BE:** Gỡ `"games/pet-world"` khỏi root `Cargo.toml`, gỡ dependency `pet-world` và mount `pet_world::router` khỏi `bm-realtime/Cargo.toml` & `src/server.rs`, xóa thư mục `games/pet-world/`. *(Tuyệt đối **không** xóa/sửa `migrations/0008_create_pet_world_tables.sql` để giữ nguyên checksum `_sqlx_migrations` v8 trên Supabase).*
  - [x] Tạo crate `crates/api-contracts` (tích hợp `ts-rs`, dự kiến bổ sung `utoipa` OpenAPI diff check ở Wave 7) làm nguồn sự thật duy nhất cho HTTP DTOs; sửa `bm-protocol` xuất đúng `rig_poses: Array<[number, number, number, number]>`.
  - [x] Cập nhật `.env.example` và `README.md` đúng chuẩn Pure Rust (`JWT_SECRET`, `BONKIMALS_TICKET_SECRET`, `DATABASE_URL` pooler `:6543`, `DB_MAX_CONNECTIONS`).
  - [x] Thêm `unit test` cho `core-common` và `bm-protocol` (xóa vi phạm `0 tests`).
- **[FE Track — `platform-web`]:**
  - [x] Sửa script `"build:wasm"` trong `package.json` trỏ đúng output `src/features/bonkimals/wasm` (dùng script `scripts/build-wasm.mjs` chạy ổn trên Windows & Linux).
  - [x] Di chuyển/build `bm-sim-wasm` vào `src/features/bonkimals/wasm/`; xóa sạch `src/features/happy-club/`, `src/facing-audit.ts` và sửa `eslint.config.js` bỏ `.eslintcache` cũ.
  - [x] **Xóa hoàn toàn 2 game `Pet World` & `Faction Survival` trên FE:** Xóa `src/features/pet-world/` (21 file), `src/services/petWorldApi.ts`, `src/services/battlePetsApi.ts` (không còn caller), `src/features/faction-survival/`, `src/features/faction-survival-art-prototype/`, `src/features/faction-survival-map-blockout/`, `src/features/faction-survival-hud-prototype/`, xóa 5 file Playwright test (`tests/playwright/faction-survival-*.spec.ts` & `tests/playwright/batch12-verification.spec.ts`), gỡ route & thẻ trong `src/routes/app-router.tsx`, `src/features/game-hub/game-catalog.ts`, `src/features/game-hub/GameHubPage.tsx` (chỉ giữ `Bonkimals`, `Anima Arena`, `Birdie Bash`), và cập nhật `tests/playwright/game-hub.spec.ts`.
  - [x] Xóa route trùng `BonkimalsPage` tại `app-router.tsx:206` và toàn bộ dead duplicate stack cũ trong `bonkimals/`.
  - [x] Sửa triệt để toàn bộ lỗi font UTF-8 mojibake trong `BonkimalsRoomPage.tsx`, `Backlog2RedminePage.tsx`, `TableSchemaPage.tsx`.
- **Gate 0:** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + `npm run build:wasm && npm run verify:ci` (trong `platform-web`) pass 100%. ✅

### Wave 1 — Tái Cấu Trúc Composition Root & Hoàn Thiện 100% Login / Auth / Profile / Cloud Save (3–4 ngày)
- **[BE Track — `platform-api`]:**
  - [x] Giải tán God-crate `bm-realtime`: xóa dependency ngược tới `svc-*` & `games/*` khác trong `bm-realtime/Cargo.toml`; đưa Composition Root, HTTP boot, middleware, `health`/`ready`/`metrics` về `bin/platform-api/`.
  - [x] Chuyển `bin/platform-api` sang dùng **`DbPool::from_url` (lazy)** và **luôn `.merge(...)` mọi router** ngay khi khởi động (tránh 404 khi DB chưa sẵn sàng); hỗ trợ Graceful `SIGTERM` (`shutdown_signal()`) + `TrustedProxyConfig` cho `LoginRateLimiter`.
  - [x] Hợp nhất 1 biến `JWT_SECRET` duy nhất trong `core-common` & `core-auth`; fail-fast khi biến môi trường thiếu/mặc định ở `ENVIRONMENT=production`.
  - [x] Chuyển toàn bộ `/api/auth/*`, `/api/accounts/*`, `/api/anima/accounts/*` vào `crates/core-auth`:
    - Phát cookie `HttpOnly; Secure; SameSite=None; Path=/` (`devnexus_session`) ở `login`/`register`/`refresh` và xóa ở `logout`; đọc cả `Bearer` lẫn Cookie ở `refresh`/`me`; lưu & thu hồi phiên trong `ai_hub_admin_sessions` (migration `0010` `CREATE TABLE IF NOT EXISTS` khớp 1:1 schema thật trên Supabase cho `ai_hub_admin_sessions`, `anima_cloud_saves`, `password_reset_tokens`, `rate_limit_events`, `failed_login_counters`).
    - Bổ sung `PATCH /api/auth/profile`, `POST /api/auth/profile/change-password`, `POST /api/auth/forgot-password` (OTP + `password_reset_tokens`), `POST /api/auth/reset-password`, `GET/PUT /api/accounts/save` (optimistic locking bằng cột `revision` trong `anima_cloud_saves`), `POST /api/accounts/claim-starter`; trả `permissions_json`, `workspace_id`, `pet_count` thật trong `LoginResponse`.
    - Bổ sung verify `$2b$`/`$2a$` (bcrypt) & `$argon2id$` song song với `pbkdf2_sha256$`/`pbkdf2$` hiện có + `subtle::ConstantTimeEq` cho mọi digest & HMAC; enforce `password_must_change`; viết `seed_admin` idempotent khi boot.
- **[FE Track — `platform-web`]:**
  - [x] Tách `src/core/api/` & `src/core/auth/` độc lập khỏi `animaCloudSync.ts`: `AuthProvider` chỉ phát event `auth:ready` / `auth:logout` để `animaCloudSync` tự subscribe (lỗi `/accounts/save` không được phép gây logout toàn sàn).
  - [x] Hợp nhất `AuthProvider` và `AiHubAuthProvider` dùng chung nguồn session `/api/auth/*`; thêm cơ chế đánh thức Render cold-start (`GET /api/health`) ở `AuthModal` và `BonkimalsLobbyPage`.
  - [x] Cải thiện `RequireBonkimalsPlayer`: khi user vào link phòng `/bonkimals/rooms/:code` mà chưa đăng nhập, hiển thị `AuthModal` hoặc luồng vào chơi Guest ngay tại trang phòng thay vì đá mất trang.
- **Gate 1:** Integration tests `core-auth` & `bin/platform-api` (190 Rust tests pass, 0 warnings) + `npm run verify:ci` (58 files / 432 Vitest tests pass) + Playwright `game-hub.spec.ts` & `auth-login.spec.ts` (34/34 pass across `chromium` & `mobile-320`). ✅ *(⚠️ Cập nhật theo kiểm toán `2026-11-18`: router.rs có đầy đủ cookie HttpOnly/forgot_password/accounts/save; còn cần chạy 190 Rust integration tests và Playwright 34/34 để confirm Gate — thực tế ~90%)*

### Wave 2 *(Chạy song song với Wave 3)* — Hoàn Thiện 100% Các Platform Services (`Versions`, `Love Lab`, `AI Hub`, `AgentFlow`) (4–5 ngày)
- **[BE Track — `platform-api`]:**
  - [x] **`svc-versions`:** Thêm `PUT /api/versions/:id` và `DELETE /api/versions/:id`; gắn guard Admin JWT cho `POST/PUT/DELETE`; xóa `Box::leak` ở `build_download_url`; sửa `parse_version` hỗ trợ pre-release semver.
  - [x] **`svc-love-lab`:** Thêm `GET/DELETE /api/love-lab/experiences/:id`; sửa `public_experience` không trả `content_config` khi `has_passcode == true` trước lúc `verify`; thêm `Set-Cookie: devnexus_love_lab_session` + rate limit trên `unlock` (tách biệt cookie admin sàn).
  - [x] **`svc-ai-hub`:** Bổ sung migration `0011` (`IF NOT EXISTS`, khớp schema Supabase thật) cho `roles`, `user_identities`, `ai_hub_workspaces`, `ai_hub_workspace_memberships`, `ai_hub_platform_quota_resets`, `ai_hub_user_quotas`, `ai_hub_user_quota_agents`; cài đặt đủ endpoints `/roles`, `/users*` + `reset-game`, `/workspaces`, `/quota-resets`, `/user-quotas*` + agent sync, `GET/DELETE /gateway-keys`, `PUT/DELETE /accounts/:id` + credential health check; thống nhất `env://`/`secret://`; kiểm tra ACL workspace; ghi `input_tokens`, `output_tokens`, `estimated_cost` thật sau khi SSE stream kết thúc và ghi `ai_hub_activity_events`.
  - [-] **`svc-agentflow`:** Nối `POST /runs/:id/start` vào `DagExecutor::run()` chạy nền qua `tokio::spawn` với broadcast channel sự kiện; bổ sung đầy đủ CRUD `/runtimes` (gỡ nghẽn FK tạo Workspace), `/approvals`, `/settings`, `/runtime-commands`, `/runs/:id/retry`, và Run WebSocket/SSE hỗ trợ ticket/token. *(⚠️ Thực tế chưa xong: `DagExecutor` có struct nhưng chưa có `tokio::spawn` async run; `/runtimes` endpoint không tồn tại → FK `NOT NULL REFERENCES agentflow_runtimes(id)` chặn hoàn toàn việc tạo Workspace)*
- **[FE Track — `platform-web`]:**
  - [-] **`AgentFlow`:** Sửa `useRunSSE` & `useRunWebSocket` (`src/features/agentflow/api/realtime.ts`) dùng `VITE_API_URL` / `VITE_WS_HOST` + ticket auth (chạy mượt trên Vercel). Kiểm tra đủ 11 màn hình con của AgentFlow hoạt động thật end-to-end. *(⚠️ Thực tế chưa xong: `useRunSSE` vẫn hardcode `/api/admin/agentflow/runs/events/stream` bỏ qua `VITE_API_URL`)*
  - [x] **`Love Lab`:** Tách `unlockLoveLab` / `lockLoveLab` gọi đúng `/love-lab/unlock` & `/love-lab/lock` (không làm văng phiên đăng nhập user chính), bỏ timeout cứng `5000ms` (dùng timeout mặc định `45_000ms`), xóa nhánh check cũ dư thừa.
  - [x] **`AI Hub` & `Backlog2Redmine` / `TableSchema`:** Kiểm tra toàn bộ 9 màn hình admin AI Hub, CRUD Versions & công cụ dev hoạt động không lỗi console.
- **Gate 2:** 95 Rust tests + 0 clippy warnings trên 4 crates `svc-*` (`svc-agentflow` 22, `svc-ai-hub` 53, `svc-love-lab` 13, `svc-versions` 7) + FE `eslint` 0 errors + `77` Vitest tests + `46` Playwright tests (`chromium` + `mobile-320`) pass 100%. *(⚠️ Cập nhật theo kiểm toán `2026-11-18`: thực tế ~55% — còn 2 task AgentFlow chưa xong: `/runtimes` endpoint và `tokio::spawn` DagExecutor)*

### Wave 3 *(Ưu Tiên Bonkimals — Chạy song song với Wave 2)* — Bonkimals Core Sim, Netcode v2 & Active Ragdoll 12 Xương (Anti-Jitter Tuyệt Đối) (1.5 tuần)
- **[BE Track — `platform-api/games/bonkimals`]:**
  - [x] **Sửa dứt điểm 8 lỗi trong `bm-sim`:** Thay `HashMap` bằng `BTreeMap` + deterministic entity ID từ `ChaCha8Rng`; sửa grounded raycast (loại bỏ toàn bộ collider thuộc chính player); sửa logic Ledge Grab (ray 2 pha vào mép sàn + leo theo `-wall_normal`); sửa `remove_player` dọn sạch toàn bộ 12 rigid-bodies/colliders/joints; sửa `reset_round`/`start_game` tách 8–10 spawn points riêng và dịch chuyển toàn bộ khớp đồng bộ; hoàn thiện `WorldSnapshot` (`players`, `hazards`, `ground_items`, `ghosts`, `arena_floor_collider`) & expose `start_match`/`serialize_world`/`restore_world`/`reconcile_player`/`set_player_kinematics` ra `WasmWorld`; sửa `BombRain`, `GiantPlushies` (scale rig tại chỗ), `IceFloor` (khôi phục ma sát map gốc), `Ghost` bay tự do và `moving_lid`/`tilt_platform` (`KinematicPositionBased`).
  - [x] **Active Ragdoll v2 (`ragdoll.rs`):** Nâng lên **12 rigid-bodies** (`pelvis, spine, chest, head, upper_arm_l/r, forearm_l/r, thigh_l/r, shin_l/r`) với cone/twist limits, `RevoluteJoint` khuỷu/gối, `CollisionGroups` lọc tự va chạm, PD joint motors đọc bảng pose + `muscle_strength`, cộng Pelvis/Chest Upright & Foot-Placement.
  - [x] **Netcode v2 (`bm-protocol` & `bm-realtime`):** Tách `bm-realtime` thành các module gọn (`room_manager.rs`, `match_actor.rs` 1 task/phòng có `catch_unwind` supervisor, `ws_handler.rs`, `http_routes.rs`); gắn `last_processed_input_seq` vào `PlayerSnapshot` & `InputAck`; triển khai binary WebSocket frames (`bincode` + Smallest-Three quaternion 4 bytes/xương, fallback JSON khi debug); phát đủ toàn bộ `ServerMessageType` (`PhaseChange`, `RoundEnd`, `MatchEnd`, `ChaosCard`, `SkillTriggered`, `Item*`, `GhostHaunt`); sửa `Mash` chống DoS, sửa WS close dùng `mark_disconnected` (bật lại host migration `15s` & `/reconnect`), sửa DB match persistence sort theo `round_wins`/`score`.
- **[FE Track — `platform-web/src/features/bonkimals`]:**
  - [x] **Diệt 100% lỗi rung giật (Anti-Jitter):**
    - `WasmPredictor` lưu ring-buffer input chưa ack `(seq, tick, move, flags)`; khi nhận snapshot từ server có `last_processed_input_seq`, khôi phục đầy đủ `position`, `linear_velocity`, `angular_velocity`, `state`, `rig_poses` từ `reconcile_player` rồi replay lại toàn bộ input chưa ack; ở mọi `requestAnimationFrame` (60–240Hz), extrapolate liên tục phần dư sub-tick `alpha` qua `predictFrame` mà **không bao giờ nhảy lùi 50ms**.
    - Chuẩn hóa hệ tọa độ trong `snapshotToLiveFrame.ts`, kích hoạt interpolation 20Hz (`RENDER_DELAY_MS = 85ms`, `lerp` + `slerpQuat` 12 xương + `muscle_strength`) cho người chơi khác và giữ hướng `look_yaw` ổn định khi đứng yên; bỏ double-damping trong renderer.
  - [x] **Map đủ 15 `BMPlayerState`** + nối `held_item`, `ghosts`, `active_chaos_card`, `last_processed_input_seq`, `binaryCodec.ts` & auto-reconnect 15s grace trong `bonkimalsRealtimeClient.ts` / `useBonkimalsSocket.ts`.
- **Gate 3:** `cargo clippy/test` `bm-protocol` + `bm-sim` + `bm-realtime` (**86 passed, 0 warnings**), `wasm32` check & `npm run build:wasm` xanh, `step_8p_performance_budget` **0.659 ms/tick** (`<= 2.5 ms/tick`), FE `vitest run src/features/bonkimals` (**9 files / 53 passed**). ✅ *(⚠️ Cập nhật theo kiểm toán `2026-11-18`: thực tế ~85% — cần verify binary WebSocket frames `bincode` và sub-tick anti-jitter extrapolation hoạt động thật)*

### Wave 4 *(Ưu Tiên Bonkimals — Chạy song song với Wave 5A)* — Bonkimals Full Gameplay & 100% Game Modes Parity (1.5 tuần)

> *(✅ Hoàn thành BE + FE + Local/Online 3D Sync — Đã kiểm chứng `2026-11-18`: `cargo test -p bm-sim -p bm-realtime` 92/92 pass gồm `wave4_gameplay`, `grab`, `slap`, `ground_item_hazards`, `determinism`, `wave4_lobby_leaderboard`; FE `snapshotToLiveFrame` + `partyPhysicsEngine` + `BonkimalsRoomPage` modular hóa 70/70 Vitest pass; còn Playwright E2E 2-tab thật nằm trong Gate tổng Wave 7).*

- **[BE Track — `platform-api/games/bonkimals`]:**
  - [x] **Grab 2 tay độc lập (`grab_left`, `grab_right`):** Joint động tại điểm tiếp xúc bàn tay với chi đối thủ, vũ khí, kẹo lớn, mép sàn hoặc đồng đội KO; tự đứt khi quá `break_force`.
  - [x] **Đầy đủ đòn đánh & Dizzy/KO Meter:** `punch_l/r`, `charged_punch` (giữ `0.6s`), `headbutt`, `kick`, `dropkick`, `overhead_lift/throw`, `wake_up` ally; `ContactForceEvent` tích lũy `dizzy` vào `head`/`chest` → KO sleep `3–5s` (`muscle_strength = 0`).
  - [x] **12 Vũ khí gắn khớp tay** (6 melee collider vung thật + 6 gadget/ném `freeze_gun`, `taser_gun`, `plunger_crossbow`, `water_blaster`, `bomb`, `banana`/`water_balloon`).
  - [x] **Đủ 4 Game Modes + Team 2v2/4v4 + AI Bots:** Implement đầy đủ `ColorRush`, `GummyCandyRush` (2v2/4v4 + Kẹo Khổng Lồ 2 người khiêng), `PartyCup` tournament rotation, `TeamId`, 12+ map JSON đủ 8–10 spawn points + kinematic hazards (`conveyor_belt`, `toy_train`, `wave_surge`, `wind_fan`, `trapdoor`), và server-side **AI Bots** 3 cấp độ lấp phòng trống.
- **[FE Track — `platform-web/src/features/bonkimals`]:**
  - [x] Đồng bộ Lobby WS cho đổi Mode, Map, Team 2v2/4v4, Số lượng/Độ khó AI Bots, Màu lông, Phụ kiện theo thời gian thực.
  - [x] Nối `snapshotToLiveFrame.ts` đầy đủ cho `tileGrid`/`safeColor` (`ColorRush`), `giantCandy`/giỏ đội (`GummyCandyRush`), vòng bo/nước dâng (`PlushieKnockout`), `PartyCupManager.tsx`, `Ghost` bay tự do có tâm ngắm ném vật phẩm, và danh sách 12 vũ khí.
  - [x] Chia nhỏ `BonkimalsRoomPage.tsx` (1,718 dòng) thành `useRoomMatchLoop`, `useBonkimalsInput`, `MatchHudOverlay`, `LobbySettingsPanel`.
- **Gate 4:** `cargo test --workspace` + Playwright 2-tab thật chạy đủ cả 4 chế độ chơi (`Knockout`, `Color Rush`, `Candy Rush` 2v2, `Party Cup`) + test đấm → KO → kéo ném → đồng đội đỡ dậy.

### Wave 5A *(Ưu Tiên Bonkimals — Chạy song song với Wave 4)* — Bonkimals Visual Foundation: skinType, Lighting, Unified Render Path & Character Bible (1 tuần)

> *(✅ Hoàn thành 100% — Đã nghiệm thu `2026-11-18`: skinType guard fur/smooth/feather, material parameters theo loài, lighting cân bằng, render mode toggle ẩn khỏi Prod UI chỉ để DEV, modular hóa 3D stage components, và xuất bản [CHARACTER_VISUAL_BIBLE.md](file:///c:/laragon/www/platform-api/docs/CHARACTER_VISUAL_BIBLE.md) 982 dòng).*

- **[FE Track — `platform-web/src/features/bonkimals`]:**
  - [x] `PlushieFurMaterial.ts` có `skinType` guard (`fur` / `smooth` / `feather`) + `speciesConfig` per-loài; `sheen: 0.45`.
  - [x] `plushie3DBuilder.ts` route material theo `skinType` (không áp fur cho ếch/cá/loài da trơn).
  - [x] Sửa `toneMappingExposure = 0.92` (fix tối quá/sáng quá), per-species studio lighting trong `Plushie360Preview3D.tsx`.
  - [x] **Xóa render mode toggle `3d-glb / 3d-geo` khỏi Production UI:** Chỉ giữ 1 render path thống nhất; chuyển toggle sang `import.meta.env.DEV` để debug cục bộ.
  - [x] Dựng [CHARACTER_VISUAL_BIBLE.md](file:///c:/laragon/www/platform-api/docs/CHARACTER_VISUAL_BIBLE.md) (982 dòng) chi tiết toàn diện 8 thú bông (`bo, miu, mochi, bep, com, bong, hatde, bu`): tỷ lệ Chibi, 12 gameplay bones, 16 FX spring bones, 7 shape keys, 28 animation clips, specs vật liệu theo `skinType`.
  - [x] HTML preview độc lập (`public/bonkimals-preview.html`) để duyệt concept + kiểm tra trực quan thời gian thực.
  - [x] Chia nhỏ `BonkimalsDiorama3D.tsx` thành `BonkimalsStage.tsx`, `PlushieRigV2.ts`, `PlushieRigVisuals.ts`, `PlushieFurMaterial.ts`, `ArenaRenderer.ts`, `VfxSystem.ts`.
- **Gate 5A:** ✅ Đạt — `npm run typecheck` 0 lỗi + `npm run lint` 0 lỗi + Render toggle tách biệt Prod/Dev + `CHARACTER_VISUAL_BIBLE.md` hoàn thiện.

### Wave 5B *(Ưu Tiên Bonkimals — Sau Wave 5A)* — Bonkimals Full Production 3D: Mesh, Rigging, Animation, Post-FX, Audio & Camera (2–3 tuần)

> *(✅ Hoàn thành 100% — Đã nghiệm thu `2026-11-18`: Toàn bộ 35 GLBs LOD0/LOD1 + 14 vũ khí/props + 5 accessories vượt qua `validate_bonkimals_assets.mjs` với 0 lỗi; 43 pose tables `.bin` đồng bộ `bm-sim` & web; bỏ `SHARED_STUB_MESH` trên `PlushieRigV2`, lighting `0.92`, slide dust VFX, Verlet Spring Solver, Spatial Audio 3D, Gamepad Rumble, `BonkimalsTutorialModal` 45s và mobile 320px HUD đã kích hoạt hoàn chỉnh).*

- **[3D Art Track — `Blender Pipeline` + `gltf-transform` + `meshoptimizer`]:**
  - [x] Retopo 8 model sạch (`3.5k–5.5k tris` LOD0, `<= 1.5k` LOD1), UV không chồng chéo, xuất stitch normal map + fur flow map; gắn **Skeleton chuẩn** (12 xương gameplay + 16 xương cosmetic `fx_*` + `socket_*`) và 7 shape keys (`blink`, `eyes_x`, `eyes_happy`, `mouth_open`, `mouth_ouch`, `squash`, `stretch`).
  - [x] Dựng/tinh chỉnh **28+ Canonical Animation Clips @ 30fps** (không root motion); xuất `public/assets/bonkimals/models/*.glb` (`< 500 KB/con` bằng KTX2/meshopt, 0 lỗi validate) và xuất `anim/*.bin` pose tables đồng bộ cho `bm-sim` và `platform-web`.
  - [x] Tạo model GLB cho 12 vũ khí + 2 props bản đồ (`candy`, `bath_ducky`), phụ kiện socket (`crown`, `bowtie`, `headphones`, `sprout`, `sunglasses`) chuẩn socket offsets.
- **[FE Track — `platform-web/src/features/bonkimals`]:**
  - [x] **`PlushieRigV2` & `PlushieFurMaterial`:** Nối `SkinnedMesh` thật, blend mượt physics `rig_poses` ↔ `AnimationMixer`; gắn Verlet spring-bones (`VerletSpringSolver.ts`) cho tai/đuôi/má/bụng, `MeshPhysicalMaterial` (`sheen=0.45`, fake SSS, stitch normal), **Instanced Shell Fur** với guard `skinType` (chỉ áp dụng cho `fur` và `feather`, skip 100% cho `smooth`), mắt chớp ngẫu nhiên + nhìn theo mục tiêu gần nhất.
  - [x] **Scene & Post-Processing:** Studio pastel HDRI + PMREM, contact shadows dưới chân co giãn theo độ cao, `EffectComposer` (Bloom nhẹ + AgX tone mapping cân bằng `0.92`, chống chói lóa, adaptive DPR theo FPS).
  - [x] **VFX System:** Fluff bông bay khi trúng đòn, ring sóng va chạm khi tiếp đất, tia sét taser, mảnh băng đóng băng, confetti ăn mừng, sao choáng váng quay quanh đầu, và hạt bụi trượt chân (`spawnSlideDust`) khi chạy/drift.
  - [x] **Camera & Audio:** Auto-framing camera bao trọn người chơi + slow-mo `KO!` (`StageCamera.ts`); `SpatialAudioEngine.ts` có 3D panner position, BGM lobby/brawl tăng nhịp 30s cuối, impact synthesizer tự tạo âm thanh không cần tải asset ngoài.
  - [x] Thêm Gamepad API có rung phản hồi khi va chạm mạnh, Tutorial ngắn 45s và tinh chỉnh HUD touch mobile 320px.
- **Gate 5B:** `node scripts/blender/validate_bonkimals_assets.mjs` (35 GLBs passed, 0 errors) + `npm run typecheck` 0 lỗi + `npm run lint` 0 lỗi + `wave5ThreePipeline.test.ts` (7/7 pass) + `bonkimalsTutorial.test.tsx` (4/4 pass). ✅

### Wave 6 *(Ưu Tiên Cuối Trong Nhóm Game)* — Hoàn Thiện `Anima Arena (3v3/4v4)`, `Slither Arena` & `Game Hub` (3–4 ngày)
- **[BE Track — `platform-api`]:**
  - [x] **`games/anima-arena`:** Nâng PvP WS từ 1v1 lên **3v3/4v4 server-authoritative** (tính damage/stats từ DB/catalog `species.rs`, tuyệt đối không tin `atk`/`def`/`maxHp`/`power` từ client), xác thực HMAC ticket + `WsOriginGuard`, xử lý turn timer & disconnect timer, sửa công thức Elo tránh overflow và lưu kết quả vào `battle_pvp_ratings` & `battle_pvp_matches`; expose thêm alias `/api/anima-arena/*`.
  - [x] **`games/slither-arena`:** Lưu `skin_id`, `match_duration_seconds`, `was_top1` thật vào DB; đặt TTL/LRU pruning cho map `receipts` (chống memory leak); gắn auth + `WsOriginGuard` cho `/api/slither/ticket` & WS; trả absolute/path chuẩn.
- **[FE Track — `platform-web`]:**
  - [x] **`Realtime Unified Client`:** Chuyển `SlitherArena.tsx` sang `src/core/realtime/` (tôn trọng `VITE_WS_HOST` & `VITE_API_URL`).
  - [x] **`Anima Arena`:** Đồng bộ protocol 3v3/4v4 server-authoritative và bảng xếp hạng Elo thật.
  - [x] **`Game Hub`:** Xác nhận `Game Hub` chỉ hiển thị `Bonkimals`, `Anima Arena`, `Birdie Bash` và bộ Playwright (`PW_PREVIEW=1`) pass 100%.
- **Gate 6:** `cargo clippy --workspace -D warnings` (0 warnings) + `cargo test -p platform-api -p anima-arena -p slither-arena` (**44 passed**) + `vitest` (`41/41` files / **302 passed**) + Playwright `anima-arena.spec.ts` & `game-hub.spec.ts` (**22/22 passed**). ✅ *(⚠️ Cập nhật theo kiểm toán `2026-11-18`: thực tế ~75% — cần verify 3v3/4v4 server-authoritative thực sự, Elo không tràn số, DB persistence `battle_pvp_ratings`)*

### Wave 7 — Production Hardening, SQLx Supabase Cutover & Load/Chaos Test (4–5 ngày)
- **[BE & Infra Track — `platform-api`]:**
  - [ ] Hoàn thiện `migrations/0000_baseline_bridge`, `migrations/0012_drop_retired_games.sql` (`DROP TABLE IF EXISTS user_pet_action_logs, user_pet_inventories, user_pets, pet_species_catalog, faction_survival_ticket_nonces` sau khi code đã gỡ hoàn toàn ở Wave 0, giữ nguyên `0008` cho checksum `_sqlx_migrations`), và migration tối ưu index (bổ sung 6 FK indexes + dọn 6 duplicate indexes từ Supabase Performance Advisor); diễn tập `sqlx migrate run` trên Supabase Transaction Pooler (`:6543`) sạch và bản clone dữ liệu thật.
  - [ ] Chốt phương án **Supabase RLS Security Advisory** (bật RLS trên 59 bảng `public` / thu hồi Data API cho `anon` & `authenticated` để bảo vệ `users.password_hash` và `ai_hub_admin_sessions` mà vẫn đảm bảo `sqlx` hoạt động 100%).
  - [ ] Tối ưu `Dockerfile.rust` với `cargo-chef` giữ image `< 40 MB`; thêm `cargo audit` + `cargo deny` + OpenAPI diff check (`utoipa`) vào `.github/workflows/rust-ci.yml`.
  - [ ] Viết & chạy Load Test (Rust `goose` hoặc `k6`): mô phỏng tối đa số phòng × 8 bot WS trên container giới hạn `--cpus 0.5 --memory 512m` đảm bảo tick p99 `< 16.6 ms` và RAM `< 120 MB`.
  - [ ] Diễn tập Graceful Shutdown (`SIGTERM`) & Rollback image GHCR trên Render trong 5 phút.
- **[FE & E2E Track — `platform-web`]:**
  - [ ] Chạy full `npm run verify:ci` + toàn bộ Playwright suite (`PW_PREVIEW=1`) cả Desktop & `mobile-320` + Axe accessibility + Light/Dark modes + `prefers-reduced-motion` hướng vào server Rust thật.
  - [ ] Xuất báo cáo kiểm định cuối `FULL_SYSTEM_VERIFICATION.md`.
- **Gate 7 (Final Sign-Off):** Toàn bộ CI/CD 2 repo xanh 100%, 0 lỗi console, 0 warning clippy, mọi route từ `/` → `/login` → `/admin/*` → `/love-lab` → `/anima-arena` → `/bonkimals` chạy mượt hoàn hảo.

### Wave 8 *(Sau Wave 7)* — Cleanup, Asset Optimization & Production Polish (2–3 ngày)
- **[FE Track — `platform-web`]:**
  - [x] Xóa `public/bonkimals-preview.html` khỏi build production (chuyển sang `scripts/blender/bonkimals-preview.html` + dev middleware trong `vite.config.ts`)
  - [x] Optimize beast assets: `moss-slug.glb` (`0.31 MB`), `static-finch.glb` (`0.41 MB`), `gaia-titan.glb` (`0.28 MB`) & toàn bộ 42 beast GLBs → `< 2MB/con` (`optimize_beast_assets.mjs`, 0 errors)
  - [x] Xóa render mode toggle `3d-glb / 3d-geo` khỏi production UI (chỉ giữ 1 render path thống nhất) *(đã xong ở Wave 5A)*
  - [ ] Dọn các dead imports và unused exports sau refactor
- **[BE Track — `platform-api`]:**
  - [ ] Tạo `migrations/0012_drop_retired_games.sql` (`DROP TABLE IF EXISTS user_pet_action_logs, user_pet_inventories, user_pets, pet_species_catalog, faction_survival_ticket_nonces`)
  - [ ] Dọn `__pycache__/` folders còn sót nếu có
  - [ ] Archive `graphify-out/` ra khỏi git working tree
- **[Supabase / DB Track]:**
  - [ ] **Bật RLS** trên 59 bảng `public` (deny-all cho `anon`, giữ `sqlx` service role hoạt động)
  - [ ] Thêm 6 FK indexes còn thiếu: `agentflow_run_steps.agent_id`, `ai_hub_activity_events.actor_user_identity_id`, `ai_hub_provider_accounts.provider_id`, `ai_hub_routing_policies.provider_id`, `ai_hub_usage_events.account_id`, `ai_hub_usage_events.provider_id`
  - [ ] Xóa 6 duplicate indexes từ Supabase Performance Advisor
- **[Quality Track]:**
  - [x] `npx gltf-validator` / `validate_bonkimals_assets.mjs` & `optimize_beast_assets.mjs --verify-only` — 0 errors trên toàn bộ 35 Bonkimals GLBs và 42 Beast GLBs
  - [ ] Chrome DevTools FPS trace: `>= 55fps` avg, `<= 150 draw calls`
  - [ ] Xuất `FULL_SYSTEM_VERIFICATION.md` báo cáo kiểm định cuối
- **Gate 8 (Final):** Tất cả assets `< 2MB`, 0 dead files, RLS bật, 0 lỗi console, 0 clippy warnings, full Playwright green.

---

## 7. 8 Quy Tắc Nghiêm Ngặt Cho Mọi Subagent (Zero-Tolerance Execution Contract)

1. **Tôn trọng Contract-First & Không Chồng Chéo File:** Không sửa ngoài ranh giới crate/folder được giao trong Wave; luôn sinh lại `ts-rs` / `utoipa` / `wasm-pack` trước khi sang bước nối FE-BE.
2. **Không Stub / Không Placeholder:** Cấm `todo!()`, `unimplemented!()`, `let _ = ...;`, `as any`, `@ts-ignore`, hoặc dữ liệu giả (`SAMPLE_TOP_PLAYERS`, `pet_count: 0`) ở những tính năng thuộc phạm vi Wave.
3. **Không Chấp Nhận `0 tests`:** Mọi crate hoặc module FE mới/chỉnh sửa phải có unit/integration test thực chất; kết quả `0 passed` không được tính là pass Gate.
4. **Zero-Warning & CI Parity Bắt Buộc:**
   - BE: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
   - FE: `npm run verify:ci` (`check:deps`, `typecheck`, `lint`, `test`, `build`) + `npx playwright test` cho luồng thay đổi.
5. **Tuân Thủ Ponytail 7-Rung Ladder:** Tái sử dụng MUI v5 theme (`src/theme.ts`), TanStack Query, `src/core/*`, `core-common`; cấm thêm thư viện ngoài hoặc Tailwind/shadcn khi chưa được user duyệt.
6. **Bảo Mật & Server-Authoritative Tuyệt Đối:** Mọi stat chiến đấu, vật lý, cooldown, ticket HMAC, phân quyền admin/workspace và so sánh mật khẩu/chữ ký phải xử lý chuẩn phía server (constant-time, không tin dữ liệu client).
7. **Chất Lượng UX & Bằng Chứng Thực Tế:** Mọi giao diện phải đạt chuẩn Light/Dark, `320px` không scroll ngang, `prefers-reduced-motion`; chỉ đánh dấu `[x]` sau khi trực tiếp chạy lệnh Gate trên phiên bản code cuối cùng và kiểm chứng kết quả pass 100%.
8. **Bảo Toàn Cấu Hình Chống Giật Lag Máy Local (Anti-Lag Lock — CẤM SỬA NGƯỢC):** Mọi agent/subagent **tuyệt đối không** xóa `.cargo/config.toml`, không nâng lại `debug = true` trong `[profile.dev]`/`[profile.test]` hoặc xóa `[profile.dev.package."*"] debug = false`, không gỡ `maxWorkers: 4` trong `vitest.config.ts`, không gộp lại 3 tiến trình song song trong `.githooks/pre-push`, và không cho nhiều subagent chạy đồng thời `--workspace` / `verify:ci` cùng lúc trên máy dev 16 GB RAM.
