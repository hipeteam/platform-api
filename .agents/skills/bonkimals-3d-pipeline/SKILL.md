---
name: bonkimals-3d-pipeline
description: >
  Authoritative 3D rigging, active ragdoll bone contract, Blender MCP workflow,
  30fps animation clip list, server pose-table binary export, and GLB validation
  budget shared between bm-sim (Rust) and platform-web (Three.js).
---

# Bonkimals 3D Asset, Active Ragdoll & Blender MCP Pipeline

This skill defines the **single shared contract** between `C:\laragon\www\platform-api\games\bonkimals\bm-sim` (Rapier3D Active Ragdoll) and `C:\laragon\www\platform-web` (Blender export scripts + Three.js runtime).

## 1. Canonical Two-Tier Skeleton Contract

### 1.1 Tier 1 — Server-Authoritative Gameplay Bones (28 Bones in `bm-protocol` / `bm-sim`)
Every character armature in Blender and every `rig_poses` array in `bm-sim` MUST use this exact bone naming and fixed index order (`0..=27`):

**Spine Chain (6):**
1. `pelvis` (root body)
2. `spine_01` (child of `pelvis`; lower spine)
3. `spine_02` (child of `spine_01`; mid spine)
4. `spine_03` (child of `spine_02`; upper spine)
5. `neck` (child of `spine_03`)
6. `head` (child of `neck`)

**Left Arm Chain (4):**
7. `clavicle_l` (child of `spine_03`; shoulder girdle)
8. `upper_arm_l` (child of `clavicle_l`, shoulder `SphericalJoint`)
9. `forearm_l` (child of `upper_arm_l`, elbow `RevoluteJoint` `0°..140°`)
10. `hand_l` (child of `forearm_l`, wrist `RevoluteJoint` `-30°..30°`)

**Right Arm Chain (4):**
11. `clavicle_r` (child of `spine_03`; shoulder girdle)
12. `upper_arm_r` (child of `clavicle_r`, shoulder `SphericalJoint`)
13. `forearm_r` (child of `upper_arm_r`, elbow `RevoluteJoint` `0°..140°`)
14. `hand_r` (child of `forearm_r`, wrist `RevoluteJoint` `-30°..30°`)

**Left Leg Chain (4):**
15. `thigh_l` (child of `pelvis`, hip `SphericalJoint`)
16. `shin_l` (child of `thigh_l`, knee `RevoluteJoint` `0°..140°`)
17. `foot_l` (child of `shin_l`, ankle `RevoluteJoint` `-30°..50°`)
18. `toe_l` (child of `foot_l`, toe `RevoluteJoint` `-20°..30°`)

**Right Leg Chain (4):**
19. `thigh_r` (child of `pelvis`, hip `SphericalJoint`)
20. `shin_r` (child of `thigh_r`, knee `RevoluteJoint` `0°..140°`)
21. `foot_r` (child of `shin_r`, ankle `RevoluteJoint` `-30°..50°`)
22. `toe_r` (child of `foot_r`, toe `RevoluteJoint` `-20°..30°`)

**Tail Chain (2):**
23. `tail_01` (child of `pelvis`, `SphericalJoint`)
24. `tail_02` (child of `tail_01`, `SphericalJoint`)

**Ears (2):**
25. `ear_l` (child of `head`, `SphericalJoint`)
26. `ear_r` (child of `head`, `SphericalJoint`)

**Reserved (2):**
27. `reserved_26` (future: finger metacarpal prox L)
28. `reserved_27` (future: finger metacarpal prox R)

*(Note: when `rig_v2` packs `smallest-three` quaternions [4 B/bone], indices remain strictly deterministic across native `x86_64` and `wasm32`.)*

### 1.2 Tier 2 — Cosmetic Spring Bones & Attachment Sockets (Client-Only, Never Sent Over Network)
- Spring-physics bones (prefix `fx_`): `fx_ear_l`, `fx_ear_r`, `fx_tail_1`, `fx_tail_2`, `fx_cheek_l`, `fx_cheek_r`, `fx_belly`.
- Attachment sockets (prefix `socket_`): `socket_head` (crown/headphones/sprout), `socket_eyes` (sunglasses), `socket_neck` (bowtie), `socket_back`, `socket_hand_l`, `socket_hand_r` (melee weapons & gadgets).

## 2. Coordinate, Proportions, Shape Keys & Asset Budget

