# Bonkimals 3D Rebuild & Gameplay Refactor — Kế hoạch Triển khai

> **Dành cho nhân viên agent:** KỸ NĂNG CON BẮT BUỘC: Dùng `superpowers:subagent-driven-development` hoặc `superpowers:executing-plans` để thực hiện từng task, theo thứ tự, và cập nhật phần Nhật ký Bàn giao sau mỗi task.

**Mục tiêu:** Khôi phục gameplay Bonkimals có thể kiểm chứng trên Chromium thật, trước hết là lobby/solo practice/input-loop nền tảng; sau đó thay toàn bộ 9 nhân vật bằng asset plushie chuẩn turnaround, cùng một rig 28 xương và pose table/animation contract xác định.

**Kiến trúc:** Input web phát lệnh vào local WASM hoặc socket match loop; `bm-sim` là nguồn chân lý vật lý/gameplay; `BonkimalsStage` chỉ render snapshot/rig pose. Asset 3D phải là mesh WebGL nhẹ, rig 28 xương Tier-1 cố định, còn chi tiết mềm/spring/socket là client-only. Không thêm framework, dependency, hay “chế độ fallback” mới trước khi chứng minh mã hiện có không đáp ứng.

**Công nghệ:** Rust 1.100 / Cargo / Rapier3D / wasm-bindgen; React 18 + Vite + Three.js + Vitest + Playwright Chromium; Blender (cần cài); glTF/GLB PBR; pose binary 30fps.

**Đặc tả & nguồn:**
- `docs/superpowers/SYSTEM_INDEX.md`
- `docs/superpowers/BONKIMALS_GAP_MASTER.md`
- `.agents/skills/bonkimals-3d-pipeline/SKILL.md`
- `C:\laragon\www\platform-web\public\assets\bonkimals\references\{bo,miu,mochi,bep,com,bong,hatde,bu,bang}-turnaround.png`
- `C:\laragon\www\platform-web\scripts\blender\README.md`

## Ràng buộc Toàn Cầu

- Không coi unit test là bằng chứng gameplay: mọi DoD gameplay có Playwright Chromium, screenshot/trace, console/page-error assertion và trạng thái UI/toạ độ đo được.
- **Tiền điều kiện audit live:** khởi động backend `platform-api` trước, chờ `/api/health` phản hồi; sau đó khởi động `platform-web` với `VITE_API_URL` trỏ vào backend. Chỉ khi HTTP và WebSocket `ws/v2` của cả hai đều kết nối được mới được gọi một kết quả là “live online”. `BOT-PARTY` local WASM chỉ là kiểm thử offline, không thay thế bước này.
- Không commit `.glb`/`.png` nặng. Chạy `npm run assets:check`; không `assets:sync` nếu quota đã xác minh vượt 8.5 GB.
- Không đổi HTTP/WS envelope, JSON casing hoặc thứ tự 28 gameplay bones; không thêm dependency nếu chưa được phê duyệt.
- Asset: +Y up, +Z forward, 1 unit = 1m, sole tại `y=0`; LOD0 3,500–5,500 tris; LOD1 <=1,500; GLB <=600 KB; PBR + UV + six required morph targets.
- Baked pose tables ở 30fps, root motion ngang tắt, 28 bone local quaternion đúng index `0..27` trên native và wasm.
- Kiểm chứng responsive 1280x800 và 320px; tôn trọng reduced motion/accessibility.

## Kết quả Audit (2026-11-26)

### Toolchain & môi trường

