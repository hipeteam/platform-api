# Fortress Chaos (2D Co-op On-Foot Castle Defense) — MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Xây dựng game thủ thành co-op 2D Top-down cho 2–6 người không có tháp tự bắn: cả đội chạy chân trong một pháo đài hình vuông 4 mặt tường, tự khuân đạn nạp pháo, kéo cần bắn quái, vác gỗ vá tường vỡ và chạy tới hồi sinh đồng đội bị ngất qua 5 đợt quái liên tiếp.

**Architecture:** Crate Rust độc lập `games/fortress-chaos` (`axum` + `tokio` + `parking_lot` + `core-auth`) chạy server-authoritative **20 Hz** (50 ms/tick) trên đấu trường 2D cố định `1200 × 900` đơn vị, đồng bộ trạng thái phòng và trận đấu qua WebSocket (`/api/fortress-chaos/ws/:room_code`). Frontend `src/features/fortress-chaos/` dùng MUI v5 cho Lobby/HUD, `@/core/realtime` cho kết nối WS, và HTML5 `<canvas>` 2D + snapshot interpolation 100 ms để render mượt 60 fps.

**Tech Stack:** Rust (`axum`, `tokio`, `serde`, `parking_lot`, `rand`, `core-auth`), React 18, TypeScript 5.8, MUI v5, HTML5 Canvas 2D, Vitest.

**Spec:** User Request — Nhiệm vụ B.2 (Fortress Chaos MVP).

---

## Global Constraints

- **Phạm vi MVP:** Không có hệ thống nâng cấp tháp, shop, skill tree, hay tài khoản riêng. Toàn bộ pháo đài vừa gọn trong 1 màn hình cố định (không cần camera scroll phức tạp), tối đa 5 đợt quái (`Wave 1..5`).
- **Không thêm dependency mới:** Tái sử dụng hoàn toàn workspace crates của `platform-api` và packages của `platform-web`.
- **Không có tháp tự bắn:** Mọi phát bắn pháo đều đòi hỏi 2 bước thủ công: (1) nạp đạn (`Ammo`) vào pháo, (2) đứng tại vị trí pháo nhấn/kéo cần bắn (`Fire`).
- **Tích hợp chuẩn repo:** Mount vào `bin/platform-api/src/app.rs` tại `/api/fortress-chaos/*`, đăng ký trên `GameHubPage` và routes `/games/fortress-chaos` + `/games/fortress-chaos/:roomCode` với `IMMERSIVE_GAME_HANDLE`.

## Review Focus

1. **Tường vỡ cho quái tràn vào đánh nhân vật:** Khi 1 đoạn tường có `hp == 0`, trạng thái tường chuyển sang `Breached` — quái không còn bị chặn ở tường đó mà đi thẳng vào sân trong tấn công **Lõi Pháo Đài (`Core`)** và đánh ngất nhân vật đứng gần.
2. **Hồi sinh đồng đội bị ngất (`Downed`):** Nhân vật bị quái đánh hết HP (`hp == 0`) sẽ ngất tại chỗ (không di chuyển được, rơi đồ đang cầm). Đồng đội đứng trong bán kính `56 px` giữ nút `Space`/`E` liên tục `2.5 giây` sẽ hồi sinh với `100% HP`. Nếu **toàn bộ** người chơi đều ngất cùng lúc → **Thua ngay**.
3. **Cân bằng độ khó theo số người chơi (2–6 người):** Số lượng quái mỗi đợt nhân theo hệ số `0.7 + 0.3 * player_count` để 2 người vẫn kịp xoay sở còn 6 người đủ hỗn loạn.
4. **Hàng đợi nạp đạn & chống spam:** Mỗi khẩu pháo (4 khẩu ở 4 mặt Bắc/Nam/Đông/Tây) chỉ chứa tối đa `3` viên đạn và có cooldown bắn `0.7s` + góc xoay nhẹ theo hướng người bắn (hoặc tự nhắm hình nón 45° về phía mặt tường đó) để thao tác đơn giản, dễ hiểu ngay lần đầu chơi.
5. **Chống kẹt vật phẩm ngoài tầm với:** Quái không phá hủy kho đạn (`AmmoDepot`) hay kho gỗ (`WoodDepot`) ở trung tâm sân; nhân vật không thể đi ra ngoài ranh giới tường pháo đài để tránh kẹt ở vùng spawn quái.

---

## 1. Core Loop & Rules

