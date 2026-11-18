# Bonkimals — Character Visual Bible

> **Version:** 1.0  
> **Status:** Authoritative — Source of truth for 3D modelling, rigging, texturing, and animation.  
> **Audience:** 3D artists, riggers, technical animators, frontend engineers integrating GLB assets.

---

## 1. Overview

Bonkimals features **8 original plushie characters** designed in a **chibi party-animal** style — cute, squishy, expressive, and immediately readable at gameplay camera distances. The aesthetic draws inspiration from *Party Animals* but is entirely original: soft-toy construction seams, oversized heads, and vibrant limited palettes.

| Attribute | Target |
|---|---|
| Character count | 8 |
| Style | Chibi plushie (soft toy aesthetic) |
| Head-to-body ratio | 1 : 1.2 (head is roughly same height as body) |
| Polygon budget (LOD0) | **3,500 – 5,500 triangles** per character |
| Animation rig | 12 gameplay bones + 16 FX spring bones |
| Facial expression system | 7 shape keys (blend shapes) |
| Animation clips | 28 clips @ 30 fps |
| GLB file budget | < 400 KB per character |
| Texture resolution | 512 × 512 px (base color + normal), KTX2 |

The characters are intentionally **non-violent in silhouette** — round bodies, stubby limbs, wide eyes — contrasted with slapstick ragdoll gameplay physics. Every character must read clearly as a soft stuffed animal, not a stylized animal.

---

## 2. Art Direction Principles

### 2.1 Global Style Rules

- **Chibi proportions:** Head height ≈ body height. The belly is wide and round, like a stuffed animal full of fluff.
- **Rounded forms everywhere:** No sharp corners. Every edge gets a bevel of at least 2–3 edge loops. Minimal hard-surface geometry.
- **Big eyes, tiny muzzle:** Eyes occupy the lower-centre of the face, spaced slightly wider than realistic. The muzzle protrudes minimally (≤ 15% of head radius for fur species, 0% for smooth species).
- **Plushie construction tells:** Visible seam topology on fur characters. Joints at shoulders and hips imply stuffed-limb attachment points. Paw pads are distinct lighter patches.
- **No overworked details at game camera distance:** Facial detail lives in the 512 × 512 texture, not in geometry. Keep normal maps subtle — only stitch grooves and fabric grain.

### 2.2 Skin Systems

Three mutually exclusive skin types determine material pipeline and shader parameters:

#### `fur` — Plush Fabric
Used by: **bo, miu, mochi, bong (xù), hatde**

| Material Param | Value |
|---|---|
| `roughness` | 0.82 – 0.88 |
| `metalness` | 0.00 |
| `sheenColor` | base hue lightened +20% L |
| `sheenRoughness` | 0.55 |
| `clearcoat` | 0.00 |
| Normal map | Fabric weave grain tile (subtle, ×4 UV repeat) |
| Shell technique | Fur shell shader (3–5 layers, 0.04 shell height) |

Fur characters must show **visible stitching** at seams: head-body join, shoulder caps, inner ear seam. Stitch texture is baked into the normal map, not geometry.

#### `smooth` — Amphibian / Reptile Skin
Used by: **com (ếch / frog), bu (khủng long / dino)**

| Material Param | Value |
|---|---|
| `roughness` | 0.28 – 0.38 |
| `metalness` | 0.00 |
| `sheenColor` | (none) |
| `clearcoat` | 0.35 – 0.45 |
| `clearcoatRoughness` | 0.18 |
| Normal map | Skin micro-bump (very subtle, ×2 UV repeat) |
| Shell technique | **None** — no fur shell layers |

Smooth species must have a **distinct belly patch** (lighter tint, specified per character) that transitions via a soft gradient in the base-color texture. Clearcoat creates plausible amphibian/reptile sheen without looking plastic.

#### `feather` — Soft Plumage
Used by: **bep (vịt / duck)**