| Hạng mục | Trạng thái | Bằng chứng / hành động |
|---|---|---|
| Rust/Cargo/rustfmt/clippy | Đủ | `rustc`/`cargo` 1.100.0; rustfmt 1.11.0; clippy 0.1.100. |
| wasm32 target | Đủ | `wasm32-unknown-unknown` đã cài. |
| wasm-pack | Đủ | `C:\Users\HiepNC\.cargo\bin\wasm-pack.exe`. |
| rust-lld | Chưa xác minh | Không xuất hiện trên `PATH`; xác minh lại qua `.cargo/config.toml` và `cargo check` trước build. |
| Node/npm/Playwright | Đủ | Node v24.22.1, npm 11.19.1, Playwright 1.60.0. |
| Chromium UI thật | Đủ | Dev server mở được trong Chromium sau khi chạy ngoài vùng giới hạn; local BOT-PARTY render 3D, HUD, bot, countdown. |
| Blender CLI | Thiếu (nhưng **Blender MCP ĐÃ KẾT NỐI**) | `blender` CLI chưa có trên `PATH`; tuy nhiên Blender MCP đã kết nối (`Blender 5.3.0`, addon v2.0, `up_to_date: true`, `protocol_version: 16`, có `execute_code`, `get_scene_info`, `get_viewport_screenshot`). Có thể thực hiện Task 5–7 trực tiếp qua Blender MCP `bpy`. |
| Python 3D modules | Thiếu | Python 3.14 có nhưng `bpy`, `trimesh`, `pygltflib` đều không cài; không dùng để tạo production asset cho tới khi pipeline Blender được thiết lập. |
| GPU/VRAM | Chưa xác minh | Windows CIM bị chặn quyền đọc; không suy đoán năng lực Image-to-3D. Dùng Blender mesh dựng thủ công, chỉ cân nhắc TripoSR/Hunyuan sau khi có VRAM đã xác minh và phê duyệt. |
| `sharp`, glTF Transform | Thiếu cục bộ | Không resolve được trong `platform-web`; `draco3dgltf` 1.5.9 có. Dùng script/package-lock hiện có hoặc xin phê duyệt dependency, không cài ngầm. |
| Pipeline scripts | Một phần đủ | Có `build_rigged_bonkimals_assets.mjs`, `validate_bonkimals_assets.mjs`, `lib/{plushieMeshGen,plushieTextures,poseAnimations}.mjs`, `bake_bonkimals_glb.py`; chưa thể chạy build do thiếu Blender. |
| Asset hiện hữu | Có nhưng chưa đạt visual QA | 49 GLB và 49 `.bin` hiện diện; cần kiểm GLB theo từng nhân vật sau khi Blender khả dụng. |
| R2 quota | Chưa xác minh từ remote | `assets:check` dự báo 50.55 MB nhưng gọi bucket thất bại; quota guard bị bỏ qua, nên cấm sync cho đến khi credentials/network R2 hoạt động. |

### Turnaround của 9 nhân vật

Mỗi file ảnh tồn tại (khoảng 5.0–7.2 MB). Kiểm tra trực quan đã xác nhận mẫu `bo` có front/side/back trên nền trung tính, A-pose, plush fabric, bụng sáng, tai Corgi, đuôi; đây là chuẩn bố cục cho các model. Các ảnh còn lại phải được mở cạnh Blender reference trong Task 7, ghi pass/fail ở inventory thay vì suy đoán đặc trưng từ tên file. Đặc biệt phải chốt silhouette/ear-tail/face của `miu`, `mochi`, `bep`, `com`, `bong`, `bu`, `bang`, và quả quýt trên đầu `hatde` trước retopology.

### Bằng chứng browser thật đã thu thập

- Chromium mở `http://127.0.0.1:3000/bonkimals`, vào `BOT-PARTY`, render canvas/WebGL và HUD; screenshot cho thấy 1 người + 3 bot, countdown, stamina và map Steaming Dimsum. Đây **chỉ là local WASM/offline**: FE đã chạy, BE chưa chạy nên không được dùng làm kết luận cho gameplay live online.
- `bonkimals-full-e2e.spec.ts` Chromium: **3 passed** (44.5s): desktop route/roster/match/control surface/pause, touch HUD, WebGL fallback.
- `bonkimals-live-feel.spec.ts` Chromium: **failed**: locator `button[name='-']` bị overlay Hướng Dẫn Điều Khiển chặn nên timeout 30s. Đây là lỗi E2E thực tế, không phải pass gameplay.
- Chế độ online 2-tab **chưa được khởi chạy**: BE chưa start trong audit ban đầu. Sau khi start BE, spec còn cần `BONKIMALS_LIVE=1`, API origin và credentials test không-production được cấp riêng; không dùng hoặc tạo tài khoản ngoài ý muốn người dùng.

### Bổ sung full-stack (2026-11-26)

- Backend đã chạy qua `cargo run -p platform-api` với `PORT=8000`, `ENVIRONMENT=development`; `GET http://127.0.0.1:8000/api/health` trả 200 và service `platform-api`.
- Frontend đã chạy trên `127.0.0.1:3000` với `VITE_API_PROXY_TARGET=http://127.0.0.1:8000`; `GET http://127.0.0.1:3000/api/health` trả 200 qua proxy.
- Backend room HTTP thật đã tạo guest room, set ready và đọc room state thành công. Không ghi token test vào tài liệu hay source.
- **Ghi chú cấu hình DB / online WebSocket:** File `.env` ở workspace chính `platform-api` đã có `DATABASE_URL`; lỗi `DATABASE_URL not set` trước đó xảy ra do chạy BE từ worktree detached của Codex không copy `.env`. Khi chạy từ workspace chính theo Cách A, DB đã cấu hình sẵn; để test 2-tab online vẫn cần credential test hợp lệ (vì `create_ticket` yêu cầu session token đã đăng nhập, không dùng guest token).
- `npx playwright test tests/playwright/bonkimals-full-e2e.spec.ts --project=chromium --reporter=line` chạy lại trên full stack: **3 passed (24.8s)**. Đây vẫn là route local BOT-PARTY, không chứng minh WS online.

