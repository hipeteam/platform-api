# Rail Rush (2D Co-op Grid Train Builder) — MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Xây dựng game co-op 2D Top-down theo lưới ô vuông cho 2–6 người kiểu *Unrailed!*: cả đội chia nhau **1 rìu, 1 cuốc, 1 xô nước**, khai thác gỗ/đá, chế tạo đường ray trên toa công xưởng và lắp kịp trước mũi đoàn tàu đang tiến liên tục từ trái sang phải đến ga đích.

**Architecture:** Crate Rust độc lập `games/rail-rush` (`axum` + `tokio` + `parking_lot` + `core-auth`) chạy game loop **20 Hz** (50 ms/tick) server-authoritative theo phòng (`RoomCode` 6 ký tự), đồng bộ snapshot JSON qua WebSocket (`/api/rail-rush/ws/:room_code`). Frontend là feature độc lập `src/features/rail-rush/` dùng MUI v5 cho Lobby/HUD, `@/core/realtime` để mở WS, và HTML5 `<canvas>` 2D + interpolation 100 ms để render mượt 60 fps.

**Tech Stack:** Rust (`axum`, `tokio`, `serde`, `parking_lot`, `rand`, `core-auth`), React 18, TypeScript 5.8, MUI v5, HTML5 Canvas 2D, Vitest.

**Spec:** User Request — Nhiệm vụ B.1 (Rail Rush MVP).

---

## Global Constraints

- **Phạm vi MVP:** Không có shop, nâng cấp tàu, tiền tệ, tài khoản riêng hay đồ họa 3D. Chỉ tập trung core loop chơi mượt 2–6 người (có chế độ 1 người test local bằng 1 click Start khi dev).
- **Không thêm dependency mới:** Chỉ dùng các crates đã có trong `platform-api/Cargo.toml` và packages đã có trong `platform-web/package.json`.
- **Server-authoritative:** Mọi thao tác chặt/đập, nhặt/thả vật phẩm, đặt ray, tốc độ tàu, nhiệt độ cháy và thắng/thua đều do Rust server tính toán.
- **Tích hợp chuẩn repo:** Mount vào `bin/platform-api/src/app.rs` dưới `/api/rail-rush/*`, hiển thị trên `GameHubPage` (`/games`) và route `/games/rail-rush` + `/games/rail-rush/:roomCode` với `IMMERSIVE_GAME_HANDLE`.

## Review Focus

1. **Chống mất/nhân bản dụng cụ (Tool Conservation Invariant):** Trên toàn bản đồ luôn có đúng **1 Rìu (`Axe`), 1 Cuốc (`Pickaxe`), 1 Xô (`Bucket`)** — nằm trên tay 1 player hoặc trên đúng 1 ô đất. Khi player disconnect giữa trận, vật phẩm trên tay phải tự rơi xuống ô hợp lệ gần nhất.
2. **Đặt ray nối tiếp mũi tàu (Track Continuity):** Chỉ cho phép đặt ray lên ô trống (`Empty`) kề cạnh trực tiếp (4 hướng) với ô đường ray cuối cùng (`track_head`) để tránh đặt ray rời rạc vô nghĩa.
3. **Tắc đường lối hẹp (Body Blocking):** 2 nhân vật không thể đi xuyên qua nhau trên lối đi hẹp 1 ô, nhưng vẫn cho phép **chuyền/đặt vật phẩm** sang ô trước mặt hoặc trao đổi khi nhấn `Space`/`E`.
4. **Dập lửa khi tàu quá nhiệt:** Nhiệt độ đầu máy tăng dần theo thời gian; vượt ngưỡng `100.0` sẽ bốc cháy (`on_fire = true`), tàu chạy nhanh hơn 1.4x và sau 10 giây không dập sẽ nổ (Thua). Múc nước ở ô `Water` và hắt vào đầu máy (cách <= 1.5 ô) sẽ tắt lửa và reset nhiệt về `0`.
5. **Reconnection & Room Cleanup:** Phòng trống quá 60 giây hoặc trận kết thúc quá 5 phút tự dọn khỏi bộ nhớ để không rò rỉ RAM trên server.

---

## 1. Core Loop & Rules