### 1.1 Bố cục Pháo đài (`1200 × 900` world units)
- **Khu vực sân trong (Fortress Interior):** Hình chữ nhật trung tâm `x: [300..900], y: [200..700]`.
  - **Lõi Pháo Đài (`Core`):** Ở chính giữa `(600, 450)`, `max_hp = 200`. Nếu `Core.hp <= 0` → **Thua**.
  - **Kho Đạn (`AmmoDepot`):** Ở `(510, 450)` — đứng gần nhấn Action khi tay không để lấy `Ammo` (tốc độ chạy giảm còn `80%` khi vác nặng).
  - **Kho Gỗ (`WoodDepot`):** Ở `(690, 450)` — đứng gần nhấn Action khi tay không để lấy `WoodPlank`.
- **4 Mặt Tường & 4 Khẩu Pháo (`North`, `South`, `East`, `West`):**
  - Mỗi mặt có **1 Đoạn Tường (`WallSegment`, `max_hp = 100`)** và **1 Khẩu Pháo (`Cannon`)** đặt ngay sát phía trong tường.
  - Pháo chỉ bắn ra phía mặt tường tương ứng, đường đạn bay thẳng tốc độ cao (`650 units/s`), gây sát thương diện rộng nhỏ (`splash_radius = 65`) khi trúng quái.

### 1.2 Các loại Quái (3 loại đơn giản cho MVP)
- **Goblin (Nhanh, yếu):** `hp = 30`, tốc độ `85`, đánh tường `8 dmg/s`.
- **Orc (Chậm, trâu):** `hp = 90`, tốc độ `50`, đánh tường `18 dmg/s` (cần 2 phát pháo).
- **Sapper (Phá tường):** `hp = 45`, tốc độ `75`, lao vào tường tự nổ gây `40 dmg` lên tường.

### 1.3 Điều khiển & Tương tác
- **Di chuyển:** `WASD` / Phím mũi tên.
- **Tương tác ngữ cảnh (`Space` hoặc `E`):**
  - Tay không gần `AmmoDepot` → nhặt `Ammo`.
  - Tay không gần `WoodDepot` → nhặt `WoodPlank`.
  - Cầm `Ammo` gần `Cannon` (chưa đầy 3 viên) → **nạp đạn vào pháo**.
  - Tay không gần `Cannon` (có >= 1 viên đạn) → **kéo cần bắn pháo** (có thể giữ `A/D` hoặc `W/S` để chỉnh góc nòng pháo ±35° trước khi bắn).
  - Cầm `WoodPlank` gần `WallSegment` bị hư hại (`hp < max_hp`) → **vá +35 HP** (nếu tường đang `Breached`, hồi lại trạng thái nguyên vẹn).
  - Tay không gần đồng đội `Downed` → giữ phím `2.5s` để **hồi sinh**.
- **Thả đồ (`Q` hoặc `Shift`):** Bỏ vật phẩm đang cầm xuống đất để rảnh tay kéo pháo hoặc cứu đồng đội ngay lập tức.

### 1.4 Điều kiện Thắng / Thua
- **Thắng (`Victory`):** Sống sót và tiêu diệt toàn bộ quái của **5 đợt (`Wave 1..5`)**, giữa các đợt có `8 giây` nghỉ để vá tường và nạp đạn sẵn.
- **Thua (`Defeat`):** `Core.hp <= 0` HOẶC toàn bộ người chơi đều đang `Downed`.

---

## 2. Rust Backend Design (`games/fortress-chaos`)

### 2.1 Cấu trúc Crate
```
games/fortress-chaos/
├── Cargo.toml
└── src/
    ├── lib.rs         # FortressState, router() mount /api/fortress-chaos/*
    ├── protocol.rs    # ClientMsg, ServerMsg, Snapshot DTOs
    ├── waves.rs       # Bảng định nghĩa 5 đợt quái & hàm scale theo player_count
    ├── sim.rs         # FortressSim, step(dt), cannon/projectile/enemy/revive logic
    ├── room.rs        # RoomManager (2-6 người), 20Hz tokio loop
    └── ws.rs          # Axum WS handler + core-auth ticket & Origin validation
```

### 2.2 Struct Game State cốt lõi (`sim.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side { North, South, East, West }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CarryItem { Ammo, WoodPlank }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyKind { Goblin, Orc, Sapper }