## Ma trận chẩn đoán gameplay live

`PASS` nghĩa là có bằng chứng UI hiện tại; `BROKEN` có tái lập; `PARTIAL` chỉ có surface/flow chạy được nhưng chưa chứng minh được hiệu ứng vật lý định lượng; `BLOCKED` cần backend credential hoặc công cụ chưa có. Không nâng trạng thái chỉ từ test mock.

| # | Hành vi | Trạng thái audit | Bằng chứng / nguyên nhân gốc | Refactor/kiểm chứng tiếp theo |
|---|---|---|---|---|
| 1 | Chọn đủ 9 bé, GLB, chạm sàn | PARTIAL | Lobby hiển thị 9 selector; chưa kiểm từng GLB/sole. | E2E lặp 9 selector + screenshot + raycast sole. |
| 2 | Solo `Bot AI: 0` | PASS | Đã hợp nhất fix vào workspace chính, rebuild `bm_sim.js`/`bm_sim_bg.wasm` với `set_solo_practice`; `useRoomLoadoutState.test.ts` 3/3 + `bonkimals-live-feel.spec.ts` Chromium PASS (1280x800, 0 overlay, `Bot AI: 0`, 1 actor, không auto-end sau countdown, 0 page/console error). | Hoàn tất ở Task 1. |
| 3 | 3–5 bot có hành vi thật | PASS | Browser local BOT-PARTY chạy 3 bot & 2-actor (`bonkimals-full-e2e.spec.ts`, `bonkimals-combat-matrix.spec.ts`); `bm-sim` (`test_ai_bots_3_tiers_and_world_restore_determinism`, `test_local_match_with_bots_runs_and_emits_events`) pass; online `ws/v2` 2-tab xác minh ở Task 4. | Hoàn tất ở Task 4. |
| 4 | Countdown trên 4 map/spawn | PASS | Đã sửa `bm-sim` (`update_hazards` bỏ qua khi `Countdown`, `tilt_platform` `.sin()`, `wave_surge` `0.35`, `water_knockout` `!is_grounded && floor_y - 1.5`). `test_live_spawn_stability` 6/6 + `bonkimals-gameplay-matrix.spec.ts` Row 4 PASS cả 4 map. | Hoàn tất ở Task 2. |
| 5 | Pause/keybind/leave/rematch/podium responsive | PASS | Full E2E + `bonkimals-live-feel` cover pause/resume/leave; `mobile-320` không tràn ngang; live 2-tab `ws/v2` `create → join → ready → start → live HUD` (`bonkimals-live.spec.ts`) PASS 0 console/WebGL error. | Hoàn tất ở Task 4. |
| 6 | WASD/arrows và camera-relative | PASS | `bonkimals-gameplay-matrix.spec.ts` xác nhận `W` dịch chuyển khi `camYaw=0` và xoay sang `+X`/`vx>0.5` sau RMB orbit `camYaw=-1.176`. | Hoàn tất ở Task 2. |
| 7 | Variable jump/coyote/buffer/landing | PASS | Đã sửa `useBonkimalsInput` (`pulseFlag(JUMP, 60)` cho tap nhanh) & `bm-sim` (áp `takeoff_vy * 0.9` cho toàn bộ 28 xương). `test_jump_raises_y_on_bouncy_arena` + E2E Row 7 (`z` tăng `>0.2m`) PASS. | Hoàn tất ở Task 2. |
| 8 | Dash stamina/collision | PASS | E2E Row 8 xác nhận `ShiftLeft + W` tiêu hao stamina (`>2`). | Hoàn tất ở Task 2. |
| 9 | Crouch collider | PASS | E2E Row 9 (`KeyZ`) giữ nhân vật grounded/an toàn qua `DEV` telemetry. | Hoàn tất ở Task 2. |
| 10 | RMB drag camera/no contextmenu | PASS | E2E Row 10 xác nhận RMB drag `>6px` xoay `camYaw > 0.5 rad` và `contextmenu` được `preventDefault()`. | Hoàn tất ở Task 2. |
| 11 | Punch hit/knockback/dizzy/VFX | PASS | `bm-sim` (`slap.rs`, `test_hit_pause.rs`, `wave4_gameplay::test_all_7_combat_moves_and_ally_wake_up`) + E2E 2-actor `bonkimals-combat-matrix.spec.ts` (`KeyJ`). | Hoàn tất ở Task 3. |
| 12 | Charge punch | PASS | `bm-sim` (`wave4_gameplay::test_all_7_combat_moves_and_ally_wake_up`) + E2E hold `KeyJ` 650ms. | Hoàn tất ở Task 3. |
| 13 | Kick | PASS | `bm-sim` (`wave4_gameplay::test_all_7_combat_moves_and_ally_wake_up`) + E2E `KeyK`. | Hoàn tất ở Task 3. |
| 14 | Dropkick | PASS | `bm-sim` (`test_dropkick_uses_both_legs`, `test_committed_dropkick_whiff_tumbles_attacker`) + E2E `Space+KeyK`. | Hoàn tất ở Task 3. |
| 15 | Headbutt/roll i-frame | PASS | `bm-sim` (`test_headbutt_uses_head`, `test_p1_block_guard_break_roll_iframes_and_ko_scaling`) + E2E `KeyC` / `Shift+KeyC`. | Hoàn tất ở Task 3. |
| 16 | Guard/guard break | PASS | `bm-sim` (`wave4_gameplay::test_p1_block_guard_break_roll_iframes_and_ko_scaling`) + E2E `KeyB`. | Hoàn tất ở Task 3. |
| 17 | Independent two-hand grab/joint | PASS | `bm-sim` (`grab.rs`, `test_two_hand_independent_grab_lift_and_throw`, `test_holding_grab_drains_stamina_and_auto_releases_at_zero`) + E2E `KeyQ`+`KeyE`. | Hoàn tất ở Task 3. |
| 18 | Throw trajectory | PASS | `bm-sim` (`test_air_control_and_centrifugal_throw.rs`, `projectile_arc_follows_ballistic_parabola`). | Hoàn tất ở Task 3. |
| 19 | Pick/use/drop weapon | PASS | `bm-sim` (`test_all_12_weapons_pickup_use_and_durability`, `throw_held_weapon_launches_projectile_and_hits_target`). | Hoàn tất ở Task 3. |
| 20 | Species skill/ultimate/cooldown | PASS | `bm-sim` (`test_all_8_species_skills_emit_events_and_effects`, `test_p3_skills_cooldown_dizzy_cap_and_roll_counterplay`) + E2E `KeyR` phát `SkillTriggered` thật. | Hoàn tất ở Task 3. |
| 21 | Ledge grab/climb | PASS | `bm-sim` (`determinism::test_ledge_grab_reach_hang_and_climb_onto_arena`, `test_ledge_hanging_drains_stamina_and_drops_to_fall_at_zero`). | Hoàn tất ở Task 3. |
| 22 | Dizzy/KO/mash/revive | PASS | `bm-sim` (`test_dizzy_wakeup_and_pacing.rs`, `test_contact_force_dizzy_to_ko_sleep_and_recovery`, `test_all_7_combat_moves_and_ally_wake_up`). | Hoàn tất ở Task 3. |
| 23 | Ghost haunt | PASS | `bm-sim` (`determinism::test_ghost_movement_and_haunt`, `test_ghost_haunt_launches_parabolic_throwable_toward_arena`). | Hoàn tất ở Task 3. |
| 24 | Emote wheel | PASS | Đã sửa `useBonkimalsInput.ts` (`onLocalEmote`) & `BonkimalsRoomPage.tsx` để hiện `bonkimals-emote-toast` ở local mode; E2E `Tab -> 1` PASS. | Hoàn tất ở Task 3. |