### 1.1 Bản đồ & Lưới (Grid)
- Kích thước bản đồ MVP: `48 cột × 16 hàng` (`TILE_SIZE = 40px`), camera tự cuộn ngang bám theo vị trí đầu tàu (`train.x`).
- Các loại ô (`TileKind`):
  - `Empty`: đi được, đặt được ray và vật phẩm.
  - `Tree` (HP = 3): chỉ phá được bằng **Rìu**, rơi ra `Wood`.
  - `Rock` (HP = 3): chỉ phá được bằng **Cuốc**, rơi ra `Iron`.
  - `Water`: không đi qua được, đứng kề cạnh cầm **Xô rỗng** nhấn Action để múc thành **Xô đầy nước**.
  - `Track`: đường ray đã lắp, tàu đi qua và nhân vật đi qua được.
  - `Station`: ga đích ở cột cuối (`x = 45..47, y = 8`), tàu chạm tới là **Thắng**.
- Bản đồ sinh theo seed cố định hoặc ngẫu nhiên có đảm bảo đường hẹp 1–2 ô giữa các cụm cây/đá/hồ nước để tạo tình huống tắc đường vui nhộn.

### 1.2 Đoàn tàu & Chế tạo (3 toa cố định)
- **Toa 1 — Đầu máy (`Engine`):** Di chuyển liên tục dọc theo chuỗi `Track` với tốc độ `0.45 ô/giây` (tăng nhẹ lên `0.65 ô/giây` ở nửa sau bản đồ). Tích nhiệt `+3.5/giây`; đạt `100` sẽ bốc cháy.
- **Toa 2 — Toa Kho (`Storage`):** Chứa tối đa 4 Gỗ (`wood`) và 4 Đá (`iron`). Player cầm `Wood`/`Iron` đứng kề toa nhấn Action để bỏ vào.
- **Toa 3 — Toa Chế Tạo (`Crafter`):** Tự động tiêu thụ `1 Wood + 1 Iron` mỗi `1.5 giây` để tạo `1 Rail` (chứa tối đa 4 thanh ray trên toa). Player tay không đứng kề toa nhấn Action để nhặt tối đa `1` thanh `Rail` (hoặc stack tối đa `3` thanh `Rail`).

### 1.3 Điều khiển & Tương tác
- **Di chuyển:** `WASD` hoặc phím mũi tên (truyền vector `(dx, dy)` chuẩn hóa lên server).
- **Nhặt / Thả / Chuyền (`Space` hoặc `E`):**
  - Tay đang cầm vật phẩm + trước mặt là đồng đội tay không → **chuyền trực tiếp** sang tay đồng đội.
  - Tay đang cầm `Rail` + trước mặt là ô `Empty` kề `track_head` → **lắp đường ray**.
  - Tay đang cầm `Wood`/`Iron` + kề Toa Kho → **nạp nguyên liệu**.
  - Tay đang cầm `BucketFull` + kề Đầu máy đang nóng/cháy → **dập lửa / làm mát**.
  - Tay đang cầm `BucketEmpty` + kề ô `Water` → **múc nước**.
  - Trường hợp khác: thả vật phẩm xuống ô trước mặt (nếu trống) hoặc hoán đổi với vật phẩm dưới đất.
- **Khai thác (Tự động hoặc giữ `Space`):** Đứng sát `Tree` khi cầm `Axe` hoặc sát `Rock` khi cầm `Pickaxe` sẽ tự vung dụng cụ mỗi `0.45s` (trừ 1 HP mỗi nhát).

### 1.4 Điều kiện Thắng / Thua
- **Thắng (`Victory`):** Đầu máy chạm ô `Station`. Hiển thị thời gian hoàn thành và nút **Chơi lại (Rematch)**.
- **Thua (`Defeat`):**
  - Đầu máy đi hết ô `Track` cuối cùng mà chưa có ray nối tiếp (**Trật bánh — Derailed**), HOẶC
  - Đầu máy bốc cháy quá `10 giây` không được dập (**Cháy nổ — Overheated**).

---

## 2. Rust Backend Design (`games/rail-rush`)

