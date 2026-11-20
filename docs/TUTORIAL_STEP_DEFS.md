# Tutorial Step Definitions - Bonkimals

## Schema Definition
Each tutorial step follows this JSON schema:
```json
{
  "id": "string",
  "titleVi": "string",
  "titleEn": "string",
  "descVi": "string",
  "descEn": "string",
  "keys": "string[]",
  "practiceLabelVi": "string",
  "practiceLabelEn": "string",
  "feedbackVi": "string",
  "feedbackEn": "string"
}
```

## Current Steps (6 total - expanded)

### Step 1: Move, Jump, Sprint & Roll
```json
{
  "id": "move_jump_dash",
  "titleVi": "1. Di chuyển, Nhảy, Chạy Nhanh & Lăn Né",
  "titleEn": "1. Move, Jump, Sprint & Commando Roll",
  "descVi": "Dùng WASD (hoặc phím mũi chân) để di chuyển, nhấn Spacebar để nhảy, giữ Left Shift để chạy nhanh (Run), và kết hợp Giữ Left Shift + Chuột giữa / Cuộn chuột (hoặc Shift + C) để Lăn né (Commando Roll).",
  "descEn": "Use WASD (or Arrow keys) to move, Spacebar to jump, hold Left Shift to sprint, and combine Hold Left Shift + Middle Click / Scroll (or Shift + C) for an evasive Commando Roll.",
  "keys": ["WASD / Arrows", "Space (Jump)", "Left Shift (Run)", "Shift + MMB/Wheel (Commando Roll)"],
  "practiceLabelVi": "Thử Chạy & Lăn Né",
  "practiceLabelEn": "Test Sprint & Roll",
  "feedbackVi": "Đã khớp động tác chạy + nhảy 3D!",
  "feedbackEn": "3D Move & Jump synced!"
}
```

### Step 2: Punch, Kick, Headbutt & Drop Kick
```json
{
  "id": "combat_ko",
  "titleVi": "2. Đấm, Đá, Húc Đầu & Đá Bay (Drop Kick)",
  "titleEn": "2. Punch, Kick, Headbutt & Drop Kick",
  "descVi": "Nhấp nhanh Chuột trái (LMB) để Đấm, nhấp Chuột phải (RMB) để Đá, nhấn Chuột giữa / Cuộn chuột (hoặc C) để Húc đầu, và kết hợp Spacebar + Chuột phải (RMB) trên không để tung Đá bay (Drop Kick) gây KO!",
  "descEn": "Left Click (LMB) to Punch, Right Click (RMB) to Kick, Middle Click / Scroll Wheel (or C) to Headbutt, and combine Spacebar + Right Click (RMB) mid-air for a flying Drop Kick!",
  "keys": ["LMB Tap (Punch)", "RMB Click (Kick)", "MMB / Wheel / C (Headbutt)", "Space + RMB (Drop Kick)"],
  "practiceLabelVi": "Thử Combo Cận Chiến",
  "practiceLabelEn": "Test Combat Combos",
  "feedbackVi": "Combo đấm + đá bay chuẩn xác — Dizzy +45!",
  "feedbackEn": "Punch + Drop Kick combo landed — Dizzy +45!"
}
```

### Step 3: Grab, Climb, Throw & Drop Weapon
```json
{
  "id": "grab_carry",
  "titleVi": "3. Túm, Leo Trèo, Ném & Thả Vũ Khí",
  "titleEn": "3. Grab, Climb, Throw & Drop Weapon",
  "descVi": "Giữ Chuột trái (Hold LMB ≥0.15s) để Túm đối thủ/vật phẩm (thả LMB để buông). Khi đang Giữ LMB: nhấn Spacebar để Leo trèo (Climb), hoặc nhấp Chuột phải (Hold LMB + RMB) để Ném (Throw). Nhấn F để Thả vũ khí!",
  "descEn": "Hold Left Click (Hold LMB ≥0.15s) to Grab rivals or items (release LMB to let go). While holding LMB: press Spacebar to Climb ledges, or Right Click (Hold LMB + RMB) to Throw. Press F to Drop Weapon!",
  "keys": ["Hold LMB (Grab)", "Hold LMB + Space (Climb)", "Hold LMB + RMB (Throw)", "F (Drop Weapon)"],
  "practiceLabelVi": "Thử Túm, Leo & Ném",
  "practiceLabelEn": "Test Grab, Climb & Throw",
  "feedbackVi": "Đã gắn khớp Grab & sẵn sàng leo/ném!",
  "feedbackEn": "Grab, Climb & Throw combos locked!"
}
```

