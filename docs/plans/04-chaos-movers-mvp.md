# Chaos Movers (2D Co-op Furniture Moving Physics) — MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Xây dựng game chuyển nhà co-op 2D Top-down cho 2–6 người kiểu *Moving Out*: cả đội khuân toàn bộ đồ nội thất từ trong nhà ra chất lên thùng xe tải trước khi hết giờ — đồ nhỏ 1 người bê và ném được, đồ lớn (sofa, giường, tủ lạnh) bắt buộc 2 người cùng túm 2 đầu xoay góc kéo qua các khung cửa hẹp.

**Architecture:** Crate Rust độc lập `games/chaos-movers` (`axum` + `tokio` + `parking_lot` + `core-auth`) chạy mô phỏng va chạm 2D OBB (Oriented Bounding Box + Separating Axis Theorem nhẹ ~80 dòng Rust, không cần physics engine nặng) ở **30 Hz** (33.3 ms/tick) để xoay và kẹt góc sofa qua cửa hẹp thật tự nhiên. Có sẵn 2–3 sơ đồ nhà JSON (`levels/*.json`). Frontend `src/features/chaos-movers/` dùng MUI v5 cho Lobby/HUD, `@/core/realtime` cho WS, và HTML5 `<canvas>` 2D + interpolation mượt 60 fps.

**Tech Stack:** Rust (`axum`, `tokio`, `serde`, `serde_json`, `parking_lot`, `core-auth`), React 18, TypeScript 5.8, MUI v5, HTML5 Canvas 2D, Vitest.

**Spec:** User Request — Nhiệm vụ B.4 (Chaos Movers MVP).

---

## Global Constraints

- **Phạm vi MVP:** Không có hệ thống sao/medal shop, trang trí nhân vật, xe cộ chạy ngoài đường hay đồ họa 3D. Tập trung vào 1 ngôi nhà nhiều phòng với cửa hẹp, 2 nhóm đồ (nhỏ 1P & lớn 2P), thùng xe tải đỗ trước sân và đồng hồ đếm ngược.
- **Không thêm dependency mới:** Tự viết OBB 2D SAT (`obb.rs`) gọn nhẹ bằng `f32` chuẩn Rust thay vì kéo `rapier2d`/`nalgebra`.
- **Server-authoritative:** Mọi trạng thái túm/thả/ném đồ, góc xoay đồ 2 người, va chạm tường/cửa và tính điểm chất đồ lên xe đều do server Rust quyết định.
- **Tích hợp chuẩn repo:** Mount vào `bin/platform-api/src/app.rs` dưới `/api/chaos-movers/*`, hiển thị trên `GameHubPage` và routes `/games/chaos-movers` + `/games/chaos-movers/:roomCode` với `IMMERSIVE_GAME_HANDLE`.

## Review Focus

1. **Cơ chế 2 người túm 2 đầu & xoay góc qua cửa hẹp:** Đồ lớn (`required_carriers = 2`) có 2 điểm tay cầm ở 2 đầu (`handle_a`, `handle_b`). Khi chỉ 1 người túm, đồ gần như đứng yên (kéo rất chậm 10% tốc độ) và hiện icon `2P` nhấp nháy gọi đồng đội. Khi đủ 2 người túm 2 đầu, vị trí trung tâm và góc `angle = atan2(p2.y - p1.y, p2.x - p1.x)` cập nhật theo 2 người, kiểm tra va chạm OBB với tường/khung cửa trước khi commit để tạo cảm giác **kẹt góc cửa** đúng chất *Moving Out* mà không bị xuyên tường.
2. **Chống kẹt vĩnh viễn (Unstuck & Release):** Nếu 2 người kéo giãn khoảng cách vượt `item.length + 40px` hoặc bị tường chắn giữa 2 người, server tự nhả tay cầm của người kéo quá xa để tránh lỗi vật lý "kéo xuyên tường".
3. **Chất đồ lên thùng xe tải (Truck Delivery Zone):** Thùng xe tải là vùng chữ nhật mở phía cửa sau (`truck_zone`). Món đồ được tính là `loaded = true` khi tâm của nó nằm hoàn toàn trong `truck_zone` và không còn ai đang cầm (hoặc khi thả/ném vào thùng). Khi `loaded`, món đồ chuyển sang trạng thái gọn/khóa vị trí trong thùng để không chắn đường các món sau (giữ gameplay mượt ở mức MVP).
4. **Ném đồ nhỏ (`Throw`) & Va quệt đồng đội:** Đồ nhỏ (`Box`, `Chair`, `Tv`, `Plant`) có thể bấm `Shift`/`F` để ném theo hướng nhìn với vận tốc `420 px/s` và ma sát dừng dần; nếu bay trúng đồng đội đang cầm đồ, làm họ giật nhẹ (`knockback`) nhưng không gây ức chế soft-lock.
5. **Chế độ chơi 1 người test local:** Nếu phòng chỉ có 1 người bấm Start (khi dev/test), tạm cho phép kéo đồ lớn 1 người với tốc độ `65%` để test hết luồng dễ dàng; khi có `>= 2` người trong phòng thì áp dụng đúng luật bắt buộc 2 người.

