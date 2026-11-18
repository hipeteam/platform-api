# Bonkimals 3D Production Rebuild Plan — Party Animals Parity

> **Mục tiêu:** Nâng toàn bộ hệ thống 3D Bonkimals từ draft (~5%) lên production parity với Party Animals (≥90%) trong Wave 5A + 5B.
> **Cập nhật:** 2026-11-18 | **Liên quan:** Wave 5 trong `PLATFORM_FULLSTACK_REFACTOR_AND_BONKIMALS_MASTER_PLAN.md`

---

## Tình Trạng Hiện Tại (Baseline Audit)

### Critical Gaps — phải sửa trước mọi thứ khác

| # | Vấn đề | File | Mức độ |
|---|---|---|---|
| 1 | **8 GLB mesh tĩnh — 0 bones, 0 skin weights, 0 animation clips** | `public/assets/bonkimals/models/*.glb` | 🔴 P0 |
| 2 | **Fur shells áp nhầm cho ếch/vịt/khủng long** (không có lông) | `plushie3DBuilder.ts:441-446` | 🔴 P0 |
| 3 | **`sheen: 1.0` + `emissiveIntensity: 0.04`** → ánh sáng chói bất tự nhiên | `PlushieFurMaterial.ts:94,100` | 🔴 P0 |
| 4 | **Màu tùy chỉnh chỉ đổi thân** — tay/chân/tai/đuôi vẫn màu gốc | `plushie3DBuilder.ts:425,465,680` | 🔴 P0 |
| 5 | **2 render path song song** (`3d-glb` / `3d-geo`) không nhất quán | `plushie3DBuilder.ts:399-406` | 🟡 P1 |
| 6 | **Không có skinType per-species** — API không phân biệt lông/da | `theme.ts` | 🟡 P1 |
| 7 | **Không có HDRI / Post FX** trên geo mode | `Plushie360Preview3D.tsx` | 🟡 P1 |
| 8 | **0 shape keys** (blink, squash, happy, ouch...) | Tất cả GLB | 🟡 P1 |
| 9 | **Không có spatial audio** per-species | `sound.ts` | 🟢 P2 |
| 10 | **Camera không auto-frame** theo số người chơi | `BonkimalsStage.tsx` | 🟢 P2 |

---

## Wave 5A — Visual Foundation (1 tuần) — KHÔNG cần Blender

### Sprint 5A-1: Critical Material Fixes (ngày 1–2)

#### 5A-1a: Add `skinType` to `PlushieDef` (theme.ts)
```
fur    → bo, miu, mochi, bong, hatde
feather → bep  
smooth  → com, bu
```

#### 5A-1b: Fix lighting across all 3D files
| File | Thay đổi |
|---|---|
| `PlushieFurMaterial.ts` | `sheen: 1.0 → 0.45`, `sheenRoughness: 0.72 → 0.86`, `emissiveIntensity: 0.04 → 0.0` |
| `PlushieFurShells.ts` | `emissiveIntensity: 0.06 → 0.02` |
| `plushie3DBuilder.ts` | `emissiveIntensity: 0.14 → 0.0`, `sheen: 0.9 → 0.45`, fur shell guard per-species |
| `Plushie360Preview3D.tsx` | `toneMappingExposure: 1.04 → 0.92`, `environmentIntensity: 0.86 → 0.70`, `hemiLight: 1.15 → 0.82` |

#### 5A-1c: Fix color sync — ALL parts change together
```ts
// Khi customColor được set:
// - effectiveAccent = darker shade của customColor (hsl.l * 0.65)
// - bellyColor = lighter tint của customColor (hsl.l * 1.35 + 0.25)
// - accentMat, footMat, beakMat, earMat TẤT CẢ dùng effectiveAccent
// - Không còn hardcoded '#FF922B' cho duck/beak khi có customColor
```

#### 5A-1d: Fur shell guard — species-based
```ts
const FUR_SPECIES = new Set(['bo', 'miu', 'mochi', 'bong', 'hatde']);
// com (ếch) → smooth glass-like skin, NO fur
// bep (vịt) → subtle feather bump texture only, NO fur shells
// bu (dino) → smooth scaly skin, NO fur
```