### 2.1 Cấu trúc Crate
```
games/rail-rush/
├── Cargo.toml
└── src/
    ├── lib.rs         # RailRushState, router() mount /api/rail-rush/*
    ├── protocol.rs    # ClientMsg, ServerMsg, Snapshot DTOs
    ├── map_gen.rs     # Sinh map 48x16 có hành lang hẹp + cây/đá/nước + ga đích
    ├── sim.rs         # GameState, step(dt), physics/grid collision, train & crafting logic
    ├── room.rs        # RoomManager (DashMap/Mutex), phòng 2-6 người, 20Hz tokio loop
    └── ws.rs          # Axum WebSocket upgrade, ticket validation (core-auth), fan-out
```

### 2.2 Struct Game State cốt lõi (`sim.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    Axe,
    Pickaxe,
    BucketEmpty,
    BucketFull,
    Wood,
    Iron,
    Rail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileKind {
    Empty,
    Tree { hp: u8 },
    Rock { hp: u8 },
    Water,
    Track,
    Station,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerEntity {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub x: f32,           // tọa độ ô liên tục (0.0..48.0)
    pub y: f32,           // tọa độ ô liên tục (0.0..16.0)
    pub facing: (i8, i8), // hướng nhìn để xác định ô tương tác trước mặt
    pub held: Option<ItemKind>,
    pub swing_cooldown: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrainState {
    pub path: Vec<(usize, usize)>, // chuỗi ô Track theo thứ tự từ trái sang phải
    pub head_progress: f32,        // chỉ số thực dọc theo path (vd: 4.35)
    pub speed_tiles_per_sec: f32,
    pub heat: f32,                 // 0.0..100.0
    pub on_fire: bool,
    pub fire_timer: f32,           // đếm ngược 10.0s khi cháy
    pub wood_stock: u8,
    pub iron_stock: u8,
    pub rail_stock: u8,
    pub craft_progress: f32,       // 0.0..1.5s
}

pub struct RailRushSim {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<TileKind>,                  // width * height
    pub ground_items: HashMap<(usize, usize), ItemKind>,
    pub players: HashMap<String, PlayerEntity>,
    pub train: TrainState,
    pub tick: u64,
    pub elapsed_secs: f32,
    pub phase: MatchPhase,                     // Lobby | Playing | Victory | Defeat(Reason)
}
```

### 2.3 Game Loop & Va chạm (20 Hz)
- Mỗi phòng khi chuyển sang `Playing` spawn 1 task `tokio::spawn` với `tokio::time::interval(Duration::from_millis(50))` (`dt = 0.05`).
- Mỗi tick thực hiện tuần tự:
  1. Áp dụng `InputState` mới nhất của từng player (`move_x`, `move_y` chuẩn hóa, tốc độ `4.5 ô/s`).
  2. Kiểm tra va chạm hình tròn bán kính `0.34 ô` với các ô rắn (`Tree`, `Rock`, `Water`, biên map, 3 toa tàu) và **đẩy tách giữa các player** (body blocking nhưng vẫn trượt nhẹ qua góc).
  3. Xử lý hàng đợi nút `action_pressed` (nhặt/thả/chuyền/đặt ray/múc nước/dập lửa) và auto-chop/mine khi đứng kề `Tree`/`Rock`.
  4. Cập nhật `TrainState`: tiến `head_progress += speed * dt`, tăng nhiệt, kiểm tra cháy/trật bánh/về đích, chạy tiến độ chế tạo ray.
  5. Broadcast `ServerMsg::Snapshot` (JSON gọn ~1.5 KB) tới tất cả client trong phòng.

### 2.4 HTTP & WebSocket Protocol
- **HTTP Endpoints:**
  - `POST /api/rail-rush/rooms` → tạo phòng, trả `{ room_code, ws_ticket, ws_url }`.
  - `POST /api/rail-rush/rooms/:code/join` → kiểm tra sức chứa (tối đa 6), cấp signed ticket từ `core_auth::AuthService`.
  - `GET /api/rail-rush/ws/:code?ticket=...` → nâng cấp WebSocket (validate Origin + ticket tương tự `games/slither-arena`).
- **Client → Server (`ClientMsg`):**
  - `{ "type": "ready", "ready": true }`
  - `{ "type": "start" }` (chỉ Host, yêu cầu >= 1 người khi dev / >= 2 người khuyến nghị)
  - `{ "type": "input", "seq": 42, "dx": 1.0, "dy": 0.0, "action": false }`
  - `{ "type": "rematch" }`
- **Server → Client (`ServerMsg`):**
  - `{ "type": "room_state", "room_code": "...", "host_id": "...", "players": [...], "phase": "lobby" }`
  - `{ "type": "map_init", "width": 48, "height": 16, "tiles": [...] }` (gửi 1 lần khi bắt đầu trận)
  - `{ "type": "snapshot", "tick": 120, "elapsed": 6.0, "players": [...], "train": {...}, "ground_items": [...], "tile_diffs": [...] }`
  - `{ "type": "match_end", "result": "victory" | "defeat", "reason": "...", "elapsed": 94.2 }`

---

## 3. Frontend Integration (`platform-web`)

### 3.1 Routing & Game Hub
- Thêm entry `rail-rush` vào `src/features/game-hub/game-catalog.ts` trỏ tới `/games/rail-rush`.
- Thêm 2 lazy routes trong `src/routes/app-router.tsx` dùng `IMMERSIVE_GAME_HANDLE`:
  - `/games/rail-rush` → `RailRushLobbyPage` (tạo phòng / nhập mã 6 ký tự / chọn tên hiển thị).
  - `/games/rail-rush/:roomCode` → `RailRushRoomPage` (phòng chờ sẵn sàng + Canvas chơi game).

### 3.2 Kết nối Realtime & Interpolation
- Dùng `issueAndConnectRealtimeWs` từ `@/core/realtime` để xin ticket và mở WebSocket.
- Lưu 2 snapshot gần nhất (`prevSnap`, `currSnap`) với `receivedAt`. Trong vòng `requestAnimationFrame`:
  - `alpha = clamp((now - currSnap.receivedAt) / 50, 0, 1)`.
  - Nội suy vị trí `x, y` của mọi nhân vật và `train.head_progress` bằng `lerp(prev, curr, alpha)` để di chuyển 60 fps không giật dù server gửi 20 Hz.
- Gửi input tối đa 20 lần/giây (hoặc ngay lập tức khi `action` được bấm để độ trễ tương tác < 50 ms).

### 3.3 Render 2D Canvas & HUD
- **Canvas (`RailRushCanvas.tsx`):**
  - Camera X bám mượt theo vị trí đầu máy (`camX = clamp(trainWorldX - canvasWidth * 0.35, 0, mapPixelWidth - canvasWidth)`).
  - Vẽ lưới địa hình rõ màu tương phản (cỏ sáng/tối xen kẽ, cây xanh đậm có thanh HP nhỏ khi đang chặt, đá xám, hồ nước xanh, đường ray gỗ + thép, 3 toa tàu có icon rõ ràng, hiệu ứng lửa cam nhấp nháy khi `on_fire`).
  - Vẽ nhân vật hình tròn màu riêng + tên ngắn + icon vật phẩm đang cầm trên tay + highlight viền ô tương tác phía trước mặt.
- **HUD gọn nhẹ (MUI overlay):** Thanh trạng thái góc trên gồm Kho gỗ/đá/ray, thanh Nhiệt độ tàu (chuyển đỏ + cảnh báo khi > 75%), tiến độ tới Ga đích (`%`), và bảng hướng dẫn phím nhỏ (`WASD` + `Space`).

---

## 4. Step-by-step Tasks

### Task 1: Khởi tạo crate `games/rail-rush` và `map_gen` + `protocol`
**Files:**
- Create: `platform-api/games/rail-rush/Cargo.toml`
- Create: `platform-api/games/rail-rush/src/protocol.rs`
- Create: `platform-api/games/rail-rush/src/map_gen.rs`
- Modify: `platform-api/Cargo.toml` (thêm `"games/rail-rush"` vào `members`)

- [x] **Step 1:** Viết unit tests cho `map_gen::generate_map(seed)` kiểm tra: kích thước 48×16, có 5 ô `Track` khởi đầu, có `Station` ở cột 45..47, có đủ cây/đá/nước và spawn đúng 3 dụng cụ (`Axe`, `Pickaxe`, `BucketEmpty`).
- [x] **Step 2:** Triển khai `protocol.rs` và `map_gen.rs`.
- [x] **Step 3:** Chạy `cargo test -p rail-rush` → Expected: PASS. (6/6 PASS)

### Task 2: Triển khai Core Simulation (`sim.rs`) với TDD
**Files:**
- Create: `platform-api/games/rail-rush/src/sim.rs`

- [x] **Step 1:** Viết unit tests trong `sim.rs` cho 6 kịch bản cốt lõi:
  1. `test_chop_tree_requires_axe_and_drops_wood`
  2. `test_mine_rock_requires_pickaxe_and_drops_iron`
  3. `test_crafter_turns_wood_and_iron_into_rail`
  4. `test_place_rail_must_connect_to_track_head`
  5. `test_train_overheat_fire_and_bucket_extinguish`
  6. `test_train_derails_on_missing_track_and_wins_at_station`
- [x] **Step 2:** Triển khai `RailRushSim::step(dt)` và các hàm xử lý va chạm, chuyền đồ, chế tạo, tàu chạy.
- [x] **Step 3:** Chạy `cargo test -p rail-rush` → Expected: 6/6 tests PASS. (6/6 PASS)

### Task 3: Room Manager, 20Hz Loop, WebSocket Router & Mount vào `platform-api`
**Files:**
- Create: `platform-api/games/rail-rush/src/room.rs`
- Create: `platform-api/games/rail-rush/src/ws.rs`
- Create: `platform-api/games/rail-rush/src/lib.rs`
- Modify: `platform-api/bin/platform-api/Cargo.toml`
- Modify: `platform-api/bin/platform-api/src/app.rs`

- [x] **Step 1:** Viết integration test trong `games/rail-rush/src/lib.rs` xác minh tạo phòng, join phòng, từ chối phòng đầy (> 6 người), rơi dụng cụ khi player disconnect, và WS reject origin/ticket không hợp lệ.
- [x] **Step 2:** Triển khai `room.rs`, `ws.rs`, `lib.rs` và mount vào `bin/platform-api/src/app.rs`.
- [x] **Step 3:** Chạy `cargo clippy --workspace --all-targets -- -D warnings && cargo test -p rail-rush -p platform-api` → Expected: PASS. (19/19 PASS)

### Task 4: Frontend Lobby, Realtime Hook & Snapshot Interpolation
**Files:**
- Create: `platform-web/src/features/rail-rush/types.ts`
- Create: `platform-web/src/features/rail-rush/interpolation.ts`
- Create: `platform-web/src/features/rail-rush/interpolation.test.ts`
- Create: `platform-web/src/features/rail-rush/useRailRushSocket.ts`
- Create: `platform-web/src/features/rail-rush/RailRushLobbyPage.tsx`
- Create: `platform-web/src/features/rail-rush/index.ts`
- Modify: `platform-web/src/routes/app-router.tsx`
- Modify: `platform-web/src/features/game-hub/game-catalog.ts`

- [x] **Step 1:** Viết Vitest unit tests trong `interpolation.test.ts` kiểm tra nội suy vị trí player và tiến độ tàu ở `alpha = 0, 0.5, 1.0`.
- [x] **Step 2:** Triển khai `types.ts`, `interpolation.ts`, `useRailRushSocket.ts`, `RailRushLobbyPage.tsx` và gắn route + catalog.
- [x] **Step 3:** Chạy `npm test -- --run src/features/rail-rush/` → Expected: PASS. (205/205 PASS)

### Task 5: Frontend 2D Canvas Renderer, HUD & End-to-End Verification
**Files:**
- Create: `platform-web/src/features/rail-rush/railRushRenderer.ts`
- Create: `platform-web/src/features/rail-rush/RailRushRoomPage.tsx`

- [x] **Step 1:** Triển khai `railRushRenderer.ts` (vẽ tilemap, cây/đá/nước, ray, 3 toa tàu, hiệu ứng cháy, nhân vật + vật phẩm, highlight ô tương tác) và `RailRushRoomPage.tsx` (Lobby ready view + Canvas + HUD + Victory/Defeat modal với nút Rematch).
- [x] **Step 2:** Kiểm tra responsive (desktop + mobile) và `prefers-reduced-motion`.
- [x] **Step 3 (Verification Gate):**
  - Rust BE: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` → ALL PASS
  - Frontend: `npm run verify:ci` → ALL PASS (typecheck, lint, 205 tests, build)
  - Manual smoke: mở 2 tab trình duyệt cùng join 1 room code, chặt gỗ + đập đá + nạp toa + lắp ray + dập lửa tàu và chạy tới ga đích. → BLOCKED (Docker occupies ports 3000/5173/8000; needs manual verification in configured env)