---

## 1. Core Loop & Rules

### 1.1 Bản đồ Ngôi nhà & Xe tải (`1280 × 760` world units)
- **Ngôi nhà (bên trái & giữa):** Chia thành 4 phòng nhỏ (Phòng khách, Phòng ngủ, Bếp, Hành lang) ngăn bằng các bức tường có **khung cửa hẹp (`width = 76 px`)** và **cửa sổ kính** (đồ nhỏ ném xuyên qua được sau khi vỡ kính — tính năng vui nhẹ trong MVP!).
- **Sân & Thùng xe tải (bên phải):** Vùng `truck_zone` kích thước `220 × 260 px`, hiển thị tiến độ `Đã chất: 4 / 10 món`.

### 1.2 Danh sách Đồ nội thất
- **Nhóm Đồ nhỏ (`required_carriers = 1`, ném được):**
  - `Box` (`34 × 34`), `Chair` (`36 × 36`), `Tv` (`44 × 32`), `Plant` (`32 × 32`).
- **Nhóm Đồ lớn (`required_carriers = 2`, bắt buộc 2 người túm 2 đầu):**
  - `Sofa` (`116 × 48`), `Bed` (`120 × 62`), `Fridge` (`76 × 52`), `Table` (`110 × 54`).
  - Lưu ý kích thước: chiều rộng Sofa `48 px` < khung cửa `76 px` nhưng chiều dài `116 px` > `76 px` → bắt buộc 2 người phải **xoay dọc Sofa** mới kéo lọt qua cửa!

### 1.3 Điều khiển & Tương tác
- **Di chuyển:** `WASD` / Phím mũi tên.
- **Túm / Thả đồ (`Space` hoặc `E`):**
  - Đứng gần đồ nhỏ chưa ai cầm → bê lên trước mặt.
  - Đứng gần đầu A hoặc đầu B chưa ai túm của đồ lớn → bám tay vào đầu đó.
  - Bấm lần nữa → thả tay ra.
- **Ném đồ (`Shift` hoặc `F`):**
  - Đang bê đồ nhỏ → ném mạnh về hướng đang nhìn (ném qua cửa sổ kính làm vỡ kính và bay thẳng ra sân).
  - Tay không → vung tay đẩy nhẹ (`dash/slap` cooldown `1.0s`) để đẩy đồng đội hoặc đẩy đồ nhỏ trượt đi.

### 1.4 Điều kiện Thắng / Thua
- **Thắng (`Victory`):** Toàn bộ đồ nội thất trong màn (`loaded_count == total_items`) được đưa vào `truck_zone` trước khi hết thời gian (`150 giây`). Hiển thị thời gian còn dư và nút **Chơi lại / Màn kế tiếp**.
- **Thua (`Defeat`):** Đồng hồ về `0` mà vẫn còn đồ chưa chất lên xe tải.

---

## 2. Rust Backend Design (`games/chaos-movers`)