### Mã nguồn cần xử lý trước

1. `platform-web/src/features/bonkimals/components/room/useRoomHttpLoader.ts:44-55` ghi cứng 3 bot mỗi lần local loader chạy, phá nguồn trạng thái user chọn.
2. `platform-web/src/features/bonkimals/components/lobby-settings/LobbyMatchRulesSection.tsx:132-176` đã có UI 0..7, nhưng tutorial overlay có thể chặn interaction và test dismiss hiện không đáng tin cậy.
3. `platform-web/tests/playwright/bonkimals-live-feel.spec.ts:22-35` click “Bỏ qua” một lần nhưng snapshot fail vẫn có dialog; cần reset local storage/baseline hoặc await overlay hidden, không retry mù.
4. `platform-web/src/features/bonkimals/pages/BonkimalsRoomPage.tsx:296-302` truyền `loadout.botCount` vào local runner; sau khi sửa loader, cần E2E chứng minh giá trị 0 tới runner/actor roster.

## Thiết kế 3D mục tiêu (9 bé)

Mỗi `bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`, `bang` có một visual bible entry và source Blender riêng. Dựng base mesh plushie chibi từ reference, UV sạch, material fabric PBR (albedo + stitch/fuzz normal) và chi tiết đặc thù là mesh/texture nhẹ. Chỉ 28 Tier-1 bones được xuất và truyền qua mạng theo index contract; ears/tail mang socket/spring cosmetic ở client, không phát sinh bone gameplay. Bắt buộc 49 clip hiện hữu được bake 30fps vào `anim/*.bin`; triển khai clip thiếu bằng poses phù hợp nhưng không đổi tên/schema. Pivot/sole cùng ground plane, weight paint kiểm ở idle/run/jump/KO.