- **Coordinate System:** `+Y` up, `+Z` forward, `1 unit = 1 meter`, character stands centered at origin with soles of feet resting cleanly at `y = 0.0`.
- **Chibi Plushie Proportions:** Head-to-body height ratio `~1:1.1`, rounded paw hands/feet (no separated fingers), glossy button eyes, pastel plush fabric palette (`bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`).
- **Topology & File Size Budget:**
  - **LOD0:** `3,500–5,500 tris`, clean quad topology (retopologized — never ship raw AI-generated or Surface-Nets-only unrigged triangles), non-overlapping UVs (`TEXCOORD_0`).
  - **LOD1:** `<= 1,500 tris` generated via `@gltf-transform/cli` `simplify`.
  - **Total `.glb` Size:** `<= 600 KB` per character including KTX2/Basis textures (albedo, fabric/stitch normal map, optional fur flow map) and `meshopt` geometry compression.
- **Required Facial & Deformation Shape Keys (Blendshapes):**
  - `blink`, `eyes_x` (KO dizzy), `eyes_happy`, `mouth_open`, `mouth_ouch`, `squash`, `stretch`.

## 3. Required 30fps Animation Clips (`40+ Clips`) & Server Pose Tables

All clips must be baked at **30fps**, with **root motion disabled** (pelvis stays centered over origin horizontally), and clean looping on cyclic clips:
- **Locomotion (12):** `idle`, `idle_bored`, `walk`, `run`, `sprint`, `crouch_walk`, `crouch_idle`, `jump_start`, `jump_up`, `jump_apex`, `jump_fall`, `land`, `land_hard`, `double_jump`, `air_control`
- **Combat & Grab (16):** `punch_l`, `punch_r`, `punch_l2`, `punch_r2`, `punch_l3`, `punch_r3`, `charge_punch`, `headbutt`, `kick`, `heavy_kick`, `dropkick`, `grab_reach_l`, `grab_reach_r`, `grab_hold`, `pummel`, `carry_overhead`, `throw_f`, `throw_b`, `throw_u`, `throw_d`, `hang`, `climb`
- **Hit / KO / Recovery (12):** `flinch_f`, `flinch_b`, `flinch_l`, `flinch_r`, `flinch_fl`, `flinch_fr`, `flinch_bl`, `flinch_br`, `stagger`, `launch_f`, `launch_b`, `launch_u`, `tumble`, `wall_splat`, `ground_bounce`, `ko_front`, `ko_back`, `ko_side`, `stunned_loop`, `ko_sleep`, `get_up_front`, `get_up_back`, `get_up_fast`, `wake_up_shake`, `wake_up_other`, `ghost_float`
- **Victory, Emotes & Skills (12+):** `celebrate_1..3`, `emote_1..6`, `skill_bo`, `skill_miu`, `skill_mochi`, `skill_bep`, `skill_com`, `skill_bong`, `skill_hatde`, `skill_bu`, `taunt_1..3`, `dance_1..3`

**Server Pose-Table Export (`anim/<clip>.bin`):**
- Blender export script (`platform-web/scripts/blender/bake_bonkimals_glb.py`) must also sample the **28 Tier-1 gameplay bone** local quaternions at 30fps into compact deterministic binary files under `bm-maps/anim/` (mirrored to `platform-web/public/assets/bonkimals/anim/`) so `bm-sim` joint motors chase the **exact same poses** rendered by `PlushieRigV2`.

## 4. Tooling Workflow (Blender MCP + `@gltf-transform/cli` + `gltf-validator`)

1. Use `uvx blender-mcp` (when Blender + addon is running) or headless `blender --background --python scripts/blender/bake_bonkimals_glb.py` to build, weight-paint, validate bones/clips, and export raw `.glb` + `anim/*.bin`.
2. Optimize with `@gltf-transform/cli` (`optimize`, `ktx2`, `meshopt`, `dedup`, `prune`) and generate LOD1 (`simplify`).
3. Gate every exported asset (must exit `0` with `0` errors):
   ```bash
   npx gltf-validator public/assets/bonkimals/models/*.glb
   npx gltf-transform inspect public/assets/bonkimals/models/bo.glb
   ```
4. Never delete fallback builders until runtime screenshots and `stats-gl` / Chrome DevTools confirm `>= 55 fps` avg and `<= 150 draw calls` with 8 players in Three.js.
