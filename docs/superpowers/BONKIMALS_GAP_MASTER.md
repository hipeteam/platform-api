# Bonkimals Gap Master Analysis — Đối Sánh Party Animals & Fall Guys
> **Benchmarks:** Party Animals (Recreate Games) · Fall Guys (Mediatonic)
> **Author:** Antigravity Universal Agent Framework
> **Generated:** 2026-11-21
> **Target:** Đưa chất lượng gameplay, cảm giác va chạm và độ hoàn thiện của Bonkimals đạt chuẩn thương mại cao cấp trên nền Web/WASM.

---

## 🏆 Bảng Điểm Đánh Giá Hiện Trạng (Score Card)

| Hạng mục trọng điểm | Bonkimals Hiện Tại | Chuẩn Party Animals | Chuẩn Fall Guys | Mức độ Gap |
|---|---|---|---|---|
| **Physics & Ragdoll Feel** | **6.5 / 10** | **9.5 / 10** | 7.5 / 10 | 🔴 **P0 (Lớn)** |
| **Locomotion & Controller Feel** | **6.8 / 10** | 9.0 / 10 | **9.5 / 10** | 🔴 **P0 (Lớn)** |
| **Combat & Interactions Depth** | **7.0 / 10** | **9.8 / 10** | 5.5 / 10 | 🔴 **P0 (Lớn)** |
| **Animation Clips & Poses** | **7.2 / 10** (43 clips) | **9.5 / 10** (~130 clips) | 8.5 / 10 | 🟡 **P1 (Vừa)** |
| **Visual Toy Shader & Lighting**| **8.0 / 10** (Fuzz/Subsurf) | **9.5 / 10** (Fur/PBR) | 8.8 / 10 | 🟡 **P1 (Vừa)** |
| **Audio & SFX Feedback** | **5.5 / 10** (Synthesizer) | **9.2 / 10** (Foley/Voice) | **9.5 / 10** (Iconic SFX) | 🔴 **P0 (Lớn)** |
| **Level Flow & Hazards** | **7.5 / 10** (16 maps) | 9.0 / 10 (20 maps) | **9.8 / 10** (60+ maps) | 🟡 **P1 (Vừa)** |
| **Netcode & Client Prediction** | **7.8 / 10** (WASM Sim) | **9.0 / 10** (Rollback) | 8.0 / 10 | 🟡 **P1 (Vừa)** |
| **Diegetic UI & HUD** | **8.2 / 10** (Đã tối giản) | **9.0 / 10** (Diegetic) | 8.5 / 10 | 🟢 **P2 (Nhỏ)** |
| **Bản sắc riêng (Uniqueness)** | **8.8 / 10** (Cards/Ghost) | 8.0 / 10 | 7.5 / 10 | 🌟 **Vượt trội** |

---

## 🔴 Nhóm P0 — Những Điểm Chưa Đạt Cực Kỳ Quan Trọng (Gameplay Feel)

### 1. Physics & Ragdoll: Thiếu "Cảm Giác Đầm Tay" và Quán Tính Khối Lượng (Inertia)
- **Chuẩn Party Animals:** Mỗi con thú bông có khối lượng thực sự (Center of Mass được đặt thấp ở hông). Khi vung cú đấm nặng, cả thân mình bị vặn theo đà (torso twist). Khi ngã, các chi va đập tự nhiên nhờ **Self-collision** giữa các chi và **Soft Joint Limits** có đàn hồi lò xo (muscle stiffness hồi phục dần).
- **Hiện trạng Bonkimals:**
  - `bm-sim` đã có 28 xương và PD controller, nhưng trọng tâm di chuyển còn hơi "nhẹ bỗng" (floaty).
  - Thiếu **Limb Self-Collision**: các khớp tay chân khi bị đánh văng mạnh đôi khi bị đâm xuyên qua thân mình hoặc xuyên vào nhau trước khi hồi phục.
  - Thiếu **Procedural Hit Reacts**: Khi bị đấm trúng đầu từ bên trái, đầu và cổ phải giật ngược sang phải theo góc va chạm thực tế (directional flinch).