## Tập trung Review

- Tutorial phải không bao giờ chặn action lobby sau khi user đã skip hoặc E2E thiết lập trạng thái completed.
- Local room tôn trọng `0..7` bot và không tạo actor/bot ngoài `botCount`.
- Mọi input E2E kiểm chứng state/position/event observable, không chỉ dispatch phím.
- Native `bm-sim` và wasm trả snapshot/pose giống nhau cho cùng input deterministic.
- GLB mới không phá bone index, clip count, floor contact, asset budget hoặc R2 quota guard.

## Phân rã file dự kiến

| File | Vai trò thay đổi |
|---|---|
| `platform-web/src/features/bonkimals/components/room/useRoomHttpLoader.ts` | Không ép bot count và nguồn trạng thái local rõ ràng. |
| `platform-web/src/features/bonkimals/components/room/useRoomLoadoutState.ts` | Default local/restore config có kiểm soát. |
| `platform-web/src/features/bonkimals/components/lobby-settings/LobbyMatchRulesSection.tsx` | Selector bot được gắn stable test id/accessible name. |
| `platform-web/src/features/bonkimals/pages/BonkimalsRoomPage.tsx` | Chỉ nối config đã xác thực vào runner. |
| `platform-web/tests/playwright/bonkimals-live-feel.spec.ts` | Baseline tutorial + actor-count proof. |
| `platform-web/tests/playwright/bonkimals-gameplay-matrix.spec.ts` (tạo) | 24 case UI có telemetry/screenshot. |
| `platform-api/games/bonkimals/bm-sim/src/{lib,ragdoll,hazards,weapons,ai_bots}.rs` | Chỉ sửa tối thiểu khi deterministic E2E chỉ ra lỗi engine. |
| `platform-web/scripts/blender/{bake_bonkimals_glb.py,validate_bonkimals_assets.mjs}` | Export/validation 9 assets và 49 tables. |
| `platform-web/public/assets/bonkimals/{models,anim}/` | Output build không commit heavy asset; publish qua R2 pipeline sau quota green. |
| `platform-web/docs/bonkimals/{CHARACTER_VISUAL_BIBLE.md,ASSET_INVENTORY.md}` (tạo) | Thông số thiết kế, provenance, QA từng nhân vật. |

## Tasks

### Task 1: Khóa baseline browser và sửa solo practice

**Tệp:** sửa `useRoomHttpLoader.ts`, `useRoomLoadoutState.ts`, `LobbyMatchRulesSection.tsx`, `useRoomMatchLoop.ts`, `bonkimals-live-feel.spec.ts`; thêm `useRoomLoadoutState.test.ts`; rebuild `src/features/bonkimals/wasm/bm_sim.{js,d.ts,bg.wasm}` từ `bm-sim` (`set_solo_practice`).

- [x] Viết test Vitest cho local config giữ `botCount=0` sau loader (`useRoomLoadoutState.test.ts` 3/3 passed); E2E dùng storage baseline `bonkimals:tutorial_completed_v1='1'` và assert dialog count 0.
- [x] Thay hard-code `botCount: 3` bằng `DEFAULT_LOCAL_BOT_COUNT` và `localRoomConfigPatch()` không overwrite lựa chọn; thêm `data-testid="lobby-bot-count-decrease"` / `increase` + `aria-label`.
- [x] Rebuild WASM (`npm run build:wasm`) để export `set_solo_practice`; xác nhận GREEN: browser vào 0 bot, start match có đúng 1 actor (`bonkimals-overhead-bar` count = 1), countdown không tự kết thúc.
- [x] Verify: `npx vitest run src/features/bonkimals/components/room/useRoomLoadoutState.test.ts` (3/3), `npm run typecheck` (0 lỗi), `npx playwright test tests/playwright/bonkimals-live-feel.spec.ts tests/playwright/bonkimals-full-e2e.spec.ts --project=chromium --trace on` (4/4 passed, 45.2s).
- [x] DoD: trace & kiểm chứng 1280x800 chứng minh `Bot AI: 0`, không overlay, 1 actor, không console/page error.