#[derive(Debug, Clone, Serialize)]
pub struct WallSegment {
    pub side: Side,
    pub hp: i32,
    pub max_hp: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Cannon {
    pub side: Side,
    pub x: f32,
    pub y: f32,
    pub aim_offset_rad: f32, // -0.6..0.6 rad
    pub ammo: u8,            // 0..=3
    pub cooldown: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerEntity {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub x: f32,
    pub y: f32,
    pub hp: i32,
    pub max_hp: i32,
    pub downed: bool,
    pub revive_progress: f32, // 0.0..2.5s
    pub carrying: Option<CarryItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnemyEntity {
    pub id: u32,
    pub kind: EnemyKind,
    pub side: Side,
    pub x: f32,
    pub y: f32,
    pub hp: i32,
    pub attack_cooldown: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Projectile {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub ttl: f32,
}

pub struct FortressSim {
    pub core_hp: i32,
    pub core_max_hp: i32,
    pub wave: u8,               // 1..=5
    pub wave_break_timer: f32,  // đếm ngược 8s giữa các wave
    pub spawn_queue: Vec<(f32, EnemyKind, Side)>,
    pub walls: [WallSegment; 4],
    pub cannons: [Cannon; 4],
    pub players: HashMap<String, PlayerEntity>,
    pub enemies: Vec<EnemyEntity>,
    pub projectiles: Vec<Projectile>,
    pub ground_items: Vec<(u32, CarryItem, f32, f32)>,
    pub phase: MatchPhase,
    pub tick: u64,
}
```

### 2.3 Game Loop & Va chạm (20 Hz)
- Chạy vòng lặp `50 ms/tick` (`dt = 0.05`) trong `tokio::spawn` của từng phòng:
  1. Cập nhật di chuyển của player đang còn tỉnh (`!downed`), kẹp tọa độ trong sân pháo đài `[320..880] × [220..680]`, tránh chồng lên `Core`.
  2. Xử lý `action` (lấy đạn/gỗ, nạp pháo, bắn pháo, vá tường) và giữ `action_held` để cộng dồn `revive_progress += dt` cho đồng đội gần nhất đang `downed`.
  3. Di chuyển đạn (`projectiles`), kiểm tra va chạm vòng tròn với `enemies`; khi trúng gây `50 dmg` splash bán kính `65` và tạo sự kiện `Explosion` ngắn cho FE vẽ hiệu ứng nổ.
  4. Spawn quái theo `spawn_queue`, cập nhật AI quái:
     - Nếu tường mặt đó `hp > 0`: tiến tới sát tường và tấn công tường (Sapper tự nổ gây 40 dmg).
     - Nếu tường `hp == 0`: đi xuyên vào sân trong, ưu tiên đánh nhân vật gần nhất trong bán kính `120` hoặc tiến thẳng đánh `Core`.
  5. Kiểm tra hết wave → bắt đầu `wave_break_timer = 8.0` hoặc `Victory` sau Wave 5. Kiểm tra `Core.hp <= 0` hoặc tất cả `downed` → `Defeat`.

### 2.4 HTTP & WebSocket Protocol
- **HTTP Endpoints:**
  - `POST /api/fortress-chaos/rooms` → tạo phòng.
  - `POST /api/fortress-chaos/rooms/:code/join` → join phòng (tối đa 6 người) + cấp WS ticket từ `core_auth`.
  - `GET /api/fortress-chaos/ws/:code?ticket=...` → kết nối WebSocket.
- **Client → Server:** `ready`, `start`, `input { seq, dx, dy, action_pressed, action_held, drop_pressed }`, `rematch`.
- **Server → Client:** `room_state`, `snapshot { tick, wave, wave_break_timer, core_hp, walls, cannons, players, enemies, projectiles, ground_items, events }`, `match_end`.

---

## 3. Frontend Integration (`platform-web`)

### 3.1 Routing & Game Hub
- Thêm entry `fortress-chaos` vào `src/features/game-hub/game-catalog.ts` trỏ tới `/games/fortress-chaos`.
- Thêm lazy routes trong `src/routes/app-router.tsx` với `IMMERSIVE_GAME_HANDLE`:
  - `/games/fortress-chaos` → `FortressLobbyPage`
  - `/games/fortress-chaos/:roomCode` → `FortressRoomPage`

### 3.2 Render 2D Canvas & Interpolation
- Toàn bộ bản đồ `1200 × 900` tự co giãn theo tỷ lệ (`fit-contain`) bên trong viewport bằng `ctx.scale(scale, scale)` để hiển thị sắc nét trên cả màn hình laptop lẫn màn hình lớn.
- Interpolation 100 ms (`lerp`) cho `players`, `enemies`, `projectiles` giữa 2 snapshot 20 Hz để chuyển động 60 fps mượt mà.
- Phản hồi trực quan rõ ràng trên Canvas:
  - Tường đổi màu theo % HP (xám vững → vàng nứt → đỏ vỡ toang).
  - Pháo hiển thị 3 chấm tròn đạn đã nạp + tia ngắm mờ phía ngoài tường.
  - Nhân vật `Downed` có vòng tròn tiến độ hồi sinh màu xanh lá khi đồng đội đang cứu.
  - Hiệu ứng vòng nổ cam ngắn (`180ms`) khi đạn pháo trúng quái (tắt rung màn hình nếu `prefers-reduced-motion`).
- **HUD overlay (MUI):** Thanh máu `Core`, chỉ số `Wave X/5` + đồng hồ nghỉ giữa đợt, hướng dẫn nhanh `WASD` / `Space` / `Q`.

---

## 4. Step-by-step Tasks

### Task 1: Khởi tạo crate `games/fortress-chaos`, `protocol.rs` & `waves.rs`
**Files:**
- Create: `platform-api/games/fortress-chaos/Cargo.toml`
- Create: `platform-api/games/fortress-chaos/src/protocol.rs`
- Create: `platform-api/games/fortress-chaos/src/waves.rs`
- Modify: `platform-api/Cargo.toml`

- [ ] **Step 1:** Viết unit tests trong `waves.rs` kiểm tra 5 đợt quái có số lượng tăng dần, có đủ 3 loại quái từ Wave 3 trở đi và scale đúng cho 2 vs 6 người.
- [ ] **Step 2:** Triển khai `protocol.rs` và `waves.rs`.
- [ ] **Step 3:** Chạy `cargo test -p fortress-chaos` → Expected: PASS.

### Task 2: Triển khai Core Simulation (`sim.rs`) với TDD
**Files:**
- Create: `platform-api/games/fortress-chaos/src/sim.rs`

- [ ] **Step 1:** Viết 6 unit tests cốt lõi trong `sim.rs`:
  1. `test_load_and_fire_cannon_spawns_projectile_and_consumes_ammo`
  2. `test_projectile_splash_damages_enemies`
  3. `test_repair_wall_with_wood_plank_restores_hp`
  4. `test_breached_wall_lets_enemies_attack_core`
  5. `test_revive_downed_teammate_after_2_5_seconds`
  6. `test_all_players_downed_triggers_defeat_and_wave5_clear_triggers_victory`
- [ ] **Step 2:** Triển khai `FortressSim::step(dt)`.
- [ ] **Step 3:** Chạy `cargo test -p fortress-chaos` → Expected: 6/6 PASS.

### Task 3: Room Manager, 20Hz Loop, WebSocket & Mount vào `platform-api`
**Files:**
- Create: `platform-api/games/fortress-chaos/src/room.rs`
- Create: `platform-api/games/fortress-chaos/src/ws.rs`
- Create: `platform-api/games/fortress-chaos/src/lib.rs`
- Modify: `platform-api/bin/platform-api/Cargo.toml`
- Modify: `platform-api/bin/platform-api/src/app.rs`

- [ ] **Step 1:** Viết integration test kiểm tra tạo phòng, join phòng tối đa 6 người, xác thực ticket/Origin trên WS.
- [ ] **Step 2:** Triển khai `room.rs`, `ws.rs`, `lib.rs` và mount vào `bin/platform-api/src/app.rs`.
- [ ] **Step 3:** Chạy `cargo clippy --workspace --all-targets -- -D warnings && cargo test -p fortress-chaos -p platform-api` → Expected: PASS.

### Task 4: Frontend Lobby, Socket Hook & Interpolation
**Files:**
- Create: `platform-web/src/features/fortress-chaos/types.ts`
- Create: `platform-web/src/features/fortress-chaos/interpolation.ts`
- Create: `platform-web/src/features/fortress-chaos/interpolation.test.ts`
- Create: `platform-web/src/features/fortress-chaos/useFortressSocket.ts`
- Create: `platform-web/src/features/fortress-chaos/FortressLobbyPage.tsx`
- Create: `platform-web/src/features/fortress-chaos/index.ts`
- Modify: `platform-web/src/routes/app-router.tsx`
- Modify: `platform-web/src/features/game-hub/game-catalog.ts`

- [ ] **Step 1:** Viết Vitest tests cho `interpolation.ts` (nội suy players, enemies, projectiles).
- [ ] **Step 2:** Triển khai các file trên và gắn route + Game Hub catalog.
- [ ] **Step 3:** Chạy `npm test -- --run src/features/fortress-chaos/` → Expected: PASS.

### Task 5: Frontend 2D Canvas Renderer, HUD & End-to-End Verification
**Files:**
- Create: `platform-web/src/features/fortress-chaos/fortressRenderer.ts`
- Create: `platform-web/src/features/fortress-chaos/FortressRoomPage.tsx`

- [ ] **Step 1:** Triển khai `fortressRenderer.ts` và `FortressRoomPage.tsx` (Lobby ready + Canvas + HUD + Victory/Defeat modal với Rematch).
- [ ] **Step 2 (Verification Gate):**
  - Rust BE: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
  - Frontend: `npm run verify:ci`
  - Manual smoke: mở 2 tab join cùng phòng, khuân đạn nạp pháo, kéo cần bắn quái, vác gỗ vá tường vỡ và cứu đồng đội ngất.