### Step 4: Special Skill, Emotes & Ghost
```json
{
  "id": "weapons_ghost",
  "titleVi": "4. Chiêu Đặc Biệt, Biểu Cảm & Ghost",
  "titleEn": "4. Special Skill, Emotes & Ghost",
  "descVi": "Nhấn R tung Chiêu đặc biệt của thú, nhấn V hoặc Tab để mở vòng Biểu cảm (chọn 1–6), nhấp Spacebar liên tục để giãy thoát (Mash) và nhấn Spacebar để phá rối khi thành Ghost.",
  "descEn": "Press R for your Signature Skill, press V or Tab to open the Emote Wheel (1–6 to trigger), Mash Spacebar to escape grabs, and press Spacebar to haunt rivals as a Ghost.",
  "keys": ["R (Skill)", "V / Tab (Emote)", "Space (Mash / Haunt)"],
  "practiceLabelVi": "Thử Chiêu & Biểu Cảm",
  "practiceLabelEn": "Test Skill & Emotes",
  "feedbackVi": "Sẵn sàng vào đấu trường Bonkimals!",
  "feedbackEn": "Ready for the Bonkimals arena!"
}
```

### Step 5: Weapon Usage (NEW)
```json
{
  "id": "weapon_usage",
  "titleVi": "5. Sử Dụng Vũ khí Và Vật phẩm",
  "titleEn": "5. Using Weapons & Items",
  "descVi": "Thîm vũ khí rơi trên sân (búa, cuch�, súng đá ...). Khi nhặt được, dùng LMB đấm với vũ khí, RMM tấn công específico cho từng loại (ví dụ: súng bắn, súng đóng băng). Vũ khí gây tăng dizzy cho đối thủ.",
  "descEn": "Weapons spawn on the map (hammer, bat, gun, etc.). When picked up, use LMB to punch with weapon, RMB for weapon‑specific attack (e.g., shoot, freeze). Weapons increase victim's dizzy buildup.",
  "keys": ["LMB (Weapon Punch)", "RMB (Weapon Attack)", "F (Drop Weapon)"],
  "practiceLabelVi": "Thử Vũ khí",
  "practiceLabelEn": "Test Weapons",
  "feedbackVi": "Đã nắm được cơ chế vũ khí!",
  "feedbackEn": "Weapon mechanics understood!"
}
```

### Step 6: Chaos Cards (NEW)
```json
{
  "id": "chaos_cards",
  "titleVi": "6. Thẻ Hỗn Loạn & Kết Thúc Trận",
  "titleEn": "6. Chaos Cards & Match End",
  "descVi": "Giữa các hiệp sẽ rút Thẻ Hỗn Loạn (ví dụ: Lật Đảo trọng lực, Tăng tốc, Làm nhỏ...). Thẻ này thay đổi quy tắc chơi cho hiệp sau. Trận kết thúc khi đạt max round hoặc hết người sống. Ghost có thể hái tương tác từ sân sau khi bị eliminated.",
  "descEn": "Between rounds a Chaos Card is drawn (e.g., Gravity Flip, Sugar Rush, Shrink Ray). This alters rules for the next round. Match ends when max rounds reached or last player standing. Ghosts can interact with living players after elimination.",
  "keys": ["Chaos Card display (auto)", "No input required"],
  "practiceLabelVi": "Thử Thẻ Hỗn Loạn",
  "practiceLabelEn": "Test Chaos Cards",
  "feedbackVi": "Hiểu cơ chế thẻ hỗn loạn!",
  "feedbackEn": "Chaos card mechanics understood!"
}
```

## Usage in Code
- `BonkimalsTutorialModal.tsx` imports `TUTORIAL_STEPS` from this file (currently inline, will import from here)
- Step auto‑advance uses `resolveAutoTutorialStep(remainingSec)` which maps elapsed time to step index
- Completion stored in `localStorage` under `bonkimals:tutorial_completed_v1`