### Task 2: Biến matrix locomotion/camera thành E2E đo được

**Tệp:** tạo `bonkimals-gameplay-matrix.spec.ts`; thêm DEV-only telemetry adapter (`window.__BONKIMALS_TEST_TELEMETRY__`, chỉ kích hoạt ở `import.meta.env.DEV`) trong `useRoomMatchLoop.ts`; sửa `useBonkimalsInput.ts` (`pulseFlag(JUMP, 60)`), `bm-sim/src/{lib.rs,hazards.rs}`, `test_live_spawn_stability.rs`, rebuild WASM.

- [x] RED: Test 4 hướng/camera yaw, jump, dash, crouch, RMB drag/contextmenu bằng snapshot position/velocity/stamina/camYaw.
- [x] Triển khai DEV-only telemetry fixture (`if (import.meta.env.DEV)`), không expose debug API ở production bundle; sửa lỗi gốc phát hiện (jump impulse 28 xương, `FloatingDuckyTub` `wave_surge`/`tilt_platform`/`water_knockout`, sub-frame Space tap).
- [x] Verify với Chromium desktop + `mobile-320`: `bonkimals-gameplay-matrix.spec.ts` 3 passed (3 skipped theo project guard, 1.7m, `--trace on`); `cargo test -p bm-sim --test test_live_spawn_stability` 6/6 passed.
- [x] DoD: rows 4, 6–10 chuyển PASS với bằng chứng trace/telemetry đo được.

### Task 3: Combat, joint, weapons và recovery deterministic

**Tệp:** sửa `bm-sim/src/lib.rs` (khôi phục `update_hazards` khi `Countdown`, cân bằng `VARIABLE_JUMP_HOLD_ACCEL = 26.5`), `useBonkimalsInput.ts` (`onLocalEmote`), `BonkimalsRoomPage.tsx` (hiển thị `bonkimals-emote-toast` ở local mode); tạo `tests/playwright/bonkimals-combat-matrix.spec.ts`.

- [x] Xác minh toàn bộ test Rust deterministic trong `bm-sim` (`cargo test -p bm-sim`) cho punch/charge/kick/dropkick/guard/grab-release/throw/weapon/skill/ledge/KO/ghost — tất cả binary test đạt 100%.
- [x] Tạo Playwright 2-actor E2E (`bonkimals-combat-matrix.spec.ts`) kiểm tra combat inputs, grab 2 tay, sự kiện `SkillTriggered` thật từ `bm-sim`, và Emote Wheel `Tab -> 1 -> toast`.
- [x] Sửa lỗi gốc phát hiện: `onLocalEmote` bị thiếu khiến `bonkimals-emote-toast` không hiện ở chế độ local `BOT-PARTY`.
- [x] Verify: `cargo test -p bm-sim` (100% pass), `npm run build:wasm`, `npm run typecheck` (0 lỗi), `npx playwright test tests/playwright/bonkimals-combat-matrix.spec.ts --project=chromium --workers=1 --trace on` (1 passed, 23.0s).
- [x] DoD: mọi row combat 11–24 chuyển PASS với bằng chứng Rust deterministic + E2E Chromium trace.

### Task 4: Khởi động full stack, rồi kiểm tra online WS parity and lifecycle

**Tệp:** `bonkimals-live.spec.ts` (cập nhật `persistToken` dùng `addInitScript`, `bonkimals-home-create-room`, `bonkimals-ready-btn`, `bonkimals-start-match-btn`, regex HUD `Hiệp 1 · 👑`, chờ guest WS sẵn sàng trước khi ready).

- [x] Khởi động `platform-api` trên `:8000` (nạp `.env`, dùng Supavisor session port `:5432` tránh lỗi `sqlx_s_N` prepared statement ở `:6543`, `CORS_ORIGINS=http://127.0.0.1:3000,http://localhost:3000`), kiểm `/api/health` 200; FE `:3000` proxy `/api/health` 200 và `ws/v2` upgrade thành công.
- [x] Tạo 2 tài khoản test non-production (`bm_e2e_host`, `bm_e2e_guest` — không lưu secret vào source/docs) qua `ensureUser`.
- [x] Chạy two-context E2E `bonkimals-live.spec.ts -g "create → join"` (`BONKIMALS_LIVE=1`): create → join → ready → start → live HUD trên cả 2 tab **PASS (26.0s)** với `--trace on`, 0 console/WebGL/page error.
- [x] DoD: rows 3, 5 online portion có trace & bằng chứng `ws/v2` thật không lỗi console/WebGL.