### Sprint 5A-2: Unified Render Path (ngày 3–4)

**Xóa toggle `3d-glb / 3d-geo`** khỏi `Plushie360Preview3D.tsx` và `Plushie360Preview.tsx`.

**Quy tắc 1 path duy nhất:**
```
createUnifiedPlushie(plushie, customColor):
  1. Try load GLB → nếu thành công → apply UnifiedMaterial + fur shells per skinType
  2. Fallback → geo procedural (hiện tại) + same material logic
  3. User không thấy sự khác biệt
```

**UnifiedMaterial theo skinType:**
```ts
smooth: { roughness: 0.72, sheen: 0.28, sheenRoughness: 0.92, emissiveIntensity: 0 }
feather: { roughness: 0.80, sheen: 0.35, bumpOnly: true, noFurShells: true, emissiveIntensity: 0 }
fur:    { roughness: 0.88, sheen: 0.45, sheenRoughness: 0.86, furShells: true, emissiveIntensity: 0 }
```

### Sprint 5A-3: Character Visual Bible (ngày 5–7)

**Dùng `image-generator` subagent** tạo reference sheets cho TẤT CẢ 8 nhân vật trước khi làm mesh 3D thật.

#### Prompt template chuẩn (điều chỉnh per-species):

**Cốm (Ếch Xanh — smooth skin):**
```
Chibi plushie toy frog character. 
Mint green smooth glossy skin (#51CF66), light green belly patch (#D8F5A2).
NO fur — smooth rubber/vinyl-like surface texture.
Big chibi round head (60% of body height), tiny body, stubby arms, wide flat feet.
Round cute black eyes with white catchlights, rosy pink cheek blush.
Frog eye bumps on top of head. Big smile.
Style: Party Animals game, Fall Guys, Stumble Guys — chibi kawaii plushie aesthetic.
4-angle turnaround: front, left side, back, 3/4 front-left.
Soft pastel studio lighting (#FFF5E0 background), no shadows on background.
High quality concept art, clean lines.
```

**Bơ (Corgi — fur):**
```
Chibi plushie toy corgi dog character.
Warm tan fur (#D4A574) with cream/beige belly, brown accent paws and folded ears.
Fluffy thick fur texture, visible fur direction on body.
Stubby corgi legs, fluffy butt, floppy folded ears.
Round black eyes with catchlight, tiny black nose, little mouth smile.
Style: Party Animals game chibi plushie aesthetic.
4-angle turnaround: front, left side, back, 3/4 front-left.
Pastel studio lighting, clean white background.
```

**Miu (Mèo Tam Thể — fur):**
```
Chibi plushie calico cat character.
Cream/off-white base fur with orange patch left side, dark brown patch right side, tabby stripes on forehead.
Long curling tail, slightly sly narrow eyes with catchlights, tiny pink nose.
Soft fur texture. Pointed ears with pink inner ear.
Style: Party Animals chibi plushie aesthetic.
4-angle turnaround: front, left, back, 3/4.
Soft studio lighting.
```

**Mochi (Thỏ Trắng — fur):**
```
Chibi plushie white rabbit character.
Pure white fluffy fur, pink inner ear, pink blush cheeks, tiny buck tooth visible.
Very tall thin rabbit ears (taller than head height), small stubby tail.
Bright sparkly round eyes with catchlight.
Style: Party Animals chibi plushie aesthetic.
4-angle turnaround: front, left, back, 3/4.
```

**Bếp (Vịt Vàng — feather/smooth):**
```
Chibi plushie yellow duck character.
Bright yellow (#FFD43B) smooth-feathered body, orange beak and feet.
Small round body, tiny wing-arms, wide waddle stance.
Happy expression, cute round eyes.
Style: Party Animals chibi plushie aesthetic.
4-angle turnaround: front, left, back, 3/4.
```

**Xù (Gấu Trúc Đỏ — fur):**
```
Chibi plushie red panda character.
Terracotta/rust red fur (#E87A5C), cream muzzle, dark eye mask stripes, 
striped fluffy tail (alternating rust and cream bands).
Round face, cream cheek patches, small rounded ears.
Style: Party Animals chibi plushie aesthetic.
4-angle turnaround.
```