### 2. Locomotion: Thiếu Cơ Chế "Bù Trừ Cảm Giác" (Game Feel Forgiveness)
- **Chuẩn Fall Guys & Party Animals:**
  - **Coyote Time (~120ms):** Khi chạy ra khỏi mép vực, người chơi vẫn có thể ấn Nhảy trong vòng 120ms tiếp theo mà không bị rơi tụt xuống.
  - **Jump Buffering (~100ms):** Khi đang trên không và sắp tiếp đất, ấn Nhảy trước 100ms thì ngay khi chạm đất nhân vật sẽ tự động bật nhảy lại ngay lập tức.
  - **Variable Jump Height:** Giữ nút Nhảy sẽ bay cao hơn nhấn nhả nhanh (tạo sự phân cấp kỹ năng nhảy vượt chướng ngại vật).
  - **Air Control Tapering:** Giảm gia tốc điều hướng trên không xuống 40% để người chơi có cảm giác "phải căn lực nhảy", tránh việc đổi hướng 180° giữa không trung như bong bóng.
- **Hiện trạng Bonkimals:** Nhảy dùng cố định `JUMP_IMPULSE = 8.0`, chưa có Coyote Time và Jump Buffering, khiến các pha nhảy cạnh mép map đôi khi cho cảm giác "bị hụt nút".

### 3. Combat: Thiếu Cơ Chế "Hit Pause" (Freeze Frame) và Đòn Nhấc Quăng (Throw Physics)
- **Chuẩn Party Animals:**
  - **Hit Pause (1-3 frames dừng hình khi trúng đòn nặng):** Khi một cú đấm ngàn cân hay cú vung xẻng trúng đích, cả 2 nhân vật dừng hình ~30-50ms kết hợp rung màn hình (camera shake) nhẹ. Điều này tạo ra "độ đã" (impact crunch) tối thượng.
  - **Throw Trajectory Arc:** Khi ôm bổng đối thủ qua đầu (`CarryOverhead`), người chơi có thể xoay tròn người để lấy lực ly tâm (centrifugal spin) rồi nhả ra ném đối thủ bay xa ra khỏi võ đài.
- **Hiện trạng Bonkimals:** Cú đánh đã trừ máu và tạo knockback nhưng diễn ra liên tục không có micro-freeze, làm giảm độ "nặng ký" của cú đấm. Thao tác ném đối thủ chủ yếu phụ thuộc vào vector vận tốc cơ bản.

### 4. Audio: Thiếu Foley Sound Thiết Yếu và Tiếng Kêu Ngộ Nghĩnh (Plushie Voices)
- **Chuẩn Fall Guys & Party Animals:**
  - Fall Guys nổi tiếng với tiếng "Woo-woo!", tiếng bẹp dí khi rơi tự do, tiếng "pop" khi va vào đệm cao su.
  - Party Animals có tiếng thở hổn hển khi cạn stamina, tiếng "chít chít" ngộ nghĩnh của từng loài thú khi bị đấm trúng hoặc khi quẫy đạp.
- **Hiện trạng Bonkimals:**
  - Hiện tại hệ thống âm thanh chủ yếu là tiếng tổng hợp WebAudio (`audioSynthPresets.ts`, `impactSfxSynth.ts`), chưa có bộ sample âm thanh thực tế (`.ogg`/`.mp3`) tiếng thú kêu, tiếng rách vải bông, tiếng keng leng beng kim loại khi nhặt xẻng/chảo.

---

## 🟡 Nhóm P1 — Những Điểm Cần Cải Thiện Về Độ Mượt Mà & Trải Nghiệm (Polish)

### 1. Camera Auto-Framing Động Theo Tình Huống
- **Chuẩn Party Animals & Fall Guys:**
  - Camera tự động zoom out mượt mà khi các đấu thủ tản ra xa nhau, và tự động zoom in kịch tính vào 2 đấu thủ cuối cùng khi đấu solo sinh tử.
  - Tránh hoàn toàn việc người chơi bị góc khuất của chướng ngại vật che mắt.
- **Hiện trạng Bonkimals:** Camera hiện tại bám theo tâm người chơi hoặc camera cố định (2.5D / 3D orbit), cần thêm thuật toán tính Bounding Sphere bao quanh tất cả người chơi còn sống để tự động điều chỉnh khoảng cách (Smooth Dynamic Framing).

### 2. Spectator Mode (Chế Độ Khán Giả Khi Bị Loại)
- **Chuẩn Fall Guys:** Sau khi bị rơi khỏi sàn đấu, người chơi lập tức chuyển sang góc nhìn camera của người chơi khác, có thể chuyển qua lại bằng phím mũi tên hoặc chuột, kèm theo các nút thả cảm xúc cổ vũ.
- **Hiện trạng Bonkimals:** Đã có hệ thống **Ghost Toy** rất độc đáo (người chết biến thành đồ chơi ma bay lơ lửng quấy rối người sống). Tuy nhiên cần bổ sung thêm chế độ Free-cam / Player-cam truyền thống cho người chơi thích ngồi xem kịch tính.

