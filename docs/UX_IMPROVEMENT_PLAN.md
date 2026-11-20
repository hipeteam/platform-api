# Bonkimals — Master UI/UX, Animation, Graphics & Game Quality Plan (v2.0)

> **Mục tiêu tối thượng:** Đưa **Bonkimals** tiệm cận chuẩn mực chất lượng thương mại của ***Party Animals*** (kết hợp tinh hoa từ *Fall Guys*, *Gang Beasts*, *Birdie Bash* và *Super Smash Bros.*) trên mọi phương diện: **tạo hình & kích thước thú 3D, animation tay chân phản hồi tức thì khi click chuột, thanh Progress Bar Người & Chó sống động, UI/UX từng màn hình/nút bấm, gameplay, đồ họa, âm thanh và kiến trúc code chống lỗi hồi quy (zero regression)**.
>
> **Phạm vi đồng bộ:**
> - Frontend (`platform-web`): `src/features/bonkimals/**`
> - Backend / Sim (`platform-api`): `games/bonkimals/{bm-protocol,bm-sim,bm-realtime}/**`
> - Kế hoạch liên quan: [2026-11-16-bonkimals-party-animals-upgrade-plan.md](file:///c:/laragon/www/platform-web/docs/superpowers/plans/2026-11-16-bonkimals-party-animals-upgrade-plan.md)

---

## 0. Đánh Giá & Kiểm Toán Bản Plan Cũ (v1.0 Audit)

Bản `UX_IMPROVEMENT_PLAN.md` (v1.0 — 51 dòng) **chưa đạt chuẩn sản xuất** vì 6 lỗ hổng nghiêm trọng sau:

| Hạng mục kiểm toán | Thực trạng ở v1.0 | Hệ quả / Rủi ro | Cách khắc phục triệt để ở v2.0 |
|---|---|---|---|
| **1. Độ chi tiết & tính thực thi** | Chỉ liệt kê gạch đầu dòng chung chung, không có file mục tiêu, không có thông số kỹ thuật hay tiêu chí nghiệm thu. | Dev/Agent làm mỗi nơi một kiểu, dễ lệch chuẩn UI/UX. | Chỉ rõ từng file, từng component, thông số px/ms/scale/shader và checklist nghiệm thu cụ thể. |
| **2. Trạng thái `[x]` ảo & link hỏng** | Đánh dấu `[x]` hàng loạt và trỏ tới 3 file không tồn tại (`COMPARISON_ANALYSIS.md`, `ACCESSIBILITY_GUIDE.md`, `TUTORIAL_STEP_DEFS.md`). | Gây hiểu lầm tiến độ thật, tài liệu phân mảnh. | Hợp nhất toàn bộ chuẩn mực vào tài liệu này; chỉ đánh dấu `[x]` sau khi qua `verify:ci` + test thực tế. |
| **3. Chất lượng thú & lỗi không cử động tay chân khi click chuột** | Hoàn toàn bỏ trống phần 3D character, tỉ lệ kích thước thú và animation chiến đấu. | Bản trước click chuột không thấy tay/chân vung rõ ràng; thú bị co `0.75` cứng nhắc (`StageActorManager.ts:89`), thiếu lực và thiếu "hồn" thú bông. | Bổ sung **Mục 2**: Client-side Action Latch (`260–340ms`), Procedural + Ragdoll Limb Swing, Hitstop `45ms`, chuẩn hóa kích thước từng loài thú. |
| **4. Thanh Progress Bar Người & Chó** | Không có thiết kế loading/progress bar đặc trưng. | Chuyển cảnh / tải trận / tiến độ Party Cup khô khan, thiếu dấu ấn thương hiệu như *Party Animals*. | Bổ sung **Mục 3**: Thiết kế chi tiết **Human & Dog Animated Progress Bar** với đầy đủ element, trạng thái, milestone và reduced-motion. |
| **5. Chiều sâu UI/UX từng màn hình** | Chỉ nói sơ qua HUD/Tutorial, bỏ qua Title Screen, Inner Lobby, Podium, nút bấm, micro-interaction, âm thanh UI. | Giao diện thiếu tính nhất quán, chưa đạt độ "đã tay, sướng mắt". | Bổ sung **Mục 4**: Đặc tả chi tiết từng màn hình, từng nút, trạng thái hover/active/disabled/focus, ánh sáng & VFX. |
| **6. Bảo vệ code & chống bug hồi quy (Regression)** | Không có ma trận edge-case, không có ngân sách hiệu năng 60fps hay tiêu chuẩn dọn bộ nhớ Three.js. | Dễ dính lỗi kẹt phím khi mất focus tab, rò rỉ VRAM, tụt FPS, lệch đồng bộ 3D vs 2.5D Canvas. | Bổ sung **Mục 5**: Ma trận Edge Cases, Anti-Regression Guardrails, Performance Budget & Automated Verification Gate. |

---

## 1. Chuẩn Mực Học Hỏi Từ Các Game Đỉnh Cao (Benchmarking)

| Game tham chiếu | Điểm tinh hoa cần học hỏi | Áp dụng cụ thể vào **Bonkimals** |
|---|---|---|
| **Party Animals** | Nhân vật thú bông mềm mại, đầu to dễ thương, cử động tay chân lủng lẳng có quán tính (active ragdoll), cảm giác đấm/ôm/đá cực "đã tay", loading bar chú chó chạy vui nhộn, HUD siêu tối giản. | Nâng cấp `PlushieRigV2` + `rigPoseMath.ts` (vung tay/chân rõ biên độ + follow-through), Stamina Ring gọn quanh nhân vật, **Progress Bar Người & Chó**, Hitstop + camera shake nhẹ khi trúng đòn. |
| **Birdie Bash** | Màn hình đầu là **Live 3D Diorama toàn màn hình** (không nhốt trong card), sảnh chờ đặt nhân vật đứng giữa sân 3D xoay 360° trực tiếp + 2 Floating Side Panels kính mờ. | Giữ vững kiến trúc Live 3D Diorama cho `BonkimalsLobbyPage` & `BonkimalsRoomPage`, bỏ hoàn toàn slider/badge kỹ thuật thừa. |
| **Fall Guys** | Nhịp độ vòng đấu dồn dập, banner chuyển pha rực rỡ dễ đọc trong 0.5s, bảng Podium vinh danh vui nhộn, nút bấm bo tròn nảy (bouncy tactile buttons), âm thanh UI phản hồi mọi cú click. | Nâng cấp `PhaseBanner`, `CountdownOverlay`, `ResultsPodium`, bổ sung UI SFX synth nhẹ khi hover/click/chọn thú/đổi map. |
| **Gang Beasts** | Tương tác vật lý hài hước (ôm, nâng, ném, bám mép sân `ledge_hang`/`ledge_climb`), đọc rõ trạng thái choáng (`stunned`/`dizzy`). | Rõ ràng hóa tư thế `grab_l`/`grab_r` (hai tay vươn ôm), `ledge_hang` (bám mép vung chân), vòng sao quay + mắt xoáy khi choáng, `Active Mash` thoát choáng chủ động. |
| **Super Smash Bros.** | Cảm giác trúng đòn (hitstop, hit sparks, knockback trail, hiệu ứng KO bay khỏi sân kèm cột sáng), phân biệt rõ vị trí người chơi giữa đám đông. | Thêm vòng tròn chân (ground ring) màu riêng + mũi tên nhỏ trên đầu `P1 / Bạn`, hitstop `45ms`, vệt gió `dropkick` & `punch`, hiệu ứng nổ bong bóng/ngôi sao khi KO. |

---

## 2. Tiêu Chuẩn Chất Lượng Cao Cho Thú 3D, Kích Thước & Animation Click Chuột

### 2.1. Khắc Phục Triệt Để Lỗi "Click Chuột Không Thấy Cử Động Tay Chân"

**Phân tích nguyên nhân gốc (Root Cause Analysis):**
1. **Xung đột xung 1-tick (`1-tick pulse overwrite`):** Trong `useBonkimalsInput.ts`, cú tap chuột trái (LMB) hoặc phải (RMB) phát cờ hành động trong thời gian rất ngắn. Khi snapshot từ server/engine trả về `idle` hoặc `walk` ở tick kế tiếp, `StageActorManager.ts` lập tức ghi đè `actionState` về `idle`/`walk` trước khi tay/chân kịp vung hết quỹ đạo!
2. **Biên độ xoay khớp quá nhỏ:** Nếu góc xoay vai (`upper_arm_l`/`upper_arm_r`) và hông (`thigh_l`/`thigh_r`) trong `rigPoseMath.ts` nhỏ hơn `45°` hoặc bị blend quá mạnh với tư thế nghỉ, nhìn từ góc camera `44°` sẽ gần như không thấy tay chân nhúc nhích.
3. **Thiếu dự đoán cục bộ tức thì (Client-Side Immediate Visual Latch):** Người chơi click chuột phải thấy tay/chân phản ứng ở **frame ngay lập tức (`< 16ms`)**, không chờ round-trip mạng.

**Giải pháp chuẩn mực bắt buộc triển khai:**
- **Cơ chế Client-Side Action Latch (`StageActorManager.ts` + `PlushieAnimationController.ts`):**
  - Ngay khi `useBonkimalsInput.ts` ghi nhận input hành động, kích hoạt một **Local Visual Action Latch** với thời lượng tối thiểu (`minDurationMs`) theo bảng dưới (không bị ghi đè bởi `idle`/`walk`, chỉ bị ngắt bởi trạng thái ưu tiên cao hơn như `hit_heavy`, `stunned`, `ko_fly`, `ragdoll`):
  - **LMB Tap (`< 150ms`) — Đấm luân phiên (`punch_l` ⇄ `punch_r`):**
    - `minDurationMs = 260ms`.
    - **Quỹ đạo tay & thân:** Windup `40ms` (kéo vai ra sau `-35°`, xoắn thân `-18°`) → Strike `90ms` (vung thẳng tay ra trước `+115°`, vươn cẳng tay `forearm` `+35°`, xoắn thân `+28°`, bước chân trụ lên) → Follow-through & Recovery `130ms` (nảy đàn hồi kiểu thú bông).
    - **VFX/SFX:** Vệt cung gió nhỏ quanh nắm đấm + tiếng *whoosh* mềm; nếu trúng mục tiêu kích hoạt **Hitstop `45ms`** + tia sáng hit-spark + rung nhẹ gamepad (`RUMBLE_PRESETS.slap`).
  - **LMB Hold (`>= 150ms`) — Ôm / Tóm (`grab_l` + `grab_r`):**
    - Duy trì suốt thời gian giữ chuột.
    - **Quỹ đạo:** Cả hai tay vươn thẳng về phía trước `+85°` và khép nhẹ vào trong `±22°`, thân hơi nghiêng về trước `+14°`, đầu rướn tới, hai chân chạy bước nhỏ gấp gáp. Khi tóm trúng đối thủ/vật thể, kẹp chặt vào vị trí mục tiêu kèm hiệu ứng rung nhẹ.
  - **RMB Click (trên mặt đất) — Đá (`kick`):**
    - `minDurationMs = 300ms`.
    - **Quỹ đạo chân & thân:** Co gối trụ, vung chân phải lên trước `+105°`, thân ngả nhẹ về sau `-20°` để giữ thăng bằng, hai tay giang ngang `±55°` tạo dáng hài hước kiểu *Party Animals*.
  - **Space + RMB (trong `DROPKICK_JUMP_WINDOW_MS = 350ms`) — Song Phi (`dropkick`):**
    - `minDurationMs = 420ms`.
    - **Quỹ đạo:** Thân xoay ngang song song mặt sân (`pitch -75°`), **cả hai chân duỗi thẳng tắp về phía trước** (`+95°`), hai tay vung ra sau, kèm vệt gió `spawnDropkickTrail` và cú lăn tiếp đất (`tumble`/`land`) có bụi khói.
  - **Cuộn chuột (`Wheel`) / Nút húc — Húc đầu (`headbutt`) / Lộn nhào (`roll_dodge`):**
    - `minDurationMs = 280ms`.
    - **Quỹ đạo:** Kéo đầu ra sau rồi lao mạnh về trước (`head pitch +55°`, `torso pitch +32°`), tai/phụ kiện văng mạnh theo quán tính Verlet spring.
- **Đảm bảo đồng bộ 2.5D Canvas Fallback:** Khi người chơi bật chế độ `2.5D` (`ObliqueArena25D.tsx`), cú click chuột cũng vẽ rõ bàn tay/bàn chân vươn ra kèm cung vệt gió để không bao giờ bị "tĩnh" ở bất kỳ chế độ render nào.

### 2.2. Chuẩn Hóa Kích Thước, Tỉ Lệ & Hình Khối Thú 3D

**Kiểm toán kích thước hiện tại:**
- Hiện tại `StageActorManager.ts:89` đang gán cứng `rig.group.scale.setScalar(0.75)` cho mọi loài thú. Điều này làm thú hơi nhỏ so với mặt sân rộng ở camera `44°`, và mất đi sự khác biệt hình thể giữa các loài (Gấu Bự không to hơn Hamster Cốm!).

**Tiêu chuẩn kích thước & tỉ lệ mới (Chuẩn *Party Animals*):**
1. **Tỉ lệ cơ thể Chibi-Plushie vàng:**
   - Tỉ lệ **Đầu : Thân = `1 : 1.15` đến `1 : 1.25`** (đầu tròn to, má phính, thân hình giọt nước/hạt đậu mềm mại, tay chân ngắn mập có đệm bàn chân).
   - **Độ cao tổng thể trên sân (`Base Scale`):** Tăng từ `0.75` lên **`0.92` làm chuẩn trung bình** (chiếm khoảng `11%–14%` chiều cao khung hình ở khoảng cách camera chuẩn, đủ lớn để đọc rõ biểu cảm mắt/miệng và cử động tay chân, nhưng vẫn đủ thoáng cho 8–10 thú hỗn chiến trên sân).
2. **Phân hóa kích thước theo loài (`SPECIES_VISUAL_SCALE`, không làm vỡ hitbox công bằng):**
   - `bu` (Bự — Gấu): `1.04` (bề thế, vai rộng, vẫn khớp collider chuẩn).
   - `bo` (Bơ — Corgi): `0.94` (thân dài nhẹ, mông tròn đặc trưng, chân ngắn).
   - `miu` (Miu — Mèo): `0.90` (thon gọn, tai nhọn, đuôi cong linh hoạt).
   - `mochi` (Mochi — Thỏ): `0.90` (tai dài lắc lư cực mạnh theo Verlet spring).
   - `bep` (Bếp — Vịt): `0.92` (mỏ vàng nổi bật, dáng đi lạch bạch biên độ lớn).
   - `com` (Cốm — Hamster): `0.86` (tròn xoe, má phồng to khi dùng kỹ năng).
   - `bong` (Xù — Cừu/Poodle): `0.95` (lớp lông xù bông nổi khối).
   - `hatde` (Hạt Dẻ — Capybara/Sóc): `0.93` (đầu vuông dễ thương, gắn quả quýt trên đỉnh đầu).
3. **Chất liệu, Biểu cảm & Secondary Motion:**
   - **Shader Smooth Matte Toy + Fur Rim:** `MeshPhysicalMaterial` với `roughness: 0.72–0.82`, `sheen: 0.45`, `sheenRoughness: 0.65`, đường chỉ khâu tinh tế (`stitching.glsl`) và ánh sáng viền ấm (`rim.glsl`) giúp tách nhân vật khỏi nền sân đấu.
   - **Mắt sống động:** Mắt đen bóng có **2 đốm sáng trắng (`catchlight`)**, tự chớp mắt ngẫu nhiên mỗi `2.8s–4.5s`, chuyển biểu cảm tức thì theo trạng thái (`idle` cười nhẹ, `punch`/`kick` nhíu mày quyết tâm, `hit`/`stunned` mắt chữ `X` hoặc xoáy tròn, `win` mắt cong hình bán nguyệt `^_^`).
   - **Bóng tiếp đất (`Contact Shadow`):** Luôn bám sát mặt sàn, thu nhỏ và mờ dần theo độ cao nhảy (`z`), giúp người chơi căn chuẩn 100% vị trí tiếp đất khi nhảy/dropkick.

---

## 3. Thiết Kế Nâng Cao: Thanh Progress Bar "Người & Chó" (Human & Dog Animated Progress Bar)

Để tạo điểm nhấn thương hiệu vui nhộn, có hồn như màn hình tải kinh điển của *Party Animals*, xây dựng component dùng chung **`BonkimalsProgressBar.tsx`** (áp dụng cho: **Loading vào trận, Matchmaking/Kết nối phòng, Chuyển hiệp Party Cup, và Tiến độ hoàn thành Tutorial**).

### 3.1. Bố Cục Trực Quan & Các Element Trên Thanh Progress

```
  [Chế độ: Party Cup • Hiệp 2/3]                                       [ 68% • Đang đồng bộ thú... ]
  
                        🏃‍♂️💨      🐕💨
  (●)═══════════════════(●)═══════[🐾🐾]═══════════════════════○═══════════════════════════════🏆
  Kết nối            Tải sân 3D                              Đồng bộ thú                    Sẵn sàng!
  
  💡 Mẹo nhanh: Nhấn Space rồi Click Phải ngay giữa không trung để tung cú Song Phi (Dropkick)!
```

### 3.2. Chi Tiết Từng Element & Chuyển Động Trên Thanh

1. **Cặp Nhân Vật "Người & Chó" (`Human & Dog Runner Pair`):**
   - **Chú Chó Bơ (Corgi thú bông):** Chạy ở **đầu mũi thanh tiến độ (`progress%`)**, dáng chạy lạch bạch nảy lên xuống (`translateY` hình sin nhịp `280ms`), tai vểnh lắc lư, đuôi ngắn ngoáy liên tục, miệng cười le lưỡi.
   - **Nhân Vật Người (Huấn luyện viên / Người chơi mini chibi):** Chạy ngay phía trước chú chó một khoảng nhỏ (cầm đồ chơi/cúp nhỏ hoặc dây dắt co giãn) — tạo cảnh **"Chó đuổi theo Người" / "Người & Chó cùng chạy về đích"** cực kỳ sinh động:
     - Giai đoạn `0% – 30%`: Khởi động vui vẻ, cả hai chạy nhịp vừa phải.
     - Giai đoạn `31% – 85%`: Tăng tốc, thân hơi nghiêng về trước (`rotate(6deg)`), sinh **vệt bụi khói (`dust puffs`)** và **dấu chân nhỏ (`paw prints`)** mờ dần phía sau.
     - Giai đoạn `86% – 99%`: Chú chó rướn người sắp chạm cúp đích, vệt sáng lấp lánh ở vạch đích `🏆`.
     - Giai đoạn `100%`: Cả Người và Chó cùng **nhảy bật lên ăn mừng (`celebrate bounce`)**, tung 6–8 hạt pháo giấy mini (confetti) quanh chiếc cúp vàng!
     - **Trạng thái kẹt mạng / chờ lâu (`stalled > 4s`):** Người quay đầu lại vẫy tay, chú chó ngồi thở hổn hển có giọt mồ hôi nhỏ + dòng trạng thái tự đổi sang *"Đang kết nối lại máy chủ..."* (không để người chơi tưởng game bị treo!).
2. **Thân Thanh Track (`Tactile Toy Track`):**
   - Chiều cao `14px–16px`, bo tròn tuyệt đối (`borderRadius: 999px`), có chiều sâu mềm (inner shadow nhẹ ở rãnh chưa chạy, gradient ấm `#38bdf8 → #2dd4bf → #fbbf24` ở phần đã chạy + sọc chéo chuyển động mượt `background-position` kiểu kẹo/đồ chơi).
   - Hỗ trợ đầy đủ **Dark Mode** (`rgba(15,23,42,0.75)` viền sáng nhẹ) & **Light Mode** (`rgba(226,232,240,0.9)` viền rõ nét), tương phản đạt chuẩn WCAG AA.
3. **Các Mốc Tiến Độ (`Milestone Nodes`):**
   - Hiển thị 3–4 chấm mốc trực quan trên thanh (ví dụ khi vào trận: `Kết nối` → `Sân đấu 3D` → `Thú bông` → `Vào trận!`; hoặc trong Party Cup: `Hiệp 1` → `Hiệp 2` → `Chung kết 🏆`).
   - Mốc đã qua sáng màu xanh ngọc kèm dấu tick nhỏ; mốc hiện tại có vòng pulse nhẹ; mốc chưa tới hiển thị mờ.
4. **Thông Tin Phụ Trợ Gọn Gàng (Không Rối Mắt):**
   - **Góc trên trái:** Nhãn ngữ cảnh (Tên Map / Chế độ chơi / Hiệp hiện tại).
   - **Góc trên phải:** Phần trăm số nguyên tabular-nums (`68%`, không nhảy layout) + text trạng thái ngắn gọn 2–4 từ.
   - **Dưới thanh:** 1 dòng **Mẹo chơi xoay vòng** (từ bộ mẹo chuẩn tiếng Việt/Anh, có thể click hoặc tự đổi mỗi `4.5s`).
5. **Tương Tác Nhỏ & Accessibility (`prefers-reduced-motion`):**
   - Người chơi có thể **click vào chú chó hoặc người trên thanh** khi đang chờ để chú chó sủa *"Gâu!"* (synth ngắn) và nhảy bật lên 1 nhịp (tạo cảm giác game có sức sống ngay cả lúc loading).
   - Khi bật `prefers-reduced-motion` hoặc chế độ Compact: tắt nhấp nhô/bụi khói/sọc chạy, giữ icon Người & Chó trượt mượt theo `progress%` bằng CSS `transform: translateX(...)` chuẩn `60fps` không gây reflow.

---

## 4. Chi Tiết Hóa UI/UX Từng Màn Hình, Nút Bấm & Element

### 4.1. Ngôn Ngữ Thiết Kế & Hệ Thống Nút Bấm (`Tactile Toy UI` trên nền `src/theme.ts`)
- **Nút Chính (Primary Pill CTA — `Bắt đầu trận`, `Chơi với Bot`, `Tạo phòng`):**
  - Bo tròn `999px`, có cạnh nổi 3D nhẹ phía dưới (`box-shadow: 0 4px 0 <darker-shade>`), hover nâng `-2px`, khi nhấn (`:active`) lún xuống `+2px` kèm âm thanh *pop* mềm.
  - Focus ring rõ ràng `2px solid #38bdf8` + `outline-offset: 2px` cho người dùng bàn phím/gamepad.
  - Trạng thái `loading` hiển thị spinner gọn bên trong mà **không làm đổi chiều rộng nút** (chống giật layout).
- **Nút Phụ & Icon Button (Âm thanh, 3D/2.5D, Cài đặt, Rời phòng):**
  - Tối thiểu vùng chạm `40×40px` (mobile `44×44px`), tooltip rõ phím tắt (ví dụ: `Tạm dừng (Esc)`), đồng bộ bề mặt kính mờ `backdrop-filter: blur(12px)`.
- **Chống AI Cliché:** Không nhồi emoji bừa bãi vào mọi nhãn, không badge góc xoay `015°`, không thanh slider xoay nhân vật, không chữ tiếng Anh thừa (`BOUNCY/SLY`) trên giao diện tiếng Việt.

### 4.2. Màn Hình Đầu (`BonkimalsLobbyPage.tsx` — Title Screen)
- **Nền `100vw × 100dvh`:** Live 3D Arena Diorama chạy thật `60fps` (4–6 bot thú bông tự chạy, đấm, đẩy nhau trên sân *Xửng Hấp Bánh Bao* hoặc *Đảo Phao Vịt*).
- **Cụm Trái:** Logo Bonkimals nổi khối + 1 dòng tagline + 3 nút Pill chính (`Chơi với Bot`, `Tạo phòng mới`, `Hướng dẫn`) + ô nhập `Mã phòng` gọn gàng (tự động `toUpperCase()`, hỗ trợ dán nhanh từ clipboard, báo lỗi rõ ngay bên dưới nếu mã sai/phòng đầy).
- **Cụm Phải:** Bảng `Top Người Chơi` gọn tối đa 5 dòng, **để trống 60–65% vùng trung tâm** để người chơi ngắm thế giới 3D.
- **Thanh Topbar tối giản:** Nút `Trang chủ` bên trái; `Tên/Avatar`, nút bật/tắt âm thanh `🔊`, nút `Cài đặt` bên phải.

### 4.3. Sảnh Phòng Chờ (`BonkimalsRoomPage.tsx` — Inner Lobby Studio)
- **Trung Tâm:** Nhân vật 3D đứng **toàn thân trực tiếp giữa mặt sân đấu thực tế** của map đang chọn (đổi map là nền 3D đổi ngay lập tức!).
  - Kéo chuột/chạm trực tiếp lên nhân vật để xoay 360° theo quán tính.
  - **Click nhanh vào nhân vật (Boop):** Nhân vật vẫy tay / nhảy vui + phát tiếng kêu đặc trưng của loài đó (kiểm chứng ngay animation & âm thanh ngay tại sảnh!).
- **Floating Panel Trái (Tùy chỉnh Thú):**
  - Lưới 8 loài thú với ảnh chân dung sạch, viền sáng khi chọn, dấu tick nhỏ góc trên.
  - Hàng chọn **Màu sắc** (swatch tròn có viền trắng khi active) + **6 Phụ kiện đầu** (`Không`, `Vương miện`, `Kính râm`, `Tai nghe`, `Mầm cây`, `Nơ`).
  - 1 thẻ ngắn gọn mô tả **Tuyệt chiêu riêng (`Skill E`)** của loài đang chọn.
- **Floating Panel Phải (Cấu hình Trận đấu):**
  - Chọn Chế độ (`Party Cup`, `Plushie Knockout`, `Color Rush`, `Gummy Candy Rush`) dạng nút gọn có icon + bộ lọc nhanh.
  - **Chọn Bản đồ dạng Thumbnail trực quan (`2×3`)** có tên tiếng Việt rõ ràng và nhãn cơ chế đặc trưng (ví dụ: *Nắp xửng nóng*, *Phao bập bênh*).
  - Công tắc `Kỹ năng Thú` + danh sách Thành viên (`4/10`) hiển thị trạng thái `Chủ phòng 👑`, `Sẵn sàng ✓`, nút thêm/bớt Bot cho chủ phòng.
  - Nút **`Bắt đầu trận`** nổi bật ở đáy panel.
- **Responsive `320px` Mobile:** Cảnh 3D chiếm 42–45% phía trên; 2 panel gộp thành 2 tab gọn `Nhân vật | Trận đấu` ở nửa dưới, cam kết `scrollWidth <= innerWidth` (0% tràn ngang).

### 4.4. Giao Diện Trong Trận (`MatchHudOverlay.tsx` & Các HUD Phụ)
- **Nguyên tắc tối giản chuẩn *Party Animals*:** Không che quá `12%` diện tích màn hình.
- **Góc Trên Giữa:** Đồng hồ đếm ngược rõ nét (`tabular-nums`), chuyển đỏ và nảy nhẹ ở 10 giây cuối; thanh nhỏ báo Hiệp hiện tại nếu đang chơi `Party Cup`.
- **Góc Dưới Trái / Quanh Nhân Vật (`StaminaRingHud.tsx`):** Vòng thể lực (Stamina) gọn gàng, tự ẩn khi đầy 100%, hiện lên khi chạy nhanh/ôm/đánh và nhấp nháy cảnh báo khi cạn kiệt (kèm hiệu ứng giọt mồ hôi trên đầu thú).
- **Góc Dưới Phải (`DesktopKeyHints.tsx` / Mobile `VirtualJoystick.tsx`):**
  - Desktop: Thanh gợi ý phím siêu gọn, tự động cập nhật theo phím đã remap (`LMB Đấm/Ôm`, `RMB Đá`, `Space Nhảy`, `E Tuyệt chiêu`, `T Biểu cảm`). Ẩn gọn khi bật Compact HUD.
  - Mobile/Touch: Joystick ảo bên trái + cụm nút hành động lớn (`Đấm`, `Ôm`, `Đá`, `Nhảy`, `Skill`) bên phải có phản hồi rung xúc giác.
- **Bánh Xe Biểu Cảm (`EmoteWheelHud.tsx`):** Chuyển sang dạng **Radial Wheel (vòng tròn 6–8 hướng)** mở bằng giữ `T` hoặc nút trên mobile, chọn nhanh bằng di chuột/stick, thả ra là phát biểu cảm + bong bóng icon trên đầu thú.
- **Thông Báo Sự Kiện (`PhaseBanner.tsx`, `ChaosCardOverlay.tsx`):**
  - Banner `3 - 2 - 1 - CHIẾN!` nảy gọn giữa màn hình.
  - Kill/KO Feed góc trên phải tối đa 3 dòng, tự biến mất sau `3.5s`.
  - **Chaos Card** (25s cuối): Lật thẻ nhanh `1.2s` ở cạnh trên, không khóa điều khiển người chơi.
  - **Active Mash Prompt:** Khi bị choáng, hiện biểu tượng phím nhấp nháy ngay gần nhân vật + thanh thoát choáng tăng dần theo tốc độ bấm.

### 4.5. Cài Đặt, Remap Phím, Hướng Dẫn & Bảng Vinh Danh (`ResultsPodium.tsx`)
- **Pause & Settings (`PauseSettingsModal.tsx`):** Chia 4 tab rõ ràng: `Điều khiển` (Remap phím bằng `RemapButtons.tsx` có kiểm tra trùng phím + nút Khôi phục mặc định + chỉnh Deadzone Gamepad & độ rung), `Đồ họa` (`3D / 2.5D`, chất lượng bóng đổ, Compact HUD), `Âm thanh` (Master / SFX / Nhạc nền), `Trợ năng` (Chế độ mù màu High Contrast, Giảm chuyển động).
- **Tutorial 6 Bước (`BonkimalsTutorialModal.tsx`):** Tự động gợi ý cho người chơi lần đầu (lưu cờ `localStorage`), có nút `Bỏ qua` luôn dễ bấm, sử dụng chính **`BonkimalsProgressBar` (Người & Chó)** ở đầu modal để chỉ tiến độ học!
- **Podium Vinh Danh (`ResultsPodium.tsx`):** Sân khấu 3D cho Top 3 thú bông nhảy ăn mừng (bục 1–2–3), hiển thị danh hiệu vui (*Vua Đẩy Sân*, *Sát Thủ Song Phi*, *Bền Bỉ Nhất*), 1 dòng mẹo sau trận, và 2 nút rõ ràng: `Chơi lại ngay` / `Về sảnh`.

---

## 5. Ma Trận Edge Cases, Tối Ưu Hiệu Năng & Chống Lỗi Hồi Quy (Zero Bug Degree)

### 5.1. Ma Trận Xử Lý Edge Cases Bắt Buộc

| Tình huống Edge Case | Rủi ro nếu không xử lý | Giải pháp bắt buộc trong code |
|---|---|---|
| **Click chuột liên tục (spam LMB/RMB)** | Animation bị reset giật cục hoặc kẹt ở frame đầu. | Hàng đợi buffer nhỏ `80ms` + luân phiên `punch_l` → `punch_r`; không reset giữa pha Strike, chỉ nối combo mượt khi vào pha Recovery. |
| **Vừa giữ LMB (ôm) vừa bấm RMB (đá)** | Xung đột trạng thái tay & chân, kẹt trạng thái `grab`. | Ưu tiên tách biệt rõ: bấm RMB khi đang `grab` sẽ thực hiện `throw` (ném mục tiêu) hoặc hủy `grab` trước khi chuyển sang `kick`. |
| **Mất focus cửa sổ / Alt+Tab khi đang giữ phím hoặc chuột** | Nhân vật tự chạy mãi hoặc ôm mãi dù đã thả tay. | Lắng nghe `window.blur` & `document.visibilitychange` trong `useBonkimalsInput.ts` để reset toàn bộ `keys`, `pointerDown`, `grabTimer`, phát 1 gói input rỗng. |
| **Click lên nút UI (Pause, Mute, Emote) trong trận** | Nhân vật bị đấm nhầm khi người chơi bấm nút HUD. | Kiểm tra `isInteractiveUiTarget(e.target)` trước khi kích hoạt đấm/ôm/đá; đảm bảo mọi nút HUD dùng `<button>` hoặc `role="button"`. |
| **Mất WebGL Context (`webglcontextlost`)** | Màn hình đen xì, đứng game. | Bắt sự kiện `webglcontextlost` trong `BonkimalsStage.tsx` / `StagePipeline.ts`, tự động fallback mượt sang `2.5D Oblique Canvas` và hiện toast thông báo nhẹ. |
| **Mạng lag / Disconnect giữa trận** | Nhân vật đóng băng hoặc thanh tiến độ đứng im mãi. | `useSnapshotInterpolation.ts` giới hạn extrapolate tối đa `150ms`; `BonkimalsProgressBar` chuyển sang trạng thái chờ kết nối lại sau `4s` và hiện nút `Thử lại`. |
| **Chuyển giữa 3D ⇄ 2.5D hoặc rời phòng liên tục** | Rò rỉ bộ nhớ GPU (VRAM leak), tụt FPS dần. | Gọi đầy đủ `dispose()` cho geometry, material, texture, shadow map và hủy `requestAnimationFrame` trong cleanup của `useEffect`. |
| **Màn hình nhỏ `320px` & `prefers-reduced-motion`** | Tràn ngang UI, nút đè lên nhau, người nhạy cảm chuyển động bị chóng mặt. | Test layout `320px` không tràn ngang; tôn trọng `useReducedMotion()` trên cả 3D camera shake, VFX lẫn thanh Progress Bar Người & Chó. |

### 5.2. Ngân Sách Hiệu Năng & Chuẩn Code Sạch
- **60fps Zero-React-Jank:** Tuyệt đối **không gọi `setState` của React** trong vòng lặp `requestAnimationFrame` hay `60Hz` physics tick; toàn bộ trạng thái khung hình ghi qua `ref` (`renderStateRef`).
- **Tối ưu GC (Zero-Allocation Hot Loop):** Tái sử dụng `THREE.Vector3`, `THREE.Quaternion`, `THREE.Euler` cấp module/instance trong `rigPoseMath.ts` và `StageActorManager.ts` — không `new THREE.Vector3()` mỗi frame.
- **Type Safety & Clean Code:** Không dùng `as any`, không `@ts-ignore`, giữ nguyên hợp đồng `ts-rs` giữa `bm-protocol` và `platform-web`.

---

## 6. Lộ Trình Triển Khai & Tiêu Chí Nghiệm Thu (Execution Roadmap)

### Phase 0 (P0 — Khẩn Cấp): Sửa Lỗi Chìm Thú & Khán Giả Dưới Sàn Đấu + Nâng Cấp Sân Đấu Đậm Chất *Party Animals*
- **Nguyên nhân gốc đã xác minh từ ảnh chụp thực tế & source code:**
  - `ArenaRenderer.ts:142-151` nâng `koPlatform` lên `stageHeight = 1.35` (`stageThickness = 0.6`) → **mặt trên sàn ở `y = 1.65`**.
  - `StageActorManager.ts:233` vẫn hardcode thú ở `y = 0.06 + heightOffset` (và shadow/VFX ở `y = 0.04–0.06`) → **thú bị chìm `1.59` đơn vị dưới sàn, chỉ ló đúng 2 chỏm tai!**
  - `ArenaBackdropAndProps.ts:70-75` vẫn đặt khán giả ở `y = -0.05` → **khán giả bị chìm lấp sau thành sàn.**
- [ ] **0.1. Nguồn Chân Lý Duy Nhất Cho Độ Cao Mặt Sàn (`getActiveFloorSurfaceY(mode)`):**
  - Xuất hàm/hằng số `floorSurfaceY` từ `ArenaRenderer.ts` (Knockout: `stageHeight + stageThickness * 0.5 = 1.65`; Color Rush / Candy Rush: đúng mặt trên sàn tương ứng) và truyền trực tiếp vào `StageActorManager.ts` (cho `actor.rig.group.position.y`, `actor.shadow.position.y`, và toàn bộ VFX bụi chân/tia sáng/vòng tiếp đất) + `StageCamera.ts` (lookAt target nâng tương ứng).
  - Nâng **Khán giả (`buildCheerSpectators`)** lên bậc khán đài nổi (`bleachers`) quanh mép sân ngang tầm hoặc cao hơn mặt sàn `0.15–0.45` đơn vị, thêm chuyển động **nhún nhảy cổ vũ lệch pha** khi có va chạm/KO.
- [ ] **0.2. Nâng Cấp Thẩm Mỹ Sân Đấu Đậm Chất *Party Animals* (Không Để Mặt Sàn Trống Trơn):**
  - Thay mặt sàn màu kem phẳng lì bằng **bề mặt có chiều sâu & kể chuyện**: họa tiết vân gỗ/nan tre xửng hấp hoặc vòng tròn trung tâm (emblem/vạch đấu trường), khe rãnh tinh tế, viền đệm bo tròn có độ bóng toy-vinyl.
  - Bổ sung **đạo cụ tương tác & bối cảnh sống động** quanh sân: dây đèn lồng ấm tỏa sáng nhẹ, cột cờ/băng rôn đung đưa, làn hơi nước/bong bóng bay lên quanh mép *Xửng Hấp Bánh Bao* hoặc gợn sóng nước quanh *Đảo Phao Vịt*, vài vật thể đồ chơi/gối nảy rải rác trên sân để bot demo ở Title Screen thực sự đuổi nhau, đấm nhau, tung bụi khói sinh động!
- **Nghiệm thu Phase 0:** Mở Title Screen & vào trận thấy **100% bàn chân thú đứng chuẩn trên mặt sàn có bóng đổ tiếp xúc (0% chìm/lơ lửng)**, khán giả đứng rõ trên khán đài cổ vũ, sân đấu có họa tiết trung tâm + đạo cụ + ánh sáng ấm đặc sắc kiểu *Party Animals*.

### Phase 1: Sửa Lỗi Cốt Lõi Thú 3D, Kích Thước & Animation Click Chuột *(Ưu tiên cao nhất)*
- [ ] **1.1. Client-Side Action Latch & Limb Swing:** Cập nhật `StageActorManager.ts`, `PlushieAnimationController.ts`, `rigPoseMath.ts`, `useBonkimalsInput.ts` để đảm bảo LMB tap (`punch_l`/`punch_r`), LMB hold (`grab`), RMB (`kick`), Space+RMB (`dropkick`), Wheel (`headbutt`) có biên độ tay/chân rõ ràng, mượt mà và phản hồi `< 16ms`.
- [ ] **1.2. Chuẩn Hóa Kích Thước & Biểu Cảm Thú:** Thay `scale.setScalar(0.75)` cố định bằng hệ số `SPECIES_VISUAL_SCALE` (`0.86 – 1.04`, trung bình `0.92`), bổ sung Hitstop `45ms`, hit-sparks và biểu cảm mắt theo trạng thái.
- [ ] **1.3. Đồng Bộ 2.5D Fallback & Edge-Case Input:** Cập nhật `ObliqueArena25D.tsx` hiển thị rõ cử động tay/chân khi đánh; bổ sung reset input khi `window.blur`/`visibilitychange`.
- **Nghiệm thu Phase 1:** Test unit cho `useBonkimalsInput` + `PlushieAnimationController` + kiểm tra trực quan click chuột trái/phải thấy rõ tay chân vung có lực ở cả 3D và 2.5D.

### Phase 2: Thanh Progress Bar "Người & Chó" (`BonkimalsProgressBar`)
- [ ] **2.1. Tạo Component `BonkimalsProgressBar.tsx`:** Dựng nhân vật Người + Chú Chó Bơ chạy trên track bo tròn, có dấu chân, bụi khói, mốc milestone, trạng thái `stalled`, ăn mừng `100%`, tương tác click "Gâu!", hỗ trợ Dark/Light & `prefers-reduced-motion`.
- [ ] **2.2. Tích Hợp Toàn Diện:** Gắn vào màn hình tải vào trận (`BonkimalsRoomPage.tsx`), chuyển hiệp `PartyCupManager.tsx`, và `BonkimalsTutorialModal.tsx`.
- **Nghiệm thu Phase 2:** Unit test render đủ các mốc `0%`, `50%`, `100%`, `stalled`, `reducedMotion`; kiểm tra `320px` mobile không tràn ngang.

### Phase 3: Đánh Bóng UI/UX Từng Màn Hình & Nút Bấm
- [ ] **3.1. Title Screen & Inner Lobby:** Hoàn thiện nút Tactile Pill, click-to-boop nhân vật giữa sân 3D, Thumbnail 6 bản đồ, bộ lọc chế độ chơi & Preset Party Cup (`LobbySettingsPanel.tsx`).
- [ ] **3.2. In-Match HUD & Emote Wheel:** Nâng cấp `EmoteWheelHud.tsx` sang Radial Wheel, tinh gọn `MatchHudOverlay.tsx`, nâng cấp hiệu ứng `ChaosCardOverlay.tsx` và `ResultsPodium.tsx`.
- [ ] **3.3. Accessibility & Audio Polish:** Hoàn thiện High Contrast mode, kiểm tra xung đột phím trong `RemapButtons.tsx`, bổ sung UI SFX nhẹ cho các nút bấm.
- **Nghiệm thu Phase 3:** Kiểm tra cả Light/Dark mode, bàn phím Tab/Enter/Esc, và `320px` mobile.

### Phase 4: Kiểm Định Toàn Diện & Chống Hồi Quy (Final CI Gate)
- [ ] **Frontend (`platform-web`):** Chạy `npm run verify:ci` (`check:deps`, `typecheck`, `lint`, `vitest`, `vite build`) + `npm run test:e2e` (Playwright + axe-core).
- [ ] **Backend (`platform-api`):** Chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`.
- [ ] **Memory & FPS Check:** Xác nhận `0` VRAM leak khi vào/ra phòng 5 lần liên tiếp và duy trì `60fps` ổn định.