**Hạt Dẻ (Capybara — fur):**
```
Chibi plushie capybara character.
Warm brown fur (#B8956A), slightly boxy rectangular head, calm derpy expression.
Wide flat nose, small ears, calm half-open eyes.
Barrel-shaped thick body, stumpy legs.
Style: Party Animals chibi plushie aesthetic.
4-angle turnaround.
```

**Bự (Khủng Long — smooth):**
```
Chibi plushie toy dinosaur character.
Sky blue smooth skin (#74C0FC), lighter blue belly, small rounded dorsal spines along back.
Wide cute face, tiny arms, round stubby legs, long tail.
Happy derpy expression, round eyes.
Style: Party Animals chibi plushie aesthetic.
4-angle turnaround.
```

---

## Wave 5B — Full Production 3D (2–3 tuần) — Cần Blender MCP

### Yêu Cầu Tool Setup

```bash
# Cài Blender MCP (nếu chưa có):
uvx blender-mcp  # hoặc theo hướng dẫn trong mcp_config.json

# Cài gltf-transform CLI:
npm install -g @gltf-transform/cli

# Cài gltf-validator:
npm install -g gltf-validator

# Check Blender version (cần 4.0+):
blender --version
```

### Sprint 5B-1: Mesh Production Per Character (3–5 ngày)

#### Quy trình per-character (ví dụ Cốm):

**Bước 1 — Base Sculpt:**
```python
# Blender MCP script: sculpt_base.py
# 1. Import reference image (turnaround sheet từ 5A-3)
# 2. Tạo base mesh từ sphere + extrude cho head/body
# 3. Sculpt chibi proportions:
#    - Head = 55-60% tổng chiều cao
#    - Body chubby rounded
#    - Arms tiny, feet wide flat (ếch)
# 4. Target: 3,500–5,500 triangles (LOD0)
```

**Bước 2 — Retopo & UV:**
```
- RetopoFlow hoặc manual retopology
- UV unwrap: 1 UV island per body region
- UV layout: head (40%), body (35%), limbs (25%)
- No UV overlap, margin ≥ 2px tại 512x512
```

**Bước 3 — Texture Bake:**
```
- Normal map 512x512 (bake từ high-poly)
- AO map 256x256
- Fur flow direction map (chỉ cho fur species)
- Stitch seam pattern (overlay lên normal)
```

**Bước 4 — Skeleton (12 bones gameplay + 16 fx bones):**
```
Gameplay bones (12):
  pelvis, spine, chest, head,
  upper_arm_l, upper_arm_r,
  forearm_l, forearm_r,
  thigh_l, thigh_r,
  shin_l, shin_r

FX bones (16) — spring physics:
  fx_ear_l, fx_ear_r,         (2)
  fx_tail_1, fx_tail_2,       (2)
  fx_cheek_l, fx_cheek_r,     (2)
  fx_belly,                    (1)
  fx_hand_l, fx_hand_r,       (2)
  fx_toe_l, fx_toe_r,         (2)
  socket_head,                 (1)
  socket_hand_l, socket_hand_r,(2)
  socket_back                  (1)
  = 15 fx + 1 socket = 16

TỔNG: 28 bones
```

**Bước 5 — Skin Weights:**
```
- Auto-weight → manual correction
- Smooth weight transitions (no rigid seams)
- Ear/tail fx bones: feather weights toward tips
- Belly fx bone: subtle jiggle weight on lower body
```

**Bước 6 — Shape Keys (7 required):**
```
blink:       mí mắt nhắm hoàn toàn
eyes_x:      mắt nhìn ngang (nhân đôi dùng cho left/right)
eyes_happy:  mắt cười vòng cung ^_^
mouth_open:  miệng há rộng (bump/panic)
mouth_ouch:  miệng méo đau >_<
squash:      người bẹp xuống (jump anticipation)
stretch:     người kéo dài (jump peak)
```