| Material Param | Value |
|---|---|
| `roughness` | 0.60 – 0.68 |
| `metalness` | 0.00 |
| `sheenColor` | warm white (#FFFFF0) |
| `sheenRoughness` | 0.35 |
| `clearcoat` | 0.08 |
| Normal map | Soft feather barbule pattern |
| Shell technique | Very light shell (1–2 layers, 0.02 height) |

Feathers are softer and less directional than fur. The sheen mimics the satin-like quality of real down.

### 2.3 Color System

Every character palette has exactly **four named colors**:

| Token | Role | Notes |
|---|---|---|
| `baseColor` | Primary body, arms, legs, top-of-head, back | The "character color" |
| `accentColor` | Ear tips, tail stripes, back accessories, outer eye ring | Darker or contrasting secondary |
| `bellyColor` | Belly, chest, inner paw pads, inner ears | Always lighter than baseColor |
| `eyeColor` | Iris and pupil combined | Near-black; range #0A0A12 – #1A0A1A |

The `eyeColor` is **always fixed** (never customized by players). Eye whites are `#FFFEF8`.

### 2.4 Lighting Target

All character previews and in-game rendering are calibrated against:

```json
{
  "toneMappingExposure": 0.92,
  "environmentIntensity": 0.70,
  "hemisphereLight": { "skyColor": "#B0C4DE", "groundColor": "#6B5B45", "intensity": 0.82 },
  "directionalLight": { "color": "#FFF5E6", "intensity": 1.1, "position": [4, 8, 5] }
}
```

Smooth species (`com`, `bu`) use **environmentIntensity 0.62** (reduced by 0.08) so their clearcoat highlights read clearly rather than washing out in ambient.

---

## 3. Per-Character Specifications

### 3.1 Summary Table

| ID | Display Name | Species | skinType | baseColor | accentColor | bellyColor | Special Features |
|---|---|---|---|---|---|---|---|
| `bo` | Bơ | Corgi | `fur` | `#E59A4C` | `#D4A574` | `#FFF8EE` | Tri-color chest patch, floppy ears |
| `miu` | Miu | Calico Cat | `fur` | `#F7E3CE` | `#FF922B` | `#FFF8EE` | Calico fur patches, whiskers, curled tail |
| `mochi` | Mochi | White Rabbit | `fur` | `#FFFDFB` | `#FFB3D9` | `#FFE8F2` | Long upright ears, buck tooth |
| `bep` | Bếp | Yellow Duck | `feather` | `#FFD43B` | `#E67700` | `#FFF8EE` | Orange beak, wing-arms, crown tuft |
| `com` | Cốm | Green Frog | `smooth` | `#51CF66` | `#2B8A3E` | `#D8F5A2` | Wide flat head, protruding eye domes |
| `bong` | Xù | Red Panda | `fur` | `#E06D4C` | `#5C1A1B` | `#FFF8EE` | Striped bushy tail, eye mask, chest tufts |
| `hatde` | Hạt Dẻ | Capybara | `fur` | `#B8956A` | `#7A5B3E` | *(none)* | Box snout, tiny rounded ears, orange forehead patch |
| `bu` | Bự | Blue Dino | `smooth` | `#68B5FA` | `#228BE6` | `#D0EBFF` | Dorsal spine row, stumpy tail, no fur shell |

---

### 3.2 Detailed Character Blocks

---

#### 🐕 BO — Bơ (Corgi)

```
ID:       bo
Species:  Pembroke Welsh Corgi
VN Name:  Bơ (Butter)
GLB:      public/models/bo.glb   <400 KB
skinType: fur
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.86 |
| `sheenColor` | `#EDB87A` |
| `sheenRoughness` | 0.55 |
| `clearcoat` | 0.00 |

**Body Proportions**

| Part | Scale (relative to head height = 1.0) |
|---|---|
| Head diameter | 1.00 |
| Body height | 0.95 |
| Body width (belly) | 0.82 |
| Upper arm length | 0.38 |
| Forearm length | 0.32 |
| Thigh length | 0.40 |
| Shin length | 0.32 |
| Ear height (floppy, drooped) | 0.30 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 55% down from head top, 28% from centre outward |
| Eye scale | 0.22 × head width (oval, wide) |
| Eye shape | Round with mild inner corner notch |
| Nose | Small soft triangle, `#A0552A`, slightly protruding |
| Mouth | Subtle W-curve, closed resting expression |
| Cheek blush | Subtle warm peach ellipse, 60% opacity |

**Special Features**

- **Floppy ears:** Ear mesh droops forward and down. Ear bones: `ear_l_01` (root) → `ear_l_02` (tip); ear tip touches jaw level. Ear inner face uses `bellyColor` (`#FFF8EE`).
- **Tri-color chest:** A heart-shaped lighter patch (`bellyColor`) on the chest, plus two darker brown `accentColor` patches on the back flanks — baked into base-color texture.
- **Corgi stumps:** Legs are notably stubby (shin = 0.32). Paw pads are `bellyColor`.
- **No tail geometry** — Corgi is tail-less. `tail_01` bone may exist for rig completeness but animates flat.

**Gameplay Passive:** Bơ's low centre of gravity makes him **harder to knock off ledges** — incoming horizontal impulse is reduced by 12%.

**Color Customization**

| Part | Customizable? |
|---|---|
| Body, arms, legs | ✅ Yes — baseColor hue |
| Ear outer face | ✅ Yes — baseColor hue |
| Chest + inner ear | ✅ Yes — bellyColor derived |
| Accent flanks | ✅ Yes — accentColor derived |
| Eyes, nose, mouth | ❌ Fixed |
| Paw pads | ❌ Fixed (`bellyColor` tint, stays pale) |

---

#### 🐱 MIU — Miu (Calico Cat)

```
ID:       miu
Species:  Calico Domestic Cat
VN Name:  Miu
GLB:      public/models/miu.glb   <400 KB
skinType: fur
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.84 |
| `sheenColor` | `#FAF0E6` |
| `sheenRoughness` | 0.52 |
| `clearcoat` | 0.00 |

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Body height | 0.90 |
| Body width (belly) | 0.76 |
| Upper arm | 0.36 |
| Forearm | 0.28 |
| Thigh | 0.38 |
| Shin | 0.30 |
| Ear height (pointed, upright) | 0.26 |
| Tail length (curled) | 0.80 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 56% down, 30% outward |
| Eye scale | 0.24 × head width (large oval) |
| Nose | Tiny pink triangle `#E8A0A0` |
| Whiskers | 3 per side, baked into texture + optional geo planes |
| Mouth | Soft "W" with slight upward curl (content expression) |

**Special Features**

- **Calico patches:** 2–3 irregular orange (`#FF922B`) and dark brown (`#5C3A1E`) patches on body and face — baked into base-color texture as UV islands. Patches are fixed (not customizable).
- **Pointed ears:** Upright, with pink inner ear (`#F4C2C2`). `ear_l_01` at base, `ear_l_02` at tip for spring animation.
- **Curled tail:** Tail curls inward and upward. Requires `tail_01..06` bones with strong spring coefficients. Tail base is `baseColor`, tip is `accentColor`.
- **Whisker geo:** 6 hair-plane polygons (3 per side), 2 tris each, UV-mapped to white texture.

**Gameplay Passive:** Miu's reflexes let her **always land on her feet** — she recovers from tumbles 25% faster (reduced KO duration).

**Color Customization**

| Part | Customizable? |
|---|---|
| Base body coat | ✅ Yes |
| Tail | ✅ Yes |
| Calico patches | ❌ Fixed (identity marking) |
| Ear inner pink | ❌ Fixed |
| Whiskers | ❌ Fixed (white) |
| Eyes, nose | ❌ Fixed |

---

#### 🐰 MOCHI — Mochi (White Rabbit)

```
ID:       mochi
Species:  Domestic Rabbit
VN Name:  Mochi
GLB:      public/models/mochi.glb   <400 KB
skinType: fur
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.88 |
| `sheenColor` | `#FFE8F2` |
| `sheenRoughness` | 0.58 |
| `clearcoat` | 0.00 |

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Body height | 0.88 |
| Body width (belly) | 0.78 |
| Upper arm | 0.35 |
| Forearm | 0.26 |
| Thigh | 0.42 |
| Shin | 0.34 |
| Ear height (long, upright) | 0.72 |
| Ear width | 0.14 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 54% down, 26% outward |
| Eye scale | 0.22 × head width (round) |
| Eye color | Deep rose `#8B1A4A` (Mochi has reddish eyes, albino trait) |
| Nose | Tiny pink oval `#FFB3D9` |
| Mouth | Buck tooth visible — one centre tooth, `#FFF8EE`, small square |

**Special Features**

- **Long upright ears:** Ears are the character's dominant silhouette feature. Each ear has its own `ear_l_01` (root) → `ear_l_02` (mid) → `ear_l_02` bones re-used at tip for a 3-segment spring. Inner ear face uses `accentColor` (`#FFB3D9`).
- **Buck tooth:** Small central incisor visible in resting expression (geo plane or slight extrusion from mouth area in texture).
- **Cotton tail:** Very short round tail (1 sphere), white `bellyColor`. `tail_01` bone only.
- **Large hind legs:** `thigh_l/r` and `shin_l/r` are proportionally larger than other characters — Mochi has powerful jump stats.

**Gameplay Passive:** Mochi has **greatest jump height** of all characters — vertical launch impulse boosted by 18%.

**Color Customization**

| Part | Customizable? |
|---|---|
| Body, arms, legs | ✅ Yes |
| Ear outer | ✅ Yes |
| Inner ear | ✅ Yes — accentColor derived |
| Cotton tail | ✅ Yes — bellyColor |
| Buck tooth | ❌ Fixed (white) |
| Eyes, nose | ❌ Fixed |

---

#### 🦆 BEP — Bếp (Yellow Duck)

```
ID:       bep
Species:  Domestic Duck
VN Name:  Bếp (Kitchen / Cooking)
GLB:      public/models/bep.glb   <400 KB
skinType: feather
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.64 |
| `sheenColor` | `#FFFFF0` |
| `sheenRoughness` | 0.35 |
| `clearcoat` | 0.08 |
| `clearcoatRoughness` | 0.40 |

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Body height | 0.92 |
| Body width (belly) | 0.86 |
| Wing-arm span | 0.55 (wider, flatter than fur arm) |
| Thigh | 0.32 |
| Shin (webbed foot) | 0.28 |
| Crown tuft height | 0.18 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 50% down, 32% outward |
| Eye scale | 0.20 × head width (small, round, alert) |
| Beak | Orange `#E67700` wide oval, flat, protruding 0.15 of head radius |
| Mouth | Beak lower mandible, slight open gap in expression |

**Special Features**

- **Wing-arms:** Arms are short wings, not paw-arms. No forearm geometry; instead a single flat wing mesh skinned to `upper_arm_l/r`. Wing tip edges have slight fringe (2–3 feather plane tris).
- **Orange beak:** Distinct flat oval beak, separate mesh, `accentColor` (`#E67700`). Upper + lower mandible split along centre seam. Never recolored on customization.
- **Crown tufts:** 2–3 small feather extrusions on top of head. Skinned to `head` bone, slight spring jiggle via `spine_fx_01`.
- **Webbed feet:** Shin mesh widens into a flat webbed foot shape. Orange `accentColor`.
- **No tail geometry:** Stubby tail tuft baked into texture only.

**Gameplay Passive:** Bếp's wings let her **glide briefly** after jumping — slow fall rate by 30% for 0.6s after jump peak.

**Color Customization**

| Part | Customizable? |
|---|---|
| Feather body | ✅ Yes |
| Wing-arm outer | ✅ Yes |
| Crown tufts | ✅ Yes |
| Belly patch | ✅ Yes — bellyColor |
| Beak | ❌ Fixed (orange identity) |
| Webbed feet | ❌ Fixed (orange) |
| Eyes | ❌ Fixed |

---

#### 🐸 COM — Cốm (Green Frog)

```
ID:       com
Species:  Tropical Tree Frog
VN Name:  Cốm (Green Rice Grain)
GLB:      public/models/com.glb   <400 KB
skinType: smooth
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.32 |
| `clearcoat` | 0.42 |
| `clearcoatRoughness` | 0.16 |
| `sheenColor` | *(none)* |
| `environmentIntensity` | 0.62 (reduced for clearcoat) |

> ⚠️ **NO fur shell layers** for this character. Smooth clearcoat only.

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Head width (wider) | 1.18 × head height (flattened top) |
| Body height | 0.80 |
| Body width (belly) | 0.88 |
| Upper arm | 0.32 |
| Forearm | 0.26 |
| Thigh | 0.38 |
| Shin | 0.32 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 42% down from top, 38% outward (high and wide — frog eye placement) |
| Eye scale | 0.26 × head width (large, domed) |
| Eye dome | Eyes protrude as small hemisphere domes above head plane |
| Nose | Tiny paired nostril dots, no protrusion |
| Mouth | Wide, nearly full-width grin, slightly upturned at corners |

**Special Features**

- **Wide flat head:** Head is wider than tall. Profile[6–11] uses expanded x-radius values in body SDF. Front face is relatively flat.
- **Protruding eye domes:** Eyes sit on top of the head, not embedded in the face. Use separate sphere meshes for eye dome geometry.
- **Belly patch:** Large light-green `bellyColor` (`#D8F5A2`) ellipse covering most of the front face and chest. Smooth gradient transition — baked into texture.
- **Iridescent skin highlight:** Subtle radial gradient highlight near top of head in texture (white → transparent, 12% opacity) to suggest smooth skin sheen.
- **Paw pads:** Belly-colored (`#D8F5A2`) rounded squares at fingertips — smooth skin, no fur.
- **No tail.**

**Gameplay Passive:** Cốm can **stick to walls** briefly — wall-cling duration is 0.8s longer than other characters.

**Color Customization**

| Part | Customizable? |
|---|---|
| Body, arms, legs | ✅ Yes |
| Belly patch | ✅ Yes — bellyColor derived |
| Eye domes (outer) | ✅ Yes — accent derived |
| Nostril dots | ❌ Fixed (dark) |
| Eye iris/pupil | ❌ Fixed |
| Paw pad dots | ❌ Fixed (pale) |

---

#### 🦝 BONG — Xù (Red Panda)

```
ID:       bong
Species:  Red Panda (Firefox)
VN Name:  Xù (Fluffy)
GLB:      public/models/bong.glb   <400 KB
skinType: fur
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.84 |
| `sheenColor` | `#EAA080` |
| `sheenRoughness` | 0.56 |
| `clearcoat` | 0.00 |

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Body height | 0.95 |
| Body width (belly) | 0.80 |
| Upper arm | 0.36 |
| Forearm | 0.30 |
| Thigh | 0.40 |
| Shin | 0.32 |
| Ear height (rounded, tufted) | 0.22 |
| Tail length (bushy, ringed) | 1.10 |
| Tail width (base) | 0.20 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 55% down, 29% outward |
| Eye scale | 0.23 × head width |
| Eye mask | Dark `accentColor` (`#5C1A1B`) teardrop mask patches around eyes — baked into texture |
| Nose | Small round dark-brown oval |
| Mouth | Slight downward-then-up curve (curious expression) |

**Special Features**

- **Eye mask:** Distinctive dark raccoon-like teardrop mask in `accentColor`. Never recolored — it is an identity marking.
- **Striped bushy tail:** The tail is the longest in the roster. 5–6 alternating color rings: `baseColor` / `accentColor`. Requires all 6 `tail_01..06` bones with high spring inertia.
- **Chest tufts:** A V-shaped lighter tuft (`bellyColor`) on the chest, slightly raised texture detail.
- **Rounded ear tips:** Small rounded ears with inner tuft. `ear_l_01` → `ear_l_02`.
- **Paw pads:** `accentColor` dark pads.

**Gameplay Passive:** Xù's bushy tail acts as a **spin shield** — the first hit from the rear each respawn cycle is absorbed.

**Color Customization**

| Part | Customizable? |
|---|---|
| Body, arms | ✅ Yes |
| Tail base rings (odd) | ✅ Yes — baseColor |
| Tail alternate rings (even) | ✅ Yes — accentColor |
| Chest tuft | ✅ Yes — bellyColor |
| Eye mask | ❌ Fixed (identity) |
| Nose, mouth | ❌ Fixed |
| Eyes | ❌ Fixed |

---

#### 🦫 HATDE — Hạt Dẻ (Capybara)

```
ID:       hatde
Species:  Capybara
VN Name:  Hạt Dẻ (Chestnut)
GLB:      public/models/hatde.glb   <400 KB
skinType: fur
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.86 |
| `sheenColor` | `#C8A880` |
| `sheenRoughness` | 0.60 |
| `clearcoat` | 0.00 |

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Head shape | Slightly rectangular — taller than wide by 1.05× |
| Body height | 1.00 (tallest body in roster) |
| Body width (belly) | 0.84 |
| Snout depth (box) | 0.22 of head radius |
| Ear height (tiny, round) | 0.14 |
| Upper arm | 0.40 |
| Forearm | 0.32 |
| Thigh | 0.44 |
| Shin | 0.36 |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 50% down, 28% outward |
| Eye scale | 0.19 × head width (smaller, rounder) |
| Box snout | Rectangular snout geometry, flat front face |
| Nose | Wide flat dark-brown rectangle across snout tip |
| Mouth | Flat horizontal line, deadpan expression |

**Special Features**

- **Box snout:** The most distinctive feature. A rectangular protrusion from the lower face. Keep it blocky and chunky — do NOT round it into a muzzle.
- **Tiny ears:** Ears are very small rounded bumps on top of the head. `ear_l_01` only (no secondary bone).
- **Orange forehead patch:** A warm orange-brown ellipse (`#D4820A`) on the top-front of the head. Identity marking, baked into texture, not recolored.
- **No belly color:** `hatde` has no distinct belly patch — full uniform body color. No separate belly mesh material.
- **Heavy build:** Largest body volume. Heaviest mass in physics simulation.
- **Short tail:** Tiny stub tail, `tail_01` only.

**Gameplay Passive:** Hạt Dẻ's mass makes him **crush opponents on landing** — landing near an enemy deals knockback proportional to fall height.

**Color Customization**

| Part | Customizable? |
|---|---|
| Full body | ✅ Yes — uniform, no belly separation |
| Arms, legs | ✅ Yes |
| Accent (back/sides) | ✅ Yes — accentColor |
| Forehead orange patch | ❌ Fixed (identity) |
| Snout / nose | ❌ Fixed |
| Eyes | ❌ Fixed |

---

#### 🦕 BU — Bự (Blue Dino)

```
ID:       bu
Species:  Sauropod-inspired Plushie Dinosaur
VN Name:  Bự (Big / Chunky)
GLB:      public/models/bu.glb   <400 KB
skinType: smooth
```

**Material Parameters**

| Param | Value |
|---|---|
| `roughness` | 0.35 |
| `clearcoat` | 0.40 |
| `clearcoatRoughness` | 0.20 |
| `sheenColor` | *(none)* |
| `environmentIntensity` | 0.62 (reduced for clearcoat) |

> ⚠️ **NO fur shell layers** for this character. Smooth clearcoat only.

**Body Proportions**

| Part | Scale |
|---|---|
| Head diameter | 1.00 |
| Head width (wider dino) | 1.06 × head height |
| Body height | 1.05 (tall, wide-shouldered) |
| Body width (belly) | 0.90 |
| Upper arm | 0.44 |
| Forearm | 0.36 |
| Thigh | 0.46 |
| Shin | 0.38 |
| Tail length (stumpy) | 0.40 |
| Dorsal spike row | 4 spikes, tallest at mid-back (0.18 head height) |

**Face**

| Feature | Spec |
|---|---|
| Eye position | 52% down, 30% outward |
| Eye scale | 0.21 × head width |
| Nose | Tiny paired nostrils, slightly upturned snout |
| Mouth | Broad, slight upward curve at corners (dopey friendly expression) |

**Special Features**

- **Dorsal spine row:** 4 triangular spikes along the spine, tallest at mid-back. Geometry extrusions, not texture. Spikes are `accentColor` (`#228BE6` → darker). Spikes skinned to `chest` and `spine` bones.
- **Stumpy tail:** Short, wide at base, tapering quickly. `tail_01..03` bones only.
- **Wide chest:** Broader shoulder silhouette than other characters. `chest` bone influences a wider mesh.
- **Belly patch:** Light blue `bellyColor` (`#D0EBFF`) large chest/belly ellipse. Smooth gradient in texture.
- **Smooth skin highlight:** Same iridescent top-of-head highlight as `com` — white radial gradient at 12% opacity.
- **Paw pads:** `bellyColor` lighter ovals.

**Gameplay Passive:** Bự's size and mass make his **charge attack deal 20% more knockback** — but his turn speed is 15% slower.

**Color Customization**

| Part | Customizable? |
|---|---|
| Body, arms, legs | ✅ Yes |
| Belly patch | ✅ Yes — bellyColor derived |
| Dorsal spikes | ✅ Yes — accentColor |
| Tail | ✅ Yes |
| Paw pads | ❌ Fixed (pale) |
| Eyes, nostrils, mouth | ❌ Fixed |

---

## 4. Bone Rig Specification

All 8 characters share an **identical rig hierarchy** to allow animation clip sharing between characters. Per-character body shape variation is handled via mesh morphing, not skeleton differences.

### 4.1 Gameplay Bones (12)

These bones are driven by the physics simulation and animation system. All must be named exactly as listed.

```
pelvis
└─ spine
   └─ chest
      └─ head
      └─ upper_arm_l
         └─ forearm_l
      └─ upper_arm_r
         └─ forearm_r
   └─ thigh_l
      └─ shin_l
   └─ thigh_r
      └─ shin_r
```

| Bone | Description |
|---|---|
| `pelvis` | Root of skeleton, physics anchor |
| `spine` | Lower-to-mid torso, squash/stretch target |
| `chest` | Upper torso, shoulder girdle |
| `head` | Head rotation, expression sync |
| `upper_arm_l` | Left upper arm |
| `forearm_l` | Left forearm (omit for `bep` — wing bone instead) |
| `upper_arm_r` | Right upper arm |
| `forearm_r` | Right forearm (omit for `bep`) |
| `thigh_l` | Left upper leg |
| `shin_l` | Left lower leg + foot |
| `thigh_r` | Right upper leg |
| `shin_r` | Right lower leg + foot |

### 4.2 FX Spring Bones (16)

These bones are driven by spring/inertia simulation for secondary motion (ears, tail, spine jiggle). They are **not** weighted in the physics ragdoll — they layer on top of the gameplay bones.

```
ear_l_01  →  ear_l_02        (left ear, root → tip)
ear_r_01  →  ear_r_02        (right ear, root → tip)
tail_01   →  tail_02  →  tail_03  →  tail_04  →  tail_05  →  tail_06
spine_fx_01  →  spine_fx_02  →  spine_fx_03  →  spine_fx_04
```

| Bone | Species Notes |
|---|---|
| `ear_l_01`, `ear_l_02` | All species. For `com`/`bu` (no ears), bind to vestigial head position. |
| `ear_r_01`, `ear_r_02` | Same as above, mirrored. |
| `tail_01..06` | `bong` uses all 6 (bushy ring tail). `mochi`, `bep`, `hatde`, `bu` use 1–3. `bo`, `com` use 1 (vestigial). |
| `spine_fx_01..04` | Spine bounce spring for body squash. `spine_fx_01` ← `chest`, flowing outward. Used for crown tufts on `bep`. |

### 4.3 Spring Coefficients (Runtime)

```json
{
  "ear_spring": {
    "stiffness": 180,
    "damping": 12,
    "angularLimit": 35
  },
  "tail_spring": {
    "stiffness": 120,
    "damping": 8,
    "angularLimit": 45,
    "bong_stiffness": 90
  },
  "spine_fx_spring": {
    "stiffness": 220,
    "damping": 18,
    "angularLimit": 20
  }
}
```

---

## 5. Shape Keys (Blend Shapes — 7 Required)

All 7 shape keys must be present on every character mesh (even if the effect is subtle for some species). They are driven by the animation system and runtime expression controller.

| Key Name | Range | Driver | Purpose |
|---|---|---|---|
| `blink` | `0.0 – 1.0` | Animation + auto-blink timer | Closes eyelids. At 1.0 eyes fully shut. |
| `eyes_x` | `-1.0 – +1.0` | Gaze tracking / idle wander | Shifts irises left (−1) or right (+1). |
| `eyes_happy` | `0.0 – 1.0` | Emotion state | Squints top eyelid downward — the classic happy face. Layered with `blink`. |
| `mouth_open` | `0.0 – 1.0` | Animation | Opens mouth for `jump_rise`, `surprised`, `emote_laugh`. |
| `mouth_ouch` | `0.0 – 1.0` | Animation | Ouch grimace on `get_hit`. Incompatible with `mouth_open` simultaneously. |
| `squash` | `0.0 – 1.0` | Physics / Animation | Compresses body vertically on `land`. Should widen belly visually. |
| `stretch` | `0.0 – 1.0` | Physics / Animation | Elongates body vertically on `jump_rise` peak. |

> **Note:** `squash` and `stretch` should not be active simultaneously. The runtime clamps: `squash + stretch ≤ 1.0`.

### 5.1 Species-Specific Shape Key Notes

| ID | Notes |
|---|---|
| `bo` | `eyes_happy` closes bottom of oval eye slightly (droopy happy eyes). |
| `miu` | `blink` uses an angled eyelid (cat-eye shape). `mouth_open` shows tongue tip. |
| `mochi` | `mouth_open` reveals full buck tooth. `blink` has slow close (sleepy rabbit). |
| `bep` | Eyes are small — `blink` and `eyes_x` have minimal visible range. `mouth_open` widens beak gap. |
| `com` | Eyes dome protrudes — `blink` only partially closes (frog blink). `eyes_x` rotates domes slightly. |
| `bong` | `eyes_happy` creates a distinctive mask-squint look. |
| `hatde` | Mouth is flat — `mouth_open` drops lower jaw straight down (box-mouthed). |
| `bu` | `squash` and `stretch` have higher amplitude due to large body. |

---

## 6. Animation Clip List (28 Clips @ 30 fps)

All clips are stored within a single GLB per character. Clip names must match exactly — the runtime loads them by string key.

| # | Clip Name | Type | Approx Duration | Loop? | Notes |
|---|---|---|---|---|---|
| 1 | `idle` | Locomotion | 2.0 s | ✅ Loop | Gentle breathing bob, occasional ear twitch, auto-blink |
| 2 | `walk` | Locomotion | 0.8 s | ✅ Loop | Standard bipedal walk, arm swing |
| 3 | `run` | Locomotion | 0.5 s | ✅ Loop | Faster cycle, body lean forward, ear trail |
| 4 | `jump_rise` | Locomotion | 0.4 s | ❌ | Rising arc, `stretch` key → 0.6, `mouth_open` → 0.4 |
| 5 | `jump_fall` | Locomotion | 0.4 s | ❌ | Falling, arms out, `stretch` eases off |
| 6 | `land` | Locomotion | 0.3 s | ❌ | Impact, `squash` → 0.8, bounce recovery |
| 7 | `attack_punch` | Combat | 0.5 s | ❌ | Left-arm jab, `mouth_open` → 0.3 |
| 8 | `attack_kick` | Combat | 0.6 s | ❌ | Right-leg kick, body pivot |
| 9 | `attack_headbutt` | Combat | 0.5 s | ❌ | Head lunge forward, `stretch` on neck |
| 10 | `dizzy` | State | 1.6 s | ✅ Loop | Stumble wobble, eyes spiraling (via `eyes_x` oscillation) |
| 11 | `ko` | State | 1.0 s | ❌ | Full ragdoll collapse, `squash` on impact |
| 12 | `emote_wave` | Emote | 1.5 s | ❌ | Right arm waves, `eyes_happy` → 1.0 |
| 13 | `emote_dance` | Emote | 2.0 s | ✅ Loop | Hip sway dance, character-specific style |
| 14 | `emote_laugh` | Emote | 1.8 s | ❌ | Body shake, `mouth_open` → 0.8, `eyes_happy` |
| 15 | `emote_sad` | Emote | 2.0 s | ✅ Loop | Head droop, slow sway, subdued colors (shader trigger) |
| 16 | `grab_start` | Interaction | 0.3 s | ❌ | Arms reach forward |
| 17 | `grab_hold` | Interaction | 1.0 s | ✅ Loop | Squeezing grip pose |
| 18 | `grab_throw` | Interaction | 0.5 s | ❌ | Full-body throw wind-up and release |
| 19 | `grab_struggle` | Interaction | 0.6 s | ✅ Loop | Wiggling to escape grab |
| 20 | `get_hit` | Reaction | 0.4 s | ❌ | Recoil, `mouth_ouch` → 1.0, head snap back |
| 21 | `get_dizzy` | Reaction | 0.6 s | ❌ | Transition into `dizzy` state |
| 22 | `respawn` | State | 0.8 s | ❌ | Pop-in with scale pulse, `eyes_happy` |
| 23 | `crouch` | Locomotion | 0.3 s | ❌ | Lower body crouch, `squash` → 0.4 |
| 24 | `slide` | Locomotion | 0.6 s | ✅ Loop | Ground slide pose, feet forward |
| 25 | `wall_cling` | Locomotion | 0.5 s | ✅ Loop | Arms and feet splayed against wall |
| 26 | `charge_up` | Combat | 0.8 s | ✅ Loop | Building energy, body vibration, `eyes_happy` |
| 27 | `special_activate` | Combat | 0.7 s | ❌ | Passive ability trigger, character-specific flourish |
| 28 | `victory` | State | 2.5 s | ❌ | Win celebration, full character expression |

> **Dance style is per-character** in `emote_dance`. Artists should reference each character's personality: Bơ bounces side-to-side, Miu flicks tail rhythmically, Mochi hops in-place, Bếp flaps wings, Cốm does a wide-stance hip shimmy, Xù spins tail, Hạt Dẻ sways stoically, Bự stomps.

---

## 7. GLB Optimization Targets

### 7.1 Polygon Budget

| LOD Level | Triangle Count | Usage |
|---|---|---|
| LOD0 | 3,500 – 5,500 tris | Close-up: within 6m of camera |
| LOD1 | 1,500 – 2,500 tris | Mid: 6–18m (auto-generated via simplygon or Blender decimate) |
| LOD2 | 400 – 800 tris | Far: >18m |

Distribute budget approximately:
- Head + face: 40% of budget (most visible)
- Body + belly: 25%
- Arms + legs: 25%
- Special features (ears, tail, spikes, etc.): 10%

### 7.2 Texture Specification

| Map | Resolution | Format | Channels |
|---|---|---|---|
| Base Color | 512 × 512 | KTX2 (BC7 / ETC2) | RGB + A (alpha for cutout whisker planes) |
| Normal Map | 512 × 512 | KTX2 | RG (packed, reconstructed B) |
| ORM (Optional) | 512 × 512 | KTX2 | R=Occlusion, G=Roughness, B=Metalness |

UV layout: single UV island set. No overlapping UVs. Texel density: face = 2× body.

### 7.3 File Size Budget

| Asset | Budget | Notes |
|---|---|---|
| Character GLB | < 400 KB | Includes mesh + rig + animations + textures |
| Map / Arena asset GLB | < 2 MB | Larger environment assets |

### 7.4 Toolchain

```
Blender 4.x
  │
  ├─ Model + UV + Rig + Animate (@ 30fps timeline)
  ├─ Set correct bone names (see §4)
  ├─ Author all 7 shape keys (see §5)
  ├─ Export → GLB (gltf 2.0, binary)
  │
gltf-transform optimize
  │  --texture-compress ktx2
  │  --draco-method edgebreaker
  │  --simplify (LOD generation)
  │
gltf-validator
  │  → Must pass with 0 errors, 0 warnings
  │
bm-sim wasm32 load test
     → Load time < 150ms on mid-range mobile
```

### 7.5 Validation Checklist

Before committing a GLB asset:

- [ ] `gltf-validator` reports **0 errors, 0 warnings**
- [ ] Triangle count within LOD0 budget (3,500–5,500)
- [ ] All 12 gameplay bone names match spec exactly
- [ ] All 16 FX bone names match spec exactly
- [ ] All 7 shape keys present and named correctly
- [ ] All 28 animation clip names present
- [ ] File size < 400 KB
- [ ] Textures are KTX2 compressed
- [ ] No broken UV islands (checker texture test)
- [ ] Model origin at `pelvis` bone world position
- [ ] Y-up orientation (Three.js default)
- [ ] Scale: character standing height = **1.0 unit** (1 meter)

---

## 8. Color Customization Rules

### 8.1 Player Color Picker

Players may select a **custom hue** for their character. The selection drives a full 3-channel palette remap applied at runtime (shader uniform or texture re-tint).

### 8.2 Derived Palette Formula

Given player-picked HSL input `(h, s, l)`:

```
baseColor   = HSL(h,        s,         l        )   -- direct pick
accentColor = HSL(h,        s * 1.15,  l * 0.65 )   -- darker, more saturated
bellyColor  = HSL(h,        s * 0.30,  min(l * 1.35 + 0.25, 0.97) )  -- much lighter, desaturated
```

The formula ensures:
- `accentColor` is always a richer, darker version (shadow/stripe/mask regions)
- `bellyColor` is always a pale, nearly-white tint (soft toy interior feel)
- Clamp `bellyColor.l` at 0.97 to prevent pure white washout

### 8.3 Fixed (Non-Customizable) Parts

The following parts **always use the canonical species color**, regardless of player selection:

| Part | Reason |
|---|---|
| Eyes (iris + pupil + white) | Identity and expression system |
| Beak / nose / nostril | Species identity marking |
| Mouth | Expression system |
| Inner ear (fur species) | Fixed pale pink anatomical color |
| `miu` calico patches | Defining identity marking |
| `bong` eye mask | Defining identity marking |
| `hatde` orange forehead | Defining identity marking |
| `bep` orange beak + webbed feet | Species color (duck anatomy) |
| Accessory items (hats, etc.) | Separate cosmetic system |

### 8.4 Per-Part Customization Matrix

| Part | `bo` | `miu` | `mochi` | `bep` | `com` | `bong` | `hatde` | `bu` |
|---|---|---|---|---|---|---|---|---|
| Body | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Arms | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Legs | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Ears (outer) | ✅ | ✅ | ✅ | ✅ | N/A | ✅ | ✅ | N/A |
| Tail | N/A | ✅ | ✅ | N/A | N/A | ✅ | ✅ | ✅ |
| Belly | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| Dorsal spikes | N/A | N/A | N/A | N/A | N/A | N/A | N/A | ✅ |
| Eye mask | N/A | N/A | N/A | N/A | N/A | ❌ | N/A | N/A |
| Calico patches | N/A | ❌ | N/A | N/A | N/A | N/A | N/A | N/A |
| Forehead patch | N/A | N/A | N/A | N/A | N/A | N/A | ❌ | N/A |
| Beak | N/A | N/A | N/A | ❌ | N/A | N/A | N/A | N/A |
| Eyes | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |

### 8.5 Runtime Implementation Note

The Three.js renderer applies color customization via **vertex color multiplied against the base texture** using a custom `ShaderMaterial` or `MeshStandardMaterial.onBeforeCompile` injection. The shader receives three uniforms:

```glsl
uniform vec3 u_baseColor;    // derived baseColor
uniform vec3 u_accentColor;  // derived accentColor
uniform vec3 u_bellyColor;   // derived bellyColor
```

A second UV channel (`uv2`) encodes a **mask texture** (R = body region, G = accent region, B = belly region) so the shader knows which uniform to blend with the albedo texture sample, without altering the fixed-color parts.

---

## 9. Quick Reference — Character Identity Card

| ID | Silhouette Key | Passive | Personality |
|---|---|---|---|
| `bo` | Floppy ears, stumpy legs | Knockback resistance | Cheerful, bouncy, eager |
| `miu` | Pointed ears, curled tail | Fast KO recovery | Mischievous, graceful, aloof |
| `mochi` | Long upright ears, buck tooth | Highest jump | Shy, bouncy, determined |
| `bep` | Flat beak, wing-arms, crown | Glide / slow fall | Clumsy, enthusiastic, chef |
| `com` | Flat wide head, eye domes | Wall cling | Calm, wide-eyed, zen |
| `bong` | Bushy ringed tail, eye mask | Rear-hit shield | Cunning, theatrical, proud |
| `hatde` | Box snout, stocky build | Crush landing | Stoic, slow, devastating |
| `bu` | Dorsal spikes, stumpy tail | Charge knockback | Dopey, friendly, unstoppable |

---

*Last updated: 2026-11-18 — Initial version authored for Wave 5A art production. Contact the game design team for passive ability balance values.*