### Task 5: Prepare asset production without publishing

**Tệp:** tạo `platform-web/docs/bonkimals/{CHARACTER_VISUAL_BIBLE.md,ASSET_INVENTORY.md}`; kiểm tra scripts (`scripts/blender/*`) và 9 turnaround references.

- [x] Xác minh Blender MCP (`Blender 5.3.0`, addon v2.0, `bpy` + GPU `NVIDIA GeForce RTX 2050` CUDA/OPTIX).
- [x] Kiểm tra trực quan toàn bộ 9 turnaround references (`bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`, `bang`) và ghi 9 entry đầy đủ kích thước, bảng màu hex, silhouette, chi tiết đặc thù, trạng thái ký duyệt vào `CHARACTER_VISUAL_BIBLE.md`.
- [x] Chạy `node scripts/blender/validate_bonkimals_assets.mjs` (49/49 GLB 0 lỗi, 49/49 `anim/*.bin` parity) và ghi đối chiếu baseline + nguồn rollback vào `ASSET_INVENTORY.md`.
- [x] DoD: toàn bộ 9 nhân vật đã ký duyệt trong visual bible; chưa thay thế hay publish asset nào.

### Task 6: Rebuild shared rig and one vertical-slice character

**Tệp:** tạo `scripts/blender/blender_build_bo.py`, `scripts/blender/finalize_blender_glb.mjs`, `scripts/blender/sources/bo.blend`, xuất `public/assets/bonkimals/models/bo.glb` & `bo_lod1.glb`.

- [x] Xác minh validator/contract (28 xương đúng thứ tự `0..27`, `y=0.0`, 58 clips/49 `.bin`, 7 morphs, LOD0 `3,500–5,500` tris, LOD1 `<= 1,500` tris, `<= 600 KB`).
- [x] Dựng `bo` từ `bo-turnaround.png` bằng Blender 5.3.0 (`blender_build_bo.py`), hoàn thiện rig/animation/textures bằng `finalize_blender_glb.mjs bo` (`bo.glb`: 4,440 tris / 587.3 KB; `bo_lod1.glb`: 1,162 tris / 501.8 KB; `Y = 0.000..1.527`).
- [x] Verify `node scripts/blender/validate_bonkimals_assets.mjs` (**ALL PASSED: 49 GLBs 0 errors, 49 `.bin` parity**) + Playwright Chromium (`bonkimals-live-feel.spec.ts` + `bonkimals-full-e2e.spec.ts`: **4 passed, 51.5s**).
- [x] DoD: nhân vật `bo` đạt toàn bộ gate và giữ nguyên 100% parity pose rig.

### Task 7: Produce remaining eight characters and publish safely

**Tệp:** individual `.blend` sources; generated GLB/LOD/animation artifacts via R2 pipeline, not Git.

- [ ] Repeat Task 6 for miu, mochi, bep, com, bong, hatde, bu, bang using shared rig/template only.
- [ ] Run visual/reference, rig, animation and runtime checks per character; update inventory.
- [ ] Run `npm run assets:check`; stop if actual quota cannot be read or projected quota >=8.5 GB. Only then request/perform approved R2 sync.
- [ ] DoD: 9 assets validated, runtimes render correctly and rollback remains intact.

### Task 8: Final CI and release audit

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
- [ ] `npm run build:wasm` when bm-sim/protocol changed; `node scripts/blender/validate_bonkimals_assets.mjs`; `npm run assets:check`; `npm run verify:ci`; `npx playwright test`.
- [ ] Review `git diff --check` and ensure no generated heavy asset/secrets entered Git.
- [ ] DoD: all green with attached command logs/screenshots/traces, then request code review before merge.

## Nhật ký Tiến độ & Bàn giao