**Bước 7 — Export:**
```bash
# Blender MCP export command:
blender --background scene.blend --python export_glb.py -- \
  --output com.glb \
  --include-animations \
  --draco-compression

# Optimize với gltf-transform:
npx gltf-transform optimize com.glb com_opt.glb \
  --texture-compress ktx2 \
  --texture-size 512 \
  --meshopt-quantize \
  --simplify-error 0.001

# Validate:
npx gltf-validator com_opt.glb
# MUST: 0 errors, 0 warnings

# Check size:
ls -lh com_opt.glb  # MUST: < 500KB
```

### Sprint 5B-2: Animation Clips — 28 Clips @ 30fps (5–7 ngày)

#### Danh sách đầy đủ theo priority:

**P0 — Core locomotion (cần có trước ngày 1):**
| Clip | Frames | Loop | Notes |
|---|---|---|---|
| `idle` | 72f | ✅ | Thở nhẹ + bob, ear/tail spring sway |
| `idle_blink` | 12f | ❌ | Chớp mắt, trigger mỗi 3–5s |
| `walk` | 24f | ✅ | Waddle theo species |
| `run` | 18f | ✅ | Chạy nhanh hơn |
| `dash` | 12f | ❌ | Lao người |
| `jump_up` | 15f | ❌ | Nhảy lên |
| `jump_apex` | 12f | ✅ | Giữa không trung |
| `land` | 10f | ❌ | Chạm đất = squash |

**P1 — Combat (cần cho gameplay):**
| Clip | Frames | Loop | Notes |
|---|---|---|---|
| `punch_l` | 18f | ❌ | Đấm trái |
| `punch_r` | 18f | ❌ | Đấm phải |
| `charged_punch` | 30f | ❌ | Tụ lực → đấm |
| `headbutt` | 22f | ❌ | Húc đầu |
| `kick` | 20f | ❌ | Đá ngang |
| `dropkick` | 28f | ❌ | Bay đạp |
| `grab` | 18f | ❌ | Chụp lấy |
| `throw` | 25f | ❌ | Ném |
| `wake_up_ally` | 20f | ❌ | Lắc đồng đội |
| `bump_receive` | 20f | ❌ | Bị đẩy |
| `dizzy` | 60f | ✅ | Lảo đảo sao bay xung quanh |
| `ko_fall` | 35f | ❌ | Ngã ngất |
| `ko_sleep` | 60f | ✅ | Nằm ngủ |
| `get_up` | 25f | ❌ | Đứng dậy |
| `victory` | 90f | ✅ | Nhảy mừng |
| `defeat` | 60f | ✅ | Buồn |

**P2 — Emotes & Extra:**
| Clip | Frames | Loop | Notes |
|---|---|---|---|
| `emote_wave` | 48f | ✅ | Vẫy tay |
| `emote_dance` | 72f | ✅ | Nhảy múa |
| `emote_shrug` | 48f | ✅ | Nhún vai |
| `skill_activate` | 30f | ❌ | Kích hoạt kỹ năng |
| `carry_hold` | 24f | ✅ | Khiêng vật nặng |
| `slide` | 20f | ❌ | Trượt |
| `taunting` | 60f | ✅ | Khiêu khích |
| `item_pickup` | 15f | ❌ | Nhặt vật phẩm |

#### Animation guidelines:
```
- NO root motion — tất cả chuyển động trong local space
- Squash & stretch: idle ±5%, jump land -20%/+15%
- Anticipation frames: punch = 4f windup trước impact
- Follow-through: floppy ears/tail lag 3–6 frames sau body
- Species personality:
  com (ếch): high bounce, sudden stop, puff cheeks
  bep (vịt): waddle side-to-side always
  bo (corgi): butt wiggle during run
  hatde (capybara): zen slowness, minimal movement
```

### Sprint 5B-3: Shader & Material Upgrade (3–4 ngày)

#### UnifiedPlushieMaterial — thay thế cả PlushieFurMaterial + plushie3DBuilder material:

```ts
// smooth species (com, bu):
MeshPhysicalMaterial {
  roughness: 0.68,     // Hơi bóng như da ếch/da khủng long
  sheen: 0.22,         // Rất nhẹ, chỉ hint subsurface
  sheenRoughness: 0.92,
  emissiveIntensity: 0,
  // Subsurface scattering fake: wrap lighting 0.3
  // NO fur shells
  // Smooth clean silhouette
}

// feather species (bep):
MeshPhysicalMaterial {
  roughness: 0.76,
  sheen: 0.30,
  bumpMap: featherBumpTex, // subtle cross-hatch pattern
  bumpScale: 0.008,        // very subtle
  emissiveIntensity: 0,
  // NO fur shells
}

// fur species (bo, miu, mochi, bong, hatde):
MeshPhysicalMaterial {
  roughness: 0.90,
  sheen: 0.48,
  sheenRoughness: 0.84,
  emissiveIntensity: 0,
  // FurShells: 14 layers desktop, 8 mobile, 0 disabled
  // furLength: 0.014 (subtle — Party Animals level)
  // fur flow map từ texture
}
```

#### Lighting upgrade — 4-point studio:
```ts
// Key light: warm, left-front, creates depth
DirectionalLight('#fff5e0', 1.6).position(-2.5, 5, 3)
  → castShadow: true, mapSize: 1024

// Fill light: cool, right, reduces harsh shadows  
DirectionalLight('#c8e6ff', 0.55).position(3, 2, 1)

// Rim light: white, back, defines silhouette
DirectionalLight('#ffffff', 0.30).position(0, 4, -4)

// Ambient: very soft base, no direction
HemisphereLight('#fff5e0', '#334155', 0.80)

// HDRI (khi có):
// file: public/assets/bonkimals/env/studio_pastel.hdr
// intensity: 0.70, không dominant hơn key light
```

#### Post-processing stack:
```ts
EffectComposer:
  1. AgXToneMapping (exposure: 0.90)   — đúng màu không chói
  2. BloomPass (threshold: 0.85, strength: 0.18, radius: 0.4)  — bloom nhẹ trên highlight
  3. ContactShadows (scale theo height above ground)
  4. AOPass (strength: 0.3, radius: 0.4)  — ambient occlusion nhẹ
  5. AdaptiveDPR (target ≥ 55fps, range 0.7–2.0)
```

### Sprint 5B-4: Integration (2–3 ngày)

#### PlushieRigV2 — kết nối mesh thật với physics:
```ts
// Thay stub meshes bằng SkinnedMesh thật từ GLB
// Drive bones từ rig_poses (12 gameplay bones)
// Drive fx bones từ VerletSpringSolver (spring physics)
// Blend AnimationMixer ↔ physics theo muscle_strength:
//   muscle_strength = 1.0 → pure animation
//   muscle_strength = 0.0 → pure ragdoll (KO state)
//   muscle_strength = 0.3 → hit stagger blend

// Shape key driven:
animationMixer.addEventListener('loop', updateShapeKeys);
// blink: random 2.8–4.5s timer
// squash/stretch: driven by vy velocity
// mouth_open: driven by expression state
```

#### Eye look-at system:
```ts
// Ưu tiên: look at nearest enemy in range 3m
// Fallback: look at movement direction  
// Smooth: slerp 8°/frame max, return to neutral if no target
// Compatible với shape key eyes_x (horizontal gaze)
```

---

## Wave 5 Gates (Tiêu Chí Hoàn Thành)

### Gate 5A (sau Sprint 5A):
- [x] HTML Preview: smooth-skin species ZERO fur shells
- [x] HTML Preview: màu swatch đổi TẤT CẢ parts đồng bộ
- [x] HTML Preview: lighting không còn chói (emissive = 0)
- [x] TypeScript: `npm run typecheck` pass 0 errors
- [x] `skinType` field tồn tại trong `PlushieDef`

### Gate 5B (sau Sprint 5B):
- [x] `npx gltf-validator public/assets/bonkimals/models/*.glb` → 0 errors (`validate_bonkimals_assets.mjs` 35/35 GLBs pass)
- [x] 8 GLB files: mỗi file < 500KB, có bones (28), có skin weights, có ≥16 animation clips (52 clips embedded + 43 `.bin`)
- [x] `PlushieRigV2.ts`: không còn SHARED_STUB_MESH cho body parts chính
- [ ] Chrome DevTools trace: ≥55fps avg / ≥45fps p1 tại 1080p với 8 nhân vật
- [ ] ≤150 draw calls với 8 nhân vật + map + VFX
- [ ] Party Animals rubric: ≥36/40 (90%) theo bảng mục 5 trong master plan