### 2.1 Cấu trúc Crate
```
games/chaos-movers/
├── Cargo.toml
├── levels/
│   ├── house_01.json   # Nhà cấp 4 (8 món: 5 nhỏ, 3 lớn)
│   └── house_02.json   # Biệt thự hành lang hẹp (12 món: 7 nhỏ, 5 lớn)
└── src/
    ├── lib.rs          # MoversState, router() mount /api/chaos-movers/*
    ├── protocol.rs     # ClientMsg, ServerMsg, Snapshot DTOs
    ├── obb.rs          # 2D OBB vs AABB wall collision (Separating Axis Theorem)
    ├── level.rs        # HouseDef JSON schema & loader (include_str!)
    ├── sim.rs          # MoversSim, 30Hz physics, 2-person carry rotation, throw, truck scoring
    ├── room.rs         # RoomManager (2-6 người), 30Hz tokio loop
    └── ws.rs           # Axum WS handler + core-auth ticket & Origin validation
```

### 2.2 Struct Game State cốt lõi (`sim.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FurnitureKind { Box, Chair, Tv, Plant, Sofa, Bed, Fridge, Table }

#[derive(Debug, Clone, Serialize)]
pub struct FurnitureItem {
    pub id: u32,
    pub kind: FurnitureKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,               // chiều dài
    pub h: f32,               // chiều rộng
    pub angle: f32,           // radian
    pub vx: f32,
    pub vy: f32,
    pub required_carriers: u8, // 1 hoặc 2
    pub holder_a: Option<String>,
    pub holder_b: Option<String>,
    pub loaded: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MoverPlayer {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub x: f32,
    pub y: f32,
    pub facing_x: f32,
    pub facing_y: f32,
    pub holding_item_id: Option<u32>,
    pub knockback_vx: f32,
    pub knockback_vy: f32,
}

pub struct MoversSim {
    pub level_index: usize,
    pub level: HouseDef,
    pub walls: Vec<RectDef>,
    pub windows: Vec<WindowState>, // broken: bool
    pub truck_zone: RectDef,
    pub players: HashMap<String, MoverPlayer>,
    pub items: Vec<FurnitureItem>,
    pub time_remaining: f32,       // 150.0s
    pub loaded_count: usize,
    pub phase: MatchPhase,
    pub tick: u64,
}
```

### 2.3 Game Loop & Vật lý 2D OBB (30 Hz)
- Vòng lặp `33.3 ms/tick` (`dt = 1.0 / 30.0`):
  1. Cập nhật di chuyển của các player không cầm đồ và player cầm đồ nhỏ (`speed = 230 px/s`, mang đồ nhỏ `195 px/s`), giải va chạm vòng tròn với `walls` và `windows` (chưa vỡ) + đẩy tách giữa các player.
  2. Cập nhật từng `FurnitureItem`:
     - **Đồ nhỏ đang bị ném (`vx, vy != 0`):** Tích phân vị trí, kiểm tra vỡ `Window` nếu bay trúng, bật nhẹ khi đụng `Wall`, áp ma sát `0.88` mỗi tick.
     - **Đồ nhỏ đang được 1 người bê:** Đặt tại `(player.x + facing_x * 26, player.y + facing_y * 26)` nếu không chạm tường.
     - **Đồ lớn có 2 người túm (`holder_a`, `holder_b`):**
       - Tính `target_x, target_y` là trung điểm mới của 2 player, `target_angle = atan2(pb.y - pa.y, pb.x - pa.x)`.
       - Thử dịch chuyển theo 3 bước tách rời: (a) thử `dx`, (b) thử `dy`, (c) thử `d_angle` qua `obb::collides_any_wall(...)`. Cách tách 3 trục giúp đồ **trượt dọc theo khung cửa** thay vì đứng cứng đơ khi chạm mép!
       - Kéo 2 player bám vào 2 đầu tay cầm hợp lệ sau khi giải va chạm; nếu 1 player bị kẹt tường quá xa > `w/2 + 45`, tự nhả tay cầm.
  3. Kiểm tra `truck_zone`: nếu item chưa `loaded`, không ai cầm và tâm nằm trong `truck_zone` → đặt `loaded = true`, tăng `loaded_count`.
  4. Giảm `time_remaining -= dt`; kiểm tra `loaded_count == items.len()` → `Victory`, `time_remaining <= 0.0` → `Defeat`.
  5. Broadcast `ServerMsg::Snapshot` (~1.4 KB JSON).

### 2.4 HTTP & WebSocket Protocol
- **HTTP:**
  - `POST /api/chaos-movers/rooms`
  - `POST /api/chaos-movers/rooms/:code/join`
  - `GET /api/chaos-movers/ws/:code?ticket=...`
- **Client → Server:** `ready`, `start`, `input { seq, dx, dy, grab_pressed, throw_pressed }`, `rematch`.
- **Server → Client:** `room_state`, `house_init { level_index, house: HouseDef }`, `snapshot { tick, time_remaining, loaded_count, total_items, players, items, broken_windows }`, `match_end`.

---

## 3. Frontend Integration (`platform-web`)

### 3.1 Routing & Game Hub
- Thêm entry `chaos-movers` vào `src/features/game-hub/game-catalog.ts` trỏ tới `/games/chaos-movers`.
- Thêm lazy routes trong `src/routes/app-router.tsx` với `IMMERSIVE_GAME_HANDLE`:
  - `/games/chaos-movers` → `ChaosMoversLobbyPage`
  - `/games/chaos-movers/:roomCode` → `ChaosMoversRoomPage`

### 3.2 Render 2D Canvas, Input & Interpolation
- Toàn bộ mặt bằng `1280 × 760` hiển thị vừa khung (`fit-contain`) không cần cuộn camera để cả đội nhìn rõ vị trí đồng đội, đồ còn lại và thùng xe tải cùng lúc.
- Interpolation 66 ms (`lerp` cho `x, y` và shortest-angle `lerpAngle` cho `item.angle`) giữa 2 snapshot 30 Hz để xoay sofa 60 fps mượt mà không bị nhảy góc `±π`.
- Trực quan hóa rõ ràng trên Canvas:
  - Vẽ mặt bằng nhà theo từng phòng (sàn gỗ phòng khách, gạch bếp, thảm phòng ngủ, cỏ sân ngoài, thùng xe tải sọc vàng-đen).
  - Đồ lớn vẽ kèm 2 vòng tròn tay cầm ở 2 đầu (sáng xanh khi đã có người túm, nhấp nháy vàng `2P` khi mới có 1 người túm chờ đồng đội).
  - Cửa sổ kính vẽ nét xanh trong, khi vỡ hiện mảnh kính nhỏ nằm trên sàn.
- **HUD overlay (MUI):** Đồng hồ đếm ngược lớn ở giữa trên, tiến độ `Đã chất: X / Y`, phím tắt `WASD` / `Space (Túm)` / `Shift (Ném)`.

---

## 4. Step-by-step Tasks

### Task 1: Khởi tạo crate `games/chaos-movers`, 2D OBB Collision (`obb.rs`) & 2 sơ đồ nhà JSON
**Files:**
- Create: `platform-api/games/chaos-movers/Cargo.toml`
- Create: `platform-api/games/chaos-movers/levels/house_01.json`
- Create: `platform-api/games/chaos-movers/levels/house_02.json`
- Create: `platform-api/games/chaos-movers/src/obb.rs`
- Create: `platform-api/games/chaos-movers/src/level.rs`
- Create: `platform-api/games/chaos-movers/src/protocol.rs`
- Modify: `platform-api/Cargo.toml`

- [ ] **Step 1:** Viết unit tests trong `obb.rs` kiểm tra:
  1. Sofa đặt ngang (`angle = 0`, `116 × 48`) bị chặn bởi khung cửa rộng `76 px`.
  2. Sofa xoay dọc (`angle = PI/2`) đi lọt qua cùng khung cửa `76 px` không va chạm.
- [ ] **Step 2:** Viết unit test trong `level.rs` parse `house_01.json` và `house_02.json`, đảm bảo mọi đồ khởi đầu không đè lên tường.
- [ ] **Step 3:** Triển khai `obb.rs`, `level.rs`, `protocol.rs` và chạy `cargo test -p chaos-movers` → Expected: PASS.

### Task 2: Triển khai Core Simulation (`sim.rs`) với TDD
**Files:**
- Create: `platform-api/games/chaos-movers/src/sim.rs`

- [ ] **Step 1:** Viết 6 unit tests cốt lõi trong `sim.rs`:
  1. `test_single_player_can_grab_and_throw_small_item`
  2. `test_thrown_small_item_breaks_glass_window`
  3. `test_heavy_item_requires_two_players_to_move_full_speed_and_rotate`
  4. `test_heavy_sofa_blocked_sideways_but_passes_doorway_when_rotated`
  5. `test_releasing_item_inside_truck_zone_marks_loaded`
  6. `test_all_items_loaded_triggers_victory_and_timeout_triggers_defeat`
- [ ] **Step 2:** Triển khai `MoversSim::step(dt)`.
- [ ] **Step 3:** Chạy `cargo test -p chaos-movers` → Expected: 6/6 PASS.

### Task 3: Room Manager, 30Hz Loop, WebSocket & Mount vào `platform-api`
**Files:**
- Create: `platform-api/games/chaos-movers/src/room.rs`
- Create: `platform-api/games/chaos-movers/src/ws.rs`
- Create: `platform-api/games/chaos-movers/src/lib.rs`
- Modify: `platform-api/bin/platform-api/Cargo.toml`
- Modify: `platform-api/bin/platform-api/src/app.rs`

- [ ] **Step 1:** Viết integration test tạo phòng, join phòng tối đa 6 người, xác thực WS ticket/Origin, tự nhả đồ khi player disconnect.
- [ ] **Step 2:** Triển khai `room.rs`, `ws.rs`, `lib.rs` và mount vào `bin/platform-api/src/app.rs`.
- [ ] **Step 3:** Chạy `cargo clippy --workspace --all-targets -- -D warnings && cargo test -p chaos-movers -p platform-api` → Expected: PASS.

### Task 4: Frontend Lobby, Realtime Hook & Angle/Position Interpolation
**Files:**
- Create: `platform-web/src/features/chaos-movers/types.ts`
- Create: `platform-web/src/features/chaos-movers/interpolation.ts`
- Create: `platform-web/src/features/chaos-movers/interpolation.test.ts`
- Create: `platform-web/src/features/chaos-movers/useChaosMoversSocket.ts`
- Create: `platform-web/src/features/chaos-movers/ChaosMoversLobbyPage.tsx`
- Create: `platform-web/src/features/chaos-movers/index.ts`
- Modify: `platform-web/src/routes/app-router.tsx`
- Modify: `platform-web/src/features/game-hub/game-catalog.ts`

- [ ] **Step 1:** Viết Vitest tests cho `interpolation.ts` kiểm tra `lerp` vị trí và `lerpAngle` qua ranh giới `-PI / +PI` không bị xoay ngược vòng.
- [ ] **Step 2:** Triển khai các file trên và gắn route + Game Hub catalog.
- [ ] **Step 3:** Chạy `npm test -- --run src/features/chaos-movers/` → Expected: PASS.

### Task 5: Frontend 2D Canvas Renderer, HUD & End-to-End Verification
**Files:**
- Create: `platform-web/src/features/chaos-movers/chaosMoversRenderer.ts`
- Create: `platform-web/src/features/chaos-movers/ChaosMoversRoomPage.tsx`

- [ ] **Step 1:** Triển khai `chaosMoversRenderer.ts` (vẽ mặt bằng phòng, tường, cửa sổ kính, thùng xe tải, đồ nội thất xoay theo `angle` + 2 điểm tay cầm, nhân vật) và `ChaosMoversRoomPage.tsx`.
- [ ] **Step 2 (Verification Gate):**
  - Rust BE: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
  - Frontend: `npm run verify:ci`
  - Manual smoke: mở 2 tab cùng vào 1 phòng, bê + ném hộp nhỏ qua cửa sổ, và 2 người cùng túm 2 đầu sofa xoay góc kéo qua cửa hẹp chất lên xe tải.
