# Team Climb (2D Co-op Side-Scroller Puzzle Platformer) — MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Xây dựng game platformer giải đố co-op 2D đi ngang (side-scroller) cho 2–6 người kiểu *Pico Park*: cả đội phối hợp **nhảy lên đầu nhau làm bậc thang**, **cùng đứng giữ nhiều nút bấm mở cầu**, **hợp sức đẩy hộp nặng**, lấy chìa khóa và tất cả cùng chạm cửa thoát hiểm qua **4 màn chơi mẫu định nghĩa bằng JSON**.

**Architecture:** Crate Rust độc lập `games/team-climb` (`axum` + `tokio` + `parking_lot` + `core-auth`) chạy vật lý AABB 2D server-authoritative ở **30 Hz** (33.3 ms/tick) để nhảy và chồng đầu mượt mà. 4 màn chơi mẫu đặt trong `games/team-climb/levels/*.json` (nhúng bằng `include_str!` để biên dịch vào 1 binary duy nhất, dễ thêm màn mới). Frontend `src/features/team-climb/` dùng MUI v5 cho Lobby/HUD, `@/core/realtime` cho WS, và HTML5 `<canvas>` 2D + interpolation mượt 60 fps.

**Tech Stack:** Rust (`axum`, `tokio`, `serde`, `serde_json`, `parking_lot`, `core-auth`), React 18, TypeScript 5.8, MUI v5, HTML5 Canvas 2D, Vitest.

**Spec:** User Request — Nhiệm vụ B.3 (Team Climb MVP).

---

## Global Constraints

- **Phạm vi MVP:** Không có hệ thống nối dây thừng phức tạp, không có shop/skin store, không có level editor trên web. Tập trung vật lý nhảy + chồng đầu (player stacking) + nút bấm mở cầu + đẩy hộp nặng + 4 màn JSON có sẵn.
- **Không thêm dependency mới:** Không cần physics engine bên ngoài; AABB 2D tự viết ~200 dòng Rust là ổn định, xác định (deterministic) và dễ tinh chỉnh feel cho platformer kiểu *Pico Park*.
- **Dữ liệu màn chơi chuẩn JSON:** Tách hoàn toàn thiết kế màn chơi sang `games/team-climb/levels/level_01.json` .. `level_04.json` theo schema rõ ràng để thêm màn mới chỉ cần thêm file JSON.
- **Tích hợp chuẩn repo:** Mount vào `bin/platform-api/src/app.rs` dưới `/api/team-climb/*`, hiển thị trên `GameHubPage` và routes `/games/team-climb` + `/games/team-climb/:roomCode` với `IMMERSIVE_GAME_HANDLE`.

## Review Focus

1. **Chồng đầu nhân vật (Player Stacking & Rider Carry):** Khi người B đứng trên đầu người A (`B.bottom ≈ A.top`), người A di chuyển ngang `dx` phải kéo theo người B (và cả người C nếu đứng trên B) đi cùng để tháp người không bị trượt rơi vô lý. Phải giải quyết theo thứ tự từ dưới lên (`sort by y descending`).
2. **Đẩy hộp nặng cần nhiều người (Pushable Box Threshold):** Hộp có thuộc tính `required_pushers` (tự động kẹp `min(box.required_pushers, active_player_count)` để phòng 2 người vẫn qua được màn!). Hộp chỉ trượt khi số player đang đứng sát cùng 1 cạnh và nhấn hướng đẩy `>= required_pushers`.
3. **Mất chìa khóa khi rơi hố:** Nếu người đang giữ chìa khóa rơi xuống vực (`y > level.height + 100`), cả màn tự động reset nhanh sau `0.8s` (hoặc người đó hồi sinh tại checkpoint cùng chìa khóa về vị trí gốc) để không bao giờ bị soft-lock.
4. **Cửa thoát hiểm yêu cầu tất cả người chơi:** Chạm chìa khóa sẽ mở khóa cửa (`door_unlocked = true`); từng người chạm cửa đã mở sẽ bước vào trong (`entered_door = true`). Màn chỉ qua khi `entered_count == active_players.len()`.
5. **Coyote time & Jump buffering:** Thêm `0.10s` coyote time và `0.10s` jump buffer trên server để cảm giác nhảy qua mạng ở 30 Hz vẫn nhạy và dễ chịu.

---

## 1. Core Loop & Rules