---

## Cleanup Checklist (Wave 8)

### Files cần xóa sau khi Wave 5B hoàn thành:

```bash
# Dead Three.js files:
src/features/bonkimals/three/PlushieMaterial.ts     # BROKEN - extends THREE.Material sai

# Dev-only files không ship production:
public/bonkimals-preview.html                        # Chỉ dùng dev

# Oversized assets cần reprocess:
public/assets/models/beasts/moss-slug.glb            # 32MB! → scale down hoặc LOD
public/assets/models/beasts/static-finch.glb         # 33MB! → scale down hoặc LOD
public/assets/models/beasts/gaia-titan.glb           # 29MB! → scale down hoặc LOD
```

### Assets cần optimize:
```bash
# Hiện tại: bonkimals models ~484–500KB/con với ZERO bones
# Mục tiêu: <500KB/con với bones + animations + KTX2 textures

# Script batch optimize sau khi remake:
for f in public/assets/bonkimals/models/*.glb; do
  npx gltf-transform optimize $f ${f%.glb}_opt.glb \
    --texture-compress ktx2 --texture-size 512 --meshopt-quantize
  npx gltf-validator ${f%.glb}_opt.glb
done
```

### Supabase cleanup (Wave 8):
- [ ] Bật RLS trên 59 bảng public schema
- [ ] Thêm 6 missing FK indexes (agentflow_run_steps.agent_id, ai_hub_activity_events.actor_user_identity_id, ...)
- [ ] Xóa 6 duplicate indexes
- [ ] Migration 0012: DROP TABLE IF EXISTS retired game tables

---

## Resources & References

### Open Source GLB References (tải về học kỹ thuật):
| Source | URL | Học gì |
|---|---|---|
| Quaternius | quaternius.com/packs | Bone structure, weight painting |
| Kenney.nl | kenney.nl/assets | Low-poly rigging style |
| Three.js examples | github.com/mrdoob/three.js/tree/dev/examples | EffectComposer, SkinnedMesh setup |
| ReadyPlayerMe | github.com/readyplayerme | Avatar bone naming convention |

### Tool Commands Quick Reference:
```bash
# Blender headless export:
blender --background scene.blend --python export_glb.py

# gltf-transform — full optimize pipeline:
npx gltf-transform optimize input.glb output.glb \
  --texture-compress ktx2 --texture-size 512 \
  --meshopt-quantize --simplify-error 0.001

# gltf-transform — check info:
npx gltf-transform inspect input.glb

# Validate:
npx gltf-validator input.glb --report-out report.json

# Chrome DevTools performance trace (via chrome-devtools plugin):
# Mở game → DevTools → Performance → Record 10s → Analyze
```

### Party Animals Feature Parity Rubric (40 điểm):
| Hạng mục | Điểm tối đa | Điều kiện đạt |
|---|---|---|
| Mesh quality (tris, UV, LOD) | 5 | 3.5k–5.5k tris, UV proper, LOD1 ≤1.5k |
| Fur/skin per-species | 5 | Ếch/vịt/khủng long = smooth, còn lại = fur |
| Lighting & shadow | 5 | 3-point studio, contact shadow, HDRI |
| Animation (28 clips) | 8 | ≥20 clips P0+P1 fully working |
| Shape keys (7) | 4 | Tất cả 7 keys hoạt động, blended in gameplay |
| Ragdoll physics blend | 5 | muscle_strength blend smooth, no clipping |
| Post FX | 3 | AgX + Bloom nhẹ + AO |
| Color customization | 2 | TẤT CẢ parts đổi màu đồng bộ |
| Performance | 3 | ≥55fps avg / ≤150 draw calls |
| **TOTAL** | **40** | **≥36 = Pass (90%)** |