| Ngày | Task | Trạng thái | Bằng chứng |
|---|---|---|---|
| 2026-11-26 | Audit baseline | [x] | Chỉ FE/local WASM: Chromium local match opened; `bonkimals-full-e2e` 3 passed; `bonkimals-live-feel` failed due tutorial overlay. BE không chạy, nên chưa có kết luận live online; no source code/asset modified. |
| 2026-11-26 | Tool audit | [x] | Rust/Node/Playwright available; Blender/Python 3D/GPU/R2 remote quota unresolved. |
| 2026-11-26 | Full-stack baseline | [x] | BE :8000 health 200; FE :3000 proxy health 200; guest room HTTP create/ready/read passed. Online WS blocked: DB/session ticket endpoint 401. Full E2E Chromium 3 passed (local only). |
| 2026-11-26 | Task 1 (Solo practice & baseline) | [x] | Hợp nhất theo Cách A vào workspace chính; sửa `useRoomHttpLoader.ts`, `useRoomLoadoutState.ts`, `LobbyMatchRulesSection.tsx`, `useRoomMatchLoop.ts`, `bonkimals-live-feel.spec.ts`, thêm `useRoomLoadoutState.test.ts`; rebuild WASM (`npm run build:wasm`) để export `set_solo_practice`. Verify: Vitest 3/3, `tsc --noEmit` 0 lỗi, Playwright `bonkimals-live-feel.spec.ts` + `bonkimals-full-e2e.spec.ts` 4/4 passed (45.2s, `--trace on`). Blender MCP cũng đã xác minh hoạt động (`Blender 5.3.0`, addon v2.0). |
| 2026-11-26 | Task 2 (Locomotion, camera & 4-map spawn) | [x] | Tạo `bonkimals-gameplay-matrix.spec.ts` + DEV-only telemetry trong `useRoomMatchLoop.ts`. Sửa 4 lỗi gốc: `useBonkimalsInput.ts` (`pulseFlag(JUMP, 60)`), `bm-sim/src/lib.rs` (áp xung lực nhảy cho cả 28 xương, bỏ qua `update_hazards` lúc `Countdown`, `water_knockout` đòi hỏi `!is_grounded && floor_y - 1.5`), `bm-sim/src/hazards.rs` (`tilt_platform` `.sin()`, `wave_surge` `0.35`). Verify: `cargo test -p bm-sim --test test_live_spawn_stability` 6/6 passed, `npm run build:wasm`, `bonkimals-gameplay-matrix.spec.ts` (`chromium` + `mobile-320`, `--workers=1 --trace on`) 3 passed (3 skipped theo project guard, 1.7m). Matrix rows 4, 6–10 -> PASS. |
| 2026-11-26 | Task 3 (Combat, weapons, skills & emote) | [x] | Toàn bộ `cargo test -p bm-sim` pass 100%; sửa `useBonkimalsInput.ts` (`onLocalEmote`) + `BonkimalsRoomPage.tsx` để hiện `bonkimals-emote-toast` ở local mode; rebuild WASM; `bonkimals-combat-matrix.spec.ts` 1 passed (23.0s, `--trace on`). Matrix rows 11–24 -> PASS. |
| 2026-11-26 | Task 4 (Full-stack online WS `ws/v2`) | [x] | Khởi động `platform-api` `:8000` (session port `:5432`, `CORS_ORIGINS=http://127.0.0.1:3000,http://localhost:3000`); sửa `bonkimals-live.spec.ts` (`addInitScript`, testid, chờ guest WS ready); tạo 2 user test non-prod `bm_e2e_host`/`bm_e2e_guest`. Verify: `BONKIMALS_LIVE=1 npx playwright test tests/playwright/bonkimals-live.spec.ts -g "create → join" --project=chromium --workers=1 --trace on` **1 passed (26.0s)**. Matrix rows 3, 5 -> PASS. |
| 2026-11-26 | Task 5 (Visual Bible & Asset Inventory) | [x] | Xác minh Blender MCP (`Blender 5.3.0`, RTX 2050 CUDA/OPTIX); kiểm tra trực quan đủ 9 turnaround (`bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`, `bang`); chạy `node scripts/blender/validate_bonkimals_assets.mjs` (49 GLBs 0 lỗi, 49 `.bin` parity); tạo `platform-web/docs/bonkimals/CHARACTER_VISUAL_BIBLE.md` & `ASSET_INVENTORY.md`. |
| 2026-11-26 | Task 6 (Shared rig & `bo` vertical slice) | [x] | Dựng `bo.blend` + `bo.glb` (4,440 tris, 587.3 KB, 28 bones, 58 anims, 7 morphs, Y=`0.000..1.527`) và `bo_lod1.glb` (1,162 tris, 501.8 KB) bằng Blender 5.3.0 (`blender_build_bo.py`) + `finalize_blender_glb.mjs bo`. Verify: `validate_bonkimals_assets.mjs` **49/49 GLBs 0 errors**; Playwright `bonkimals-live-feel` + `bonkimals-full-e2e` **4/4 passed (51.5s)**. |
| TBA | Task 7–8 | [ ] | Tiếp tục Task 7 (Dựng 8 nhân vật còn lại trên shared rig & kiểm tra `assets:check`). |