### 1.1 Cơ chế phối hợp cốt lõi
- **Nhảy lên đầu nhau:** Mỗi nhân vật là 1 khối vuông thân thiện (`32 × 36 px`) có thể đứng lên đầu đồng đội như một bục di động (`Player-on-Player AABB`).
- **Nút bấm mở cầu (`Button` + `Bridge`):**
  - Mỗi `Bridge` gắn với danh sách `button_ids` (ví dụ cần 2 nút cùng được đè cùng lúc).
  - Nút ở trạng thái `pressed` khi có ít nhất 1 nhân vật hoặc 1 `PushBox` đứng lên trên.
  - Khi tất cả nút liên kết đều `pressed`, cầu hiện ra (rắn, đi qua được); nhả nút cầu biến mất ngay.
- **Hộp nặng (`PushBox`):** Có kích thước `48 × 48` hoặc `64 × 48`, chịu trọng lực, rơi xuống nền được, cần `>= N` người cùng đẩy về 1 phía mới di chuyển. Dùng để chặn nút bấm hoặc làm bục nhảy cao.
- **Chìa khóa (`Key`) & Cửa thoát (`Door`):** 1 nhân vật chạm `Key` sẽ mang chìa khóa bay theo sau đầu. Khi người mang chìa khóa chạm `Door`, cửa mở ra; tất cả người chơi còn lại chạm `Door` là hoàn thành màn và tự chuyển sang màn kế tiếp.

### 1.2 4 Màn chơi mẫu (JSON)
1. **`level_01.json` — "Bậc Thang Đồng Đội" (Stacking Intro):** Các bậc tường cao dần vượt quá độ cao nhảy đơn, buộc 2–3 người chồng đầu lên nhau để lấy chìa khóa trên cao rồi nhảy xuống cửa.
2. **`level_02.json` — "Cây Cầu Niềm Tin" (Multi-Button Bridge):** Hố rộng có 2 cầu nối tiếp; 1–2 người phải đứng giữ 2 nút bấm ở bờ trái để người khác chạy qua lấy chìa khóa và kích hoạt nút giữ cố định ở bờ phải.
3. **`level_03.json` — "Hộp Đá Hợp Lực" (Heavy Box Co-op):** Cần 2 người cùng đẩy hộp nặng qua sườn bằng để đè lên nút giữ cầu, sau đó nhảy từ hộp lên lấy chìa khóa.
4. **`level_04.json` — "Đỉnh Tháp Hỗn Loạn" (Final Combo):** Kết hợp cả 3 cơ chế: đẩy hộp mở cửa phụ → 2 người giữ nút cầu → chồng đầu lấy chìa khóa trên đỉnh → cả đội cùng chạm cửa thoát hiểm.

### 1.3 Điều kiện Thắng / Thua & Reset
- **Qua màn:** Tất cả người chơi đều vào được `Door` đã mở khóa → chuyển sang màn kế tiếp (`level_01` → `level_04`). Qua hết màn 4 → **Victory** (hiển thị tổng thời gian & số lần reset).
- **Reset màn:** Khi bất kỳ ai rơi hố hoặc Host nhấn nút `R` (Restart Level) → toàn bộ vị trí người chơi, hộp, chìa khóa reset về đầu màn hiện tại sau `0.6s`.

---

## 2. Rust Backend Design (`games/team-climb`)

### 2.1 Cấu trúc Crate
```
games/team-climb/
├── Cargo.toml
├── levels/
│   ├── level_01.json
│   ├── level_02.json
│   ├── level_03.json
│   └── level_04.json
└── src/
    ├── lib.rs         # TeamClimbState, router() mount /api/team-climb/*
    ├── protocol.rs    # ClientMsg, ServerMsg, Snapshot DTOs
    ├── level.rs       # LevelDef JSON schema, loader (include_str!), validator
    ├── sim.rs         # TeamClimbSim, 30Hz AABB physics, stacking, buttons, boxes
    ├── room.rs        # RoomManager (2-6 người), 30Hz tokio loop
    └── ws.rs          # Axum WS handler + core-auth ticket & Origin validation
```

### 2.2 Schema JSON cho màn chơi (`level.rs`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RectDef { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ButtonDef { pub id: String, pub x: f32, pub y: f32, pub w: f32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeDef { pub id: String, pub rect: RectDef, pub button_ids: Vec<String> }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxDef { pub id: String, pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub required_pushers: u8 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelDef {
    pub id: String,
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub spawn: (f32, f32),
    pub solids: Vec<RectDef>,
    pub buttons: Vec<ButtonDef>,
    pub bridges: Vec<BridgeDef>,
    pub boxes: Vec<BoxDef>,
    pub key_pos: (f32, f32),
    pub door_rect: RectDef,
}
```

### 2.3 Struct Game State & Vật lý 30 Hz (`sim.rs`)
```rust
#[derive(Debug, Clone, Serialize)]
pub struct ClimbPlayer {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub on_ground: bool,
    pub coyote_timer: f32,
    pub jump_buffer: f32,
    pub entered_door: bool,
    pub standing_on_player: Option<String>,
}

