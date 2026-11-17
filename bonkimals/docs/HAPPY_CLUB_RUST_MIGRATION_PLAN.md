# Kế Hoạch Chuyển Đổi **Bonkimals** Sang Rust + Rapier3D (Chung Monorepo `dev-tool-platform`, Core-First)

> **Mục tiêu:** Nâng cấp **Happy Club → Bonkimals** ngay trong monorepo `dev-tool-platform` bằng lõi **Rust (`rapier3d`)**:
> - **Giữ nguyên 100% `dev-backend` (FastAPI)** cho Login/Auth, DB, Tickets, AI Hub, AgentFlow, Love Lab và các game khác.
> - **Giữ nguyên `dev-frontend` (Vite + React + Three.js + Daylight theme)** và chỉ thay lõi mô phỏng/mạng của Bonkimals bằng `bm-sim-wasm` (FE) + `bm_sim_py` qua `PyO3` (nhúng trực tiếp vào `dev-backend`, chỉ 1 service duy nhất trên Render Free).
> **Phạm vi đợt này:** Tập trung làm hoàn chỉnh **1 chế độ Đấu Trường (`Plushie Knockout`)** với vật lý ragdoll/rigid-body chuẩn *Party Animals*. Các chế độ khác (`Color Rush`, `Gummy Candy Rush`, `Party Cup`) **chưa chuyển đổi trong lần này** và sẽ phát triển sau.
> **Nguyên tắc:** Chuyển **Core** trước, sau đó chuyển **từng Feature của Đấu Trường** theo mô hình *Strangler Fig* — cuối mỗi phase game vẫn chạy và test được.

---

## 1. Kiến Trúc Đích & Cơ Chế Chuyển Dần (Không Tách Repo)

### 1.1 Cấu trúc thư mục ngay trong `dev-tool-platform/`
```text
dev-tool-platform/
├── crates/
│   ├── bm-protocol/     # Message & Snapshot structs dùng chung, tự sinh TS types (ts-rs)
│   ├── bm-sim/          # Luật Đấu Trường + Rapier3D (enhanced-determinism)
│   │                    #   ├─ build WASM (wasm-pack) ──▶ dev-frontend (bm-sim-wasm)
│   │                    #   └─ build PyO3 (maturin)   ──▶ dev-backend (bm_sim_py native module)
│   └── (tuỳ chọn sau) bm-server/  # Axum WS sidecar nếu sau này muốn tách khỏi FastAPI
├── shared/
│   └── maps/            # JSON map config cho Đấu Trường dùng chung cho Rust & Three.js
├── dev-backend/         # FastAPI GIỮ NGUYÊN (Login, Auth, AI Hub, AgentFlow, DB, Tickets, Rooms)
└── dev-frontend/        # React 18 + Three.js + Daylight theme + bm-sim-wasm
```

### 1.2 Những phần KHÔNG đụng tới
- **Login / Auth / JWT / DB (`dev-backend`):** Giữ nguyên toàn bộ, Bonkimals dùng thẳng ticket & user session hiện có.
- **AI Hub, AgentFlow, Love Lab, Faction Survival, Anima Arena:** Giữ nguyên, không chuyển đổi.
- **Daylight (Light/Dark theme & ánh sáng 3D):** Giữ nguyên 100% ở `dev-frontend`.

### 1.3 Cầu nối chuyển đổi từng phần (Coexistence Adapter)
Trong thời gian chuyển đổi, `dev-frontend` giữ nguyên UI/3D và giao tiếp qua interface chung `BMGameTransport`:
- Mode cũ (`legacy`): chạy `partyPhysicsEngine.ts` / engine Python cũ (giữ cho các mode chưa port).
- Mode mới (`rust`): chạy `bm-sim-wasm` + FastAPI WS (gọi `bm_sim_py`) cho Đấu Trường (`plushie_knockout`), bật bằng `?engine=rust` hoặc feature flag.
- Khi Đấu Trường hoàn thiện 100%, cắt bỏ code cũ ở **Phase 7**.

---

## 2. Lộ Trình Chuyển Đổi Chi Tiết