### 3. Tương Tác Bề Mặt Đặc Thù (Surface Physics)
- **Băng trơn (Ice):** Giảm ma sát còn 0.05, khi đổi hướng chân trượt dài tạo tình huống hài hước.
- **Bùn / Kẹo dính (Slime):** Giảm 50% tốc độ chạy, không thể nhảy cao.
- **Băng chuyền (Conveyor Belts):** Áp lực đẩy liên tục theo hướng mũi tên chuyển động.

---

## 🌟 Điểm Bonkimals Đã Vượt Trội Hoặc Có Bản Sắc Riêng Cần Phát Huy

1. **Chạy Ngay Trên Trình Duyệt Không Cần Cài Đặt (Zero-Install Web/WASM):**
   - Party Animals và Fall Guys yêu cầu máy tính cấu hình cao, tải về 15-30 GB.
   - Bonkimals chạy mượt mà ngay trên Chrome, Safari, Edge cả trên PC và Mobile với thời gian tải dưới 3 giây.
2. **Cơ Chế Bài Biến Dị Sàn Đấu (Chaos Cards System):**
   - Giữa trận đấu, sàn đấu kích hoạt các lá bài quái chiêu: Trọng lực mặt trăng, Bom nổ ngẫu nhiên, Sàn bật lò xo liên hoàn — tạo sự bất ngờ mà Fall Guys không có.
3. **Cơ Chế Bóng Ma Quấy Rối (Ghost Toy Mechanic):**
   - Người chơi bị knockout không phải ngồi chờ thụ động; họ hóa thành bóng ma bay quanh ném vỏ chuối, đẩy đồ chơi ngáng chân người còn sống.
4. **Hệ Thống Dual Render 2.5D / 3D Tiên Phong:**
   - Người dùng máy yếu có thể chuyển sang chế độ Oblique 2.5D cực nhẹ, máy mạnh chuyển sang 3D Three.js PBR chân thực.

---

## 🚀 Lộ Trình Cải Thiện Cụ Thể (Superpowers Roadmap)

### Giai đoạn 1: Nâng Tầm "Game Feel" Cốt Lõi (Core Feel Sprint)
- [ ] **1.1 Thêm Coyote Time (120ms) & Jump Buffering (100ms)** vào `bm-sim/src/ragdoll.rs` và `useBonkimalsInput.ts`.
- [ ] **1.2 Cân Chỉnh Trọng Tâm Quán Tính (COM & Inertia):** Tăng trọng lượng phần hông (pelvis), giảm air control xuống 45% để bước chạy có độ bám và độ lết tự nhiên.
- [ ] **1.3 Tích Hợp Hit Pause (Freeze Frame 40ms) & Camera Shake:** Thêm micro-pause vào `bm-sim` khi có va chạm sát thương lớn > 20 damage.
- [ ] **1.4 Tinh Chỉnh Cơ Chế Quăng Ném (Centrifugal Throw):** Tính toán vận tốc góc của thân trên khi ném để đối thủ bay theo quỹ đạo parabol chuẩn xác.

### Giai đoạn 2: Bổ Sung Âm Thanh Foley & Giọng Thú Bông (Audio Polish)
- [ ] **2.1 Tích hợp thư viện âm thanh SFX chuẩn `.ogg`:** Tiếng ngã bẹp, tiếng đấm thụi, tiếng kim loại va chạm, tiếng nhảy tưng.
- [ ] **2.2 Tạo âm thanh biểu cảm ngộ nghĩnh (Plushie Grunts):** Mỗi loài thú (Corgi, Mèo, Vịt, Khủng long) có bộ voice pitch riêng biệt khi vung đấm, khi nhảy và khi bị rơi xuống vực.

### Giai đoạn 3: Camera Thông Minh & Trải Nghiệm Khán Giả (Camera & Spectator)
- [ ] **3.1 Dynamic Bounding-Sphere Framing:** Camera tự động bao quát nhóm người chơi còn sống, tự động zoom cận cảnh khi chỉ còn 2 người.
- [ ] **3.2 Nâng cấp Chế Độ Khán Giả:** Cho phép chuyển đổi linh hoạt giữa góc nhìn Ghost Toy và góc nhìn theo chân (Follow-Cam) người chơi đang dẫn đầu.