pub struct TeamClimbSim {
    pub level_index: usize,
    pub level: LevelDef,
    pub players: HashMap<String, ClimbPlayer>,
    pub boxes: Vec<BoxState>,
    pub button_states: HashMap<String, bool>,
    pub bridge_active: HashMap<String, bool>,
    pub key_holder: Option<String>,
    pub door_unlocked: bool,
    pub resets: u32,
    pub elapsed_secs: f32,
    pub phase: MatchPhase,
    pub tick: u64,
}
```
- **Vòng lặp 30 Hz (`dt = 1.0 / 30.0`):**
  1. Cập nhật input (`left/right`, `jump_pressed` → nạp `jump_buffer = 0.10`), trọng lực `GRAVITY = 1200.0`, vận tốc nhảy `JUMP_VY = -470.0`, tốc độ chạy `MOVE_SPEED = 210.0`.
  2. Tính `PushBox`: đếm số player đang tiếp xúc cạnh trái/phải của từng hộp và đẩy cùng hướng; nếu `>= min(required_pushers, active_players)` thì dịch chuyển hộp ngang + áp trọng lực cho hộp.
  3. Di chuyển player theo trục X → giải va chạm với `solids`, `bridges` đang mở, `boxes`, và các player khác (kèm truyền `dx` lên các player đang đứng trên đầu mình theo thứ tự `y` giảm dần).
  4. Di chuyển player theo trục Y → giải va chạm trục Y (khi đáp xuống đầu player khác, set `on_ground = true` và `standing_on_player = Some(other_id)`).
  5. Cập nhật trạng thái `buttons` → cập nhật `bridge_active`.
  6. Kiểm tra rơi hố (`y > level.height + 80.0` → reset màn), kiểm tra nhặt `Key`, mở `Door`, và đếm `entered_door`.
  7. Broadcast `ServerMsg::Snapshot` (~1 KB JSON).

### 2.4 HTTP & WebSocket Protocol
- **HTTP:**
  - `POST /api/team-climb/rooms`
  - `POST /api/team-climb/rooms/:code/join`
  - `GET /api/team-climb/ws/:code?ticket=...`
- **Client → Server:** `ready`, `start`, `input { seq, move_x: -1 | 0 | 1, jump_pressed: bool }`, `restart_level`, `rematch`.
- **Server → Client:** `room_state`, `level_init { level_index, total_levels, level: LevelDef }`, `snapshot { tick, players, boxes, button_states, bridge_active, key_holder, door_unlocked, resets, elapsed }`, `level_cleared`, `match_end`.

---

## 3. Frontend Integration (`platform-web`)

### 3.1 Routing & Game Hub
- Thêm entry `team-climb` vào `src/features/game-hub/game-catalog.ts` trỏ tới `/games/team-climb`.
- Thêm lazy routes trong `src/routes/app-router.tsx` với `IMMERSIVE_GAME_HANDLE`:
  - `/games/team-climb` → `TeamClimbLobbyPage`
  - `/games/team-climb/:roomCode` → `TeamClimbRoomPage`

### 3.2 Render 2D Canvas, Input & Interpolation
- Camera tự theo dõi trung tâm nhóm người chơi (`avgX` kẹp theo biên màn chơi) hoặc hiển thị trọn màn (`fit-contain` cho màn `1280 × 720`).
- Interpolation 66 ms (`lerp` giữa 2 snapshot 30 Hz) cho vị trí `players` và `boxes`; khi nhận cờ `reset` lập tức snap không lerp để tránh nhân vật "bay" về đầu màn.
- Phong cách đồ họa phẳng tối giản kiểu *Pico Park*: nền kem/xanh pastel sáng rõ (hỗ trợ Dark/Light mode), mỗi người chơi 1 màu pastel nổi bật với đôi mắt nhìn theo hướng di chuyển, số lượng người cần đẩy hiển thị trực tiếp lên mặt `PushBox` (ví dụ `2P`), nút bấm và cầu nối cùng màu viền để người chơi nhìn phát hiểu ngay nút nào mở cầu nào.
- **HUD overlay (MUI):** Tên màn (`Màn 1/4: Bậc Thang Đồng Đội`), đồng hồ, nút `R — Chơi lại màn` (cho Host), thanh trạng thái số người đã vào cửa (`2/4`).

---

## 4. Step-by-step Tasks

### Task 1: Khởi tạo crate `games/team-climb`, Schema JSON & 4 màn mẫu
**Files:**
- Create: `platform-api/games/team-climb/Cargo.toml`
- Create: `platform-api/games/team-climb/levels/level_01.json` .. `level_04.json`
- Create: `platform-api/games/team-climb/src/level.rs`
- Create: `platform-api/games/team-climb/src/protocol.rs`
- Modify: `platform-api/Cargo.toml`

- [ ] **Step 1:** Viết unit test trong `level.rs` parse cả 4 file JSON, kiểm tra mọi `bridge.button_ids` đều tồn tại trong `level.buttons` và có tọa độ `spawn`/`key_pos`/`door_rect` hợp lệ.
- [ ] **Step 2:** Tạo 4 file JSON màn chơi và triển khai `level.rs` + `protocol.rs`.
- [ ] **Step 3:** Chạy `cargo test -p team-climb` → Expected: PASS.

### Task 2: Triển khai AABB Physics & Co-op Mechanics (`sim.rs`) với TDD
**Files:**
- Create: `platform-api/games/team-climb/src/sim.rs`

- [ ] **Step 1:** Viết 6 unit tests cốt lõi trong `sim.rs`:
  1. `test_player_jumps_and_lands_on_teammate_head_and_rides_dx`
  2. `test_multi_button_bridge_activates_only_when_all_buttons_pressed`
  3. `test_heavy_box_moves_only_when_required_pushers_push_together`
  4. `test_box_on_button_holds_bridge_open`
  5. `test_falling_into_pit_resets_level_and_key`
  6. `test_all_players_entering_unlocked_door_advances_level`
- [ ] **Step 2:** Triển khai `TeamClimbSim::step(dt)`.
- [ ] **Step 3:** Chạy `cargo test -p team-climb` → Expected: 6/6 PASS.

### Task 3: Room Manager, 30Hz Loop, WebSocket & Mount vào `platform-api`
**Files:**
- Create: `platform-api/games/team-climb/src/room.rs`
- Create: `platform-api/games/team-climb/src/ws.rs`
- Create: `platform-api/games/team-climb/src/lib.rs`
- Modify: `platform-api/bin/platform-api/Cargo.toml`
- Modify: `platform-api/bin/platform-api/src/app.rs`

- [ ] **Step 1:** Viết integration test tạo phòng, join tối đa 6 người, xác thực WS ticket/Origin, gửi `restart_level`.
- [ ] **Step 2:** Triển khai `room.rs`, `ws.rs`, `lib.rs` và mount vào `bin/platform-api/src/app.rs`.
- [ ] **Step 3:** Chạy `cargo clippy --workspace --all-targets -- -D warnings && cargo test -p team-climb -p platform-api` → Expected: PASS.

### Task 4: Frontend Lobby, Realtime Hook & Interpolation
**Files:**
- Create: `platform-web/src/features/team-climb/types.ts`
- Create: `platform-web/src/features/team-climb/interpolation.ts`
- Create: `platform-web/src/features/team-climb/interpolation.test.ts`
- Create: `platform-web/src/features/team-climb/useTeamClimbSocket.ts`
- Create: `platform-web/src/features/team-climb/TeamClimbLobbyPage.tsx`
- Create: `platform-web/src/features/team-climb/index.ts`
- Modify: `platform-web/src/routes/app-router.tsx`
- Modify: `platform-web/src/features/game-hub/game-catalog.ts`

- [ ] **Step 1:** Viết Vitest tests cho `interpolation.ts` (kiểm tra lerp mượt và snap ngay khi `resets` tăng).
- [ ] **Step 2:** Triển khai các file trên và gắn route + Game Hub catalog.
- [ ] **Step 3:** Chạy `npm test -- --run src/features/team-climb/` → Expected: PASS.

### Task 5: Frontend 2D Canvas Renderer, HUD & End-to-End Verification
**Files:**
- Create: `platform-web/src/features/team-climb/teamClimbRenderer.ts`
- Create: `platform-web/src/features/team-climb/TeamClimbRoomPage.tsx`

- [ ] **Step 1:** Triển khai `teamClimbRenderer.ts` (vẽ nền, tường, nút & cầu đồng màu, hộp có nhãn `2P`, nhân vật có mắt nhìn theo hướng, chìa khóa, cửa thoát) và `TeamClimbRoomPage.tsx`.
- [ ] **Step 2 (Verification Gate):**
  - Rust BE: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
  - Frontend: `npm run verify:ci`
  - Manual smoke: mở 2 tab chơi hết 4 màn (nhảy lên đầu nhau, giữ nút mở cầu, cùng đẩy hộp nặng, lấy chìa khóa và cùng chạm cửa).