### Phase 0 — Chuẩn bị Toolchain, Workspace & Pipeline Deploy Free (2–3 ngày)
**Mục tiêu:** Dựng khung Rust (`bm-sim-wasm` + `bm_sim_py`) và CI/CD cho 1 service duy nhất trên Render Free.

- **Việc cần làm:**
  1. Khởi tạo Cargo workspace tại `dev-tool-platform/crates/` (`bm-protocol`, `bm-sim`).
  2. Cài `wasm-pack` để build `crates/bm-sim` thành package cục bộ `bm-sim-wasm` cho `dev-frontend`.
  3. Cài `maturin` (`PyO3`) để build `crates/bm-sim` thành wheel/module `bm_sim_py` cài vào môi trường Python của `dev-backend`.
  4. Cấu hình **GitHub Actions** build Docker image cho `dev-backend` (kèm `bm_sim_py` đã compile sẵn, tránh OOM 512 MB RAM khi build Rust trên Render Free) và deploy thử lên **Render Free** (chỉ 1 backend service duy nhất).
- **Tiêu chí hoàn thành (Gate 0):**
  - `dev-backend` trên Render Free `import bm_sim_py` và gọi được `bm_sim_py.sim_version()`.
  - `dev-frontend` load được `bm-sim-wasm` và gọi được `sim_version()` trên trình duyệt.

---

### Phase 1 — Chuyển Đổi CORE Trước (Protocol, Room Bridge, Rapier World & Movement) (1–2 tuần)
**Mục tiêu:** Có vòng lặp mạng (qua FastAPI WS hiện có) + di chuyển/va chạm 3D cơ bản chạy bằng Rust + Rapier.

- **1A. `bm-protocol` (Contract dùng chung):**
  - Port các kiểu cốt lõi từ [types.ts](file:///c:/Projects/dev-tool-platform/dev-frontend/src/features/happy-club/types.ts): `BMGameMode`, `BMMapId`, `BMActionType`, `ClientInput`, `PlayerSnapshot`, `RoomSnapshot`; `BMGameMode` đợt này kích hoạt `plushie_knockout` (giữ enum mở rộng được cho các mode sau).
  - Dùng `ts-rs` sinh tự động `protocol.generated.ts` cho `dev-frontend`.
- **1B. `bm-sim` Core World:**
  - Khởi tạo `RapierWorld` (`rapier3d` bật `enhanced-determinism`, fixed timestep `1/60s`, mặt sân `12×8`).
  - Port nhân vật cơ bản: `Capsule` collider theo `PLUSHIES` (`theme.ts`), di chuyển `dx/dy`, `stamina` (tiêu hao/hồi/exhausted), `bump` (dash + va chạm đẩy nhau bằng impulse thật).
  - Hỗ trợ `serialize()` / `restore()` world state để chuẩn bị cho client prediction & rollback.
- **1C. `dev-backend` Bridge (Giữ nguyên Auth/Rooms/Tickets):**
  - Giữ nguyên [rooms.py](file:///c:/Projects/dev-tool-platform/dev-backend/app/services/happy_club/rooms.py) (đã có host migration grace-window 15s & stale-room TTL cleanup) và [tickets.py](file:///c:/Projects/dev-tool-platform/dev-backend/app/services/happy_club/tickets.py).
  - Trong [realtime.py](file:///c:/Projects/dev-tool-platform/dev-backend/app/services/happy_club/realtime.py), tạo nhánh engine mới gọi `bm_sim_py` (chạy step trong worker thread/non-blocking) và broadcast snapshot 20Hz qua WebSocket hiện có.
- **1D. FE Core Bridge:**
  - Tạo `BmWasmClient` nối `bm-sim-wasm` + WS hiện có vào [HappyClubRoomPage.tsx](file:///c:/Projects/dev-tool-platform/dev-frontend/src/features/happy-club/pages/HappyClubRoomPage.tsx) và [HappyClubDiorama3D.tsx](file:///c:/Projects/dev-tool-platform/dev-frontend/src/features/happy-club/three/HappyClubDiorama3D.tsx).
- **Tiêu chí hoàn thành (Gate 1):**
  - 2 tab trình duyệt đăng nhập bình thường, tạo/vào phòng qua FastAPI, di chuyển và húc nhau có vật lý Rapier thật.
  - Test determinism: cùng input log chạy trên `bm_sim_py` (server) và `bm-sim-wasm` (browser) cho ra cùng state hash.

---

### Phase 2 — Feature 1: Chuyển Đấu Trường `Plushie Knockout` & Maps Đấu Trường (1 tuần)
**Mục tiêu:** Chơi được trọn vẹn 1 trận Đấu Trường hất văng đối thủ (kiểu *Party Animals*) trên Rust + Rapier.

- **Việc cần làm:**
  1. Port luật `Plushie Knockout` từ [plushie_knockout/engine.py](file:///c:/Projects/dev-tool-platform/dev-backend/app/services/happy_club/plushie_knockout/engine.py) và `applyKnockoutPhysics` ([partyPhysicsEngine.ts](file:///c:/Projects/dev-tool-platform/dev-frontend/src/features/happy-club/engine/partyPhysicsEngine.ts)) sang `bm-sim`:
     - Sàn đấu có **mép rơi thật (out-of-bounds / void dưới sàn)** thay vì tường chặn vô hình.
     - Vòng đấu Countdown → Scramble → Round End (người sống cuối / điểm sống sót cao nhất thắng round).
  2. Chuyển trước các **map Đấu Trường** từ `dev-frontend/src/features/happy-club/maps/` sang `shared/maps/*.json`:
     - `steaming_dimsum_table` (xửng dimsum phun hơi hất người + nắp nồi di chuyển).
     - `floating_ducky_tub` (mặt sân nghiêng theo sóng mỗi 3s tạo lực trượt tự nhiên).
     - *(Các map của Color Rush / Candy Rush chưa port ở bước này).*
  3. Đồng bộ `hazardGroup` 3D và collider tương ứng giữa `bm-sim` và `HappyClubDiorama3D.tsx`.
- **Tiêu chí hoàn thành (Gate 2):**
  - Chơi hoàn chỉnh 1 trận Đấu Trường `Plushie Knockout` giữa 2 tab trên `dev-backend` + `bm_sim_py` (húc đối thủ rơi khỏi mép sàn, tính thắng/thua round, sang màn kết quả).

---

### Phase 3 — Feature 2: Ragdoll 6 Xương, Grab/Throw, Active Mash & Ledge Grab (1.5–2 tuần)
**Mục tiêu:** Đạt đúng "cảm giác Party Animals" trên Đấu Trường — nặng, lật người, tóm ném qua rào, bám mép tự nhiên.

- **Việc cần làm:**
  1. Nâng cấp player collider trong `bm-sim` thành **Rig 6 rigid-body + joint** (`torso`, `head`, `left_arm`, `right_arm`, `left_foot`, `right_foot`) gắn với `Plushie3DRig` ([plushie3DBuilder.ts](file:///c:/Projects/dev-tool-platform/dev-frontend/src/features/happy-club/three/plushie3DBuilder.ts)).
  2. Cài **PD Upright Controller** và máy trạng thái `Upright ⇄ Tumbling ⇄ Ragdoll ⇄ Recovering`.
  3. Port `Slap`, `Grab` (joint nối tay người tóm với torso nạn nhân), `Throw` (bắn impulse + angular velocity), và `Active Mash` (giảm stun / giãy đứt joint).
  4. Port **Ledge Grab 4 pha** (`reach → hang → climb → fall`) dùng raycast + joint bám mép thật vào cạnh sàn Đấu Trường.
  5. Cập nhật `HappyClubDiorama3D.tsx` nhận pose quaternion của 6 xương từ snapshot WASM/WS để điều khiển `Plushie3DRig`.
- **Tiêu chí hoàn thành (Gate 3):**
  - Đánh choáng → lật ngã ragdoll → tóm vác/kéo lê → ném qua mép sàn → nạn nhân bám mép leo lên (hoặc bị tát rơi) hoạt động mượt trên cả local WASM và 2-tab online.

---

### Phase 4 — Feature 3: `Ghost Toy (Haunt)` & Vật Phẩm Đấu Trường Rigid-Body (1 tuần)
**Mục tiêu:** Người bị rơi khỏi Đấu Trường vẫn được phá rối vui vẻ, và sân đấu có vũ khí/đồ ném vật lý.

- **Việc cần làm:**
  1. Port **Ghost Toy Spectator**: người bị loại (`eliminated`) hóa thú bông ma lơ lửng ngoài rìa Đấu Trường, dùng `haunt` (cooldown 5s) ném chuối làm trượt người đang sống — nối với nút `👻 Phá rối [H]` trên `HappyClubRoomPage.tsx`.
  2. Biến 5 `groundItems` (`toy_hammer`, `bomb`, `banana`, `water_balloon`, `giant_candy`) thành **rigid-body thật** trong Rapier (spawner rơi xuống Đấu Trường, nhặt/cầm bằng joint, ném lăn/nảy, nổ hất văng ragdoll).
- **Tiêu chí hoàn thành (Gate 4):**
  - Người bị loại ném chuối phá rối qua mạng; bomb/toy hammer tương tác ragdoll thật trên Đấu Trường.

---

### Phase 5 — Feature 4: `8 Plushie Skills` & `Chaos Cards` Cho Đấu Trường (1 tuần)
**Mục tiêu:** Tăng chiều sâu chiến thuật và độ bất ngờ cho mỗi ván Đấu Trường.

- **Việc cần làm:**
  1. Port **8 Skill E** của 8 thú bông (`bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`) sang `bm-sim` (tác động lực/vật lý Rapier thật) + gửi event để FE phát VFX (`ParticleSystem.tsx`).
  2. Port `ChaosDeck` với RNG có seed (Low Gravity, Giant Plushies, Ice Floor, Bomb Rain, Turbo Stamina) → nối `<ChaosCardOverlay />`.
- **Tiêu chí hoàn thành (Gate 5):**
  - Cả 8 skill và Chaos Cards chạy đồng bộ qua `dev-backend` + `bm_sim_py` trên Đấu Trường.

---

### Phase 6 — Feature 5: Multi-Round Arena (Best-of-N), Podium 3D & Polish Đồ Họa/Âm Thanh (1 tuần)
**Mục tiêu:** Hoàn thiện vòng lặp nhiều ván đấu (giống cấu trúc tính vương miện/điểm của *Party Animals*) và độ "đã" về UI/Audio.

- **Việc cần làm:**
  1. Dựng luồng **Best-of-3 / First-to-3 Wins** cho Đấu Trường trong `bm-sim` (thay cho `Party Cup` 3 mode trong đợt này), kèm màn chuyển tiếp nhanh giữa các round.
  2. Nâng cấp [ResultsPodium.tsx](file:///c:/Projects/dev-tool-platform/dev-frontend/src/features/happy-club/components/ResultsPodium.tsx) thành màn ăn mừng cuối trận + nút Quick Rematch.
  3. Wire `PlushieMaterial.ts` (shaders lông xù/subsurface) và `AudioContextManager.ts` (SFX va chạm, nhạc tăng tốc 15s cuối) vào `HappyClubDiorama3D.tsx` / `HappyClubRoomPage.tsx`.
- **Tiêu chí hoàn thành (Gate 6):**
  - Chơi trọn vẹn 1 trận Đấu Trường nhiều ván đến Podium và Rematch mượt mà.

---

### Phase 7 — Cutover, Đổi Thương Hiệu `Bonkimals` & Tối Ưu Production (3–5 ngày)
**Mục tiêu:** Cắt bỏ hệ thống cũ, hoàn thiện nhận diện **Bonkimals**, chốt hiệu năng cho Render Free.

- **Việc cần làm:**
  1. Đổi toàn bộ branding UI/title/metadata từ *Happy Club* sang **Bonkimals** (logo, title screen, game-catalog, route `/bonkimals`).
  2. Gỡ bỏ code cũ của Happy Club không còn dùng: `partyPhysicsEngine.ts`, `happyClubLocalClient.ts`, `HostAuthoritativeRelay.ts`, và các engine Python cũ trong `app/services/happy_club/` (giữ nguyên `rooms.py`, `realtime.py`, `tickets.py`, Login, AI Hub, AgentFlow, Love Lab, Faction Survival, Anima Arena).
  3. Chạy kiểm tra toàn diện:
     - `cargo test --workspace` + `pytest tests/happy_club` (determinism + host migration + TTL cleanup).
     - `npm run typecheck && npm run lint && npm test -- --run && npm run build`.
     - Live 2-tab Playwright E2E không mock (`lobby → ready → start → arena match → play again`).
     - Đo thực tế trên Render Free: RAM tổng `dev-backend` < 250 MB, physics step p95 < 4 ms, snapshot bandwidth < 4 KB/s/player.

---

## 3. Giai Đoạn Mở Rộng — Chuyển Toàn Bộ `dev-backend` Sang Pure Rust (Bỏ Hẳn Python)

> **Mục tiêu:** Sau khi **Bonkimals** ổn định (hết Phase 7), chuyển nốt phần còn lại của `dev-backend` (FastAPI) sang **`crates/platform-server` (`axum` + `tokio` + `sqlx`)** theo chiến lược *Strangler Fig* (chạy song song cùng 1 PostgreSQL DB, chuyển từng nhóm route, cuối cùng xóa bỏ Python).
> **Nguyên tắc thiết kế (Idiomatic Rust, không port 1:1):** Các tính năng (đặc biệt **AI Hub & AgentFlow**) **không cần port máy móc 1:1** theo cấu trúc OOP/dynamic dict của Python. Chỉ cần giữ **API contract tương thích với `dev-frontend`**, còn bên trong thiết kế lại thuần Rust (`enum`, `trait`, `tokio` channels, `sqlx` compile-time checked queries) để code gọn, an toàn và nhanh hơn.
> *Lưu ý: **Daylight Theme** (Light/Dark mode & ánh sáng 3D) nằm hoàn toàn ở `dev-frontend`, không cần chuyển đổi.*

### Phase 8 — Core Platform Sang Rust (Auth, DB, Tickets & Bonkimals Native) (1–2 tuần)
- **Việc cần làm:**
  1. Dựng `crates/platform-server` (`axum` + `sqlx` PostgreSQL/SQLite), chuyển schema Alembic hiện tại sang `sqlx migrate`.
  2. Port **Login / Auth / JWT / Refresh Token / Rate Limit / Health** sang Axum middleware.
  3. Port **Bonkimals Rooms (`rooms.py`) & Tickets (`tickets.py`)** sang Rust và gọi **`crates/bm-sim` native trực tiếp** (bỏ lớp cầu nối `PyO3` / `bm_sim_py`).
- **Tiêu chí hoàn thành (Gate 8):**
  - Toàn bộ luồng Login + Bonkimals chạy 100% trên `platform-server` không qua FastAPI.

### Phase 9 — Chuyển `AI Hub` & `AgentFlow Orchestrator` Theo Kiến Trúc Thuần Rust (2–3 tuần)
- **Việc cần làm (thiết kế lại cho hợp Rust, không port 1:1, học hỏi pattern từ OmniRoute):**
  1. **AI Hub (`/api/ai-hub/*` & `/v1/*` Gateway):**
     - Dùng `trait LlmProvider` + **Universal OpenAI-Compatible Connector** (cấu hình động `base_url + api_key + model_list` trên DB/UI để cắm ngay `Mistral`, `NVIDIA NIM`, `Cerebras`, `Cloudflare Workers AI`, `Pollinations`, `LLM7`... đúng chuẩn ToS, không cần giả lập CLI).
     - Bổ sung **SSE Streaming (`stream: true`)** bằng `reqwest` streaming + `axum::response::Sse`.
     - Bổ sung **Cross-Provider Fallback Chain & Circuit Breaker** (khi provider/key gặp `429`/`5xx`, tạm mở circuit breaker X giây và tự rơi sang provider dự phòng) + **Quota-Aware / Round-Robin Routing**.
     - *(Tùy chọn mở rộng)* Lớp dịch `/v1/messages` (Anthropic format) ↔ `/v1/chat/completions` cho coding agents.
  2. **AgentFlow Orchestrator (`/api/admin/agentflow/*`):**
     - Mô hình hóa workflow execution bằng Rust `enum RunState` (tagged union: `Pending`, `Running`, `WaitingApproval`, `Completed`, `Failed`) và `tokio::spawn` DAG/step runner thay vì state dict rời rạc.
     - CRUD Agents, Workflows, Providers, Workspaces, MCP, Skills bằng `sqlx` + `serde` typed payloads; giữ runtime pairing JWT.
- **Tiêu chí hoàn thành (Gate 9):**
  - `agentflow-admin.spec.ts` và các luồng AI Hub (streaming + fallback giữa ≥ 2 provider free) chạy ổn định trên `platform-server`.

### Phase 10 — Port `Love Lab` & `Anima Arena` (Làm Cuối Cùng) (1–1.5 tuần)
- **Việc cần làm:**
  1. Port toàn bộ endpoints CRUD & session lock (`is_admin_identity`) của **Love Lab Studio** (`/api/love-lab/*`).
  2. Port toàn bộ endpoints & DB persistence của **Anima Arena** (`/api/anima-arena/*`).
- **Tiêu chí hoàn thành (Gate 10):**
  - Playwright & API integration tests của Love Lab và Anima Arena pass 100% trên `platform-server`.

### Phase 11 — Full Rust Cutover, Bỏ `Faction Survival Warfare` & Xóa `dev-backend` Python (3–5 ngày)
- **Việc cần làm:**
  1. Chuyển toàn bộ traffic sang `platform-server`, đối chiếu parity 100% với FastAPI cũ.
  2. **Loại bỏ `Faction Survival Warfare`** (không port sang Rust; gỡ route/engine liên quan).
  3. Xóa thư mục `dev-backend/` (Python) và bỏ cấu hình `PyO3`/`maturin`.
  4. Build 1 Docker image Rust duy nhất (~25–35 MB, runtime ~30–60 MB RAM) deploy lên **Render Free**.

---

## 4. Phạm Vi Để Lại Phát Triển Sau (Backlog Game Bonkimals)

Các chế độ sau **không chuyển đổi trong đợt Đấu Trường đầu tiên**, sẽ bổ sung trực tiếp vào `bm-sim` sau khi Đấu Trường ổn định:
1. **`Color Rush`** (+ 2 map `gummy_spring_box`, `tet_candy_tray` & ký hiệu color-blind-safe).
2. **`Gummy Candy Rush`** (+ 2 map `boba_milk_tea_factory`, `toy_train_station`).
3. **`Party Cup`** (giải đấu xoay vòng cả 3 mode qua `PartyCupManager.tsx`).

---

## 5. Tổng Kết Thứ Tự Ưu Tiên

| Thứ tự | Phase | Trọng tâm | Thời gian ước tính |
| :---: | :--- | :--- | :--- |
| 1 | **Phase 0** | Dựng Cargo (`bm-*`) + `bm-sim-wasm` + `bm_sim_py` (`PyO3`) + CI Docker | 2–3 ngày |
| 2 | **Phase 1** | **CORE:** `bm-protocol`, `RapierWorld`, nối `dev-backend` WS & FE | 1–2 tuần |
| 3 | **Phase 2** | **Feature 1:** Đấu Trường `Plushie Knockout` + 2 Maps Đấu Trường | 1 tuần |
| 4 | **Phase 3** | **Feature 2:** Ragdoll 6 xương + Grab/Throw + Mash + Ledge Grab | 1.5–2 tuần |
| 5 | **Phase 4** | **Feature 3:** Ghost Toy (`Haunt`) + 5 Ground Items rigid-body | 1 tuần |
| 6 | **Phase 5** | **Feature 4:** 8 Plushie Skills + Chaos Cards | 1 tuần |
| 7 | **Phase 6** | **Feature 5:** Best-of-N Arena, Podium, Shaders & Audio | 1 tuần |
| 8 | **Phase 7** | Cutover Bonkimals trên `dev-backend` + `PyO3`, E2E live | 3–5 ngày |
| 9 | **Phase 8** | **Pure Rust BE:** `platform-server` Core (Auth, DB, Tickets, Bonkimals native) | 1–2 tuần |
| 10 | **Phase 9** | **Pure Rust BE:** `AI Hub` & `AgentFlow` (thiết kế thuần Rust) | 2–3 tuần |
| 11 | **Phase 10** | **Pure Rust BE:** Port `Love Lab` & `Anima Arena` (cuối cùng) | 1–1.5 tuần |
| 12 | **Phase 11** | Full Rust Cutover, bỏ `Faction Survival Warfare`, xóa Python BE | 3–5 ngày |
