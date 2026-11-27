use std::sync::OnceLock;

use bm_protocol::RIG_BONE_COUNT;
use nalgebra::{Quaternion, UnitQuaternion};
use serde::{Deserialize, Serialize};

use crate::ragdoll::{bone_idx, PoseTargets, ELBOW_KNEE_MAX_RAD};

pub const CLIP_COUNT: usize = 49;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(usize)]
pub enum ClipId {
    Idle = 0,
    IdleBored = 1,
    Walk = 2,
    Run = 3,
    Sprint = 4,
    JumpStart = 5,
    JumpAir = 6,
    Land = 7,
    PunchL = 8,
    PunchR = 9,
    ChargePunch = 10,
    Headbutt = 11,
    Kick = 12,
    Dropkick = 13,
    GrabReachL = 14,
    GrabReachR = 15,
    CarryOverhead = 16,
    Throw = 17,
    Hang = 18,
    Climb = 19,
    StunnedLoop = 20,
    KoSleep = 21,
    GetUpFront = 22,
    GetUpBack = 23,
    WakeUpOther = 24,
    GhostFloat = 25,
    Celebrate1 = 26,
    Celebrate2 = 27,
    Celebrate3 = 28,
    Emote1 = 29,
    Emote2 = 30,
    Emote3 = 31,
    Emote4 = 32,
    Emote5 = 33,
    Emote6 = 34,
    SkillBo = 35,
    SkillMiu = 36,
    SkillMochi = 37,
    SkillBep = 38,
    SkillCom = 39,
    SkillBong = 40,
    SkillHatde = 41,
    SkillBu = 42,
    SkillBang = 43,
    SkillSuong = 44,
    SkillGai = 45,
    SkillBot = 46,
    SkillLi = 47,
    SkillMai = 48,
}

impl ClipId {
    pub const ALL: [ClipId; CLIP_COUNT] = [
        ClipId::Idle,
        ClipId::IdleBored,
        ClipId::Walk,
        ClipId::Run,
        ClipId::Sprint,
        ClipId::JumpStart,
        ClipId::JumpAir,
        ClipId::Land,
        ClipId::PunchL,
        ClipId::PunchR,
        ClipId::ChargePunch,
        ClipId::Headbutt,
        ClipId::Kick,
        ClipId::Dropkick,
        ClipId::GrabReachL,
        ClipId::GrabReachR,
        ClipId::CarryOverhead,
        ClipId::Throw,
        ClipId::Hang,
        ClipId::Climb,
        ClipId::StunnedLoop,
        ClipId::KoSleep,
        ClipId::GetUpFront,
        ClipId::GetUpBack,
        ClipId::WakeUpOther,
        ClipId::GhostFloat,
        ClipId::Celebrate1,
        ClipId::Celebrate2,
        ClipId::Celebrate3,
        ClipId::Emote1,
        ClipId::Emote2,
        ClipId::Emote3,
        ClipId::Emote4,
        ClipId::Emote5,
        ClipId::Emote6,
        ClipId::SkillBo,
        ClipId::SkillMiu,
        ClipId::SkillMochi,
        ClipId::SkillBep,
        ClipId::SkillCom,
        ClipId::SkillBong,
        ClipId::SkillHatde,
        ClipId::SkillBu,
        ClipId::SkillBang,
        ClipId::SkillSuong,
        ClipId::SkillGai,
        ClipId::SkillBot,
        ClipId::SkillLi,
        ClipId::SkillMai,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ClipId::Idle => "idle",
            ClipId::IdleBored => "idle_bored",
            ClipId::Walk => "walk",
            ClipId::Run => "run",
            ClipId::Sprint => "sprint",
            ClipId::JumpStart => "jump_start",
            ClipId::JumpAir => "jump_air",
            ClipId::Land => "land",
            ClipId::PunchL => "punch_l",
            ClipId::PunchR => "punch_r",
            ClipId::ChargePunch => "charge_punch",
            ClipId::Headbutt => "headbutt",
            ClipId::Kick => "kick",
            ClipId::Dropkick => "dropkick",
            ClipId::GrabReachL => "grab_reach_l",
            ClipId::GrabReachR => "grab_reach_r",
            ClipId::CarryOverhead => "carry_overhead",
            ClipId::Throw => "throw",
            ClipId::Hang => "hang",
            ClipId::Climb => "climb",
            ClipId::StunnedLoop => "stunned_loop",
            ClipId::KoSleep => "ko_sleep",
            ClipId::GetUpFront => "get_up_front",
            ClipId::GetUpBack => "get_up_back",
            ClipId::WakeUpOther => "wake_up_other",
            ClipId::GhostFloat => "ghost_float",
            ClipId::Celebrate1 => "celebrate_1",
            ClipId::Celebrate2 => "celebrate_2",
            ClipId::Celebrate3 => "celebrate_3",
            ClipId::Emote1 => "emote_1",
            ClipId::Emote2 => "emote_2",
            ClipId::Emote3 => "emote_3",
            ClipId::Emote4 => "emote_4",
            ClipId::Emote5 => "emote_5",
            ClipId::Emote6 => "emote_6",
            ClipId::SkillBo => "skill_bo",
            ClipId::SkillMiu => "skill_miu",
            ClipId::SkillMochi => "skill_mochi",
            ClipId::SkillBep => "skill_bep",
            ClipId::SkillCom => "skill_com",
            ClipId::SkillBong => "skill_bong",
            ClipId::SkillHatde => "skill_hatde",
            ClipId::SkillBu => "skill_bu",
            ClipId::SkillBang => "skill_bang",
            ClipId::SkillSuong => "skill_suong",
            ClipId::SkillGai => "skill_gai",
            ClipId::SkillBot => "skill_bot",
            ClipId::SkillLi => "skill_li",
            ClipId::SkillMai => "skill_mai",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == name)
    }

    pub fn for_species_skill(species: &str) -> Self {
        match species {
            "bo" => ClipId::SkillBo,
            "miu" => ClipId::SkillMiu,
            "mochi" => ClipId::SkillMochi,
            "bep" => ClipId::SkillBep,
            "com" => ClipId::SkillCom,
            "bong" => ClipId::SkillBong,
            "hatde" => ClipId::SkillHatde,
            "bu" => ClipId::SkillBu,
            "bang" => ClipId::SkillBang,
            "suong" => ClipId::SkillSuong,
            "gai" => ClipId::SkillGai,
            "bot" => ClipId::SkillBot,
            "li" => ClipId::SkillLi,
            "mai" => ClipId::SkillMai,
            _ => ClipId::SkillBo,
        }
    }

    pub fn is_looping(self) -> bool {
        matches!(
            self,
            ClipId::Idle
                | ClipId::IdleBored
                | ClipId::Walk
                | ClipId::Run
                | ClipId::Sprint
                | ClipId::JumpAir
                | ClipId::GrabReachL
                | ClipId::GrabReachR
                | ClipId::CarryOverhead
                | ClipId::Hang
                | ClipId::StunnedLoop
                | ClipId::KoSleep
                | ClipId::GhostFloat
                | ClipId::Celebrate1
                | ClipId::Celebrate2
                | ClipId::Celebrate3
                | ClipId::Emote2
                | ClipId::Emote3
        )
    }
}

#[derive(Debug, Clone)]
pub struct PoseClip {
    pub id: ClipId,
    pub frame_count: u32,
    pub fps: u32,
    pub looping: bool,
    pub frames: Vec<[UnitQuaternion<f32>; RIG_BONE_COUNT]>,
}

impl PoseClip {
    pub fn duration_sec(&self) -> f32 {
        self.frame_count as f32 / self.fps.max(1) as f32
    }

    pub fn sample(&self, time_sec: f32) -> [UnitQuaternion<f32>; RIG_BONE_COUNT] {
        if self.frames.is_empty() {
            return [UnitQuaternion::identity(); RIG_BONE_COUNT];
        }
        let max_idx = self.frames.len() - 1;
        if max_idx == 0 {
            return self.frames[0];
        }

        let raw_frame = time_sec.max(0.0) * self.fps as f32;
        let (idx_a, idx_b, alpha) = if self.looping {
            let total = self.frames.len() as f32;
            let wrapped = raw_frame % total;
            let a = (wrapped.floor() as usize) % self.frames.len();
            let b = (a + 1) % self.frames.len();
            (a, b, wrapped.fract())
        } else {
            let clamped = raw_frame.min(max_idx as f32);
            let a = (clamped.floor() as usize).min(max_idx);
            let b = (a + 1).min(max_idx);
            (a, b, clamped.fract())
        };

        let mut out = [UnitQuaternion::identity(); RIG_BONE_COUNT];
        let fa = &self.frames[idx_a];
        let fb = &self.frames[idx_b];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = fa[i].slerp(&fb[i], alpha);
        }
        out
    }
}

fn parse_pose_bin(id: ClipId, bytes: &[u8]) -> PoseClip {
    assert!(
        bytes.len() >= 12,
        "pose clip {} header too short",
        id.as_str()
    );
    let frame_count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let fps = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]).max(1);
    let bone_count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;

    // Support legacy 28-bone .bin clips by extracting the 12 canonical Tier-1 bones.
    let is_legacy_28 = bone_count == 28 && RIG_BONE_COUNT == 12;
    let effective_bone_count = if is_legacy_28 { 28 } else { bone_count };

    if !is_legacy_28 {
        assert_eq!(
            bone_count,
            RIG_BONE_COUNT,
            "pose clip {} bone_count mismatch",
            id.as_str()
        );
    }

    let expected = 12 + frame_count as usize * effective_bone_count * 16;
    assert!(
        bytes.len() >= expected,
        "pose clip {} truncated: {} < {}",
        id.as_str(),
        bytes.len(),
        expected
    );

    // Maps each canonical 12-bone index (0..12) from a legacy 28-bone .bin frame:
    // 0:pelvis, 1:spine_01, 3:spine_03(chest), 5:head,
    // 7:upper_arm_l, 8:forearm_l, 11:upper_arm_r, 12:forearm_r,
    // 14:thigh_l, 15:shin_l, 18:thigh_r, 19:shin_r
    const LEGACY28_TO_12: [usize; 12] = [0, 1, 3, 5, 7, 8, 11, 12, 14, 15, 18, 19];

    let mut frames = Vec::with_capacity(frame_count as usize);
    let mut offset = 12usize;
    for _ in 0..frame_count {
        let mut frame = [UnitQuaternion::identity(); RIG_BONE_COUNT];
        if is_legacy_28 {
            let mut legacy_frame = [UnitQuaternion::identity(); 28];
            for slot in &mut legacy_frame {
                let x = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
                let y = f32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
                let z = f32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
                let w = f32::from_le_bytes(bytes[offset + 12..offset + 16].try_into().unwrap());
                offset += 16;
                let q = Quaternion::new(w, x, y, z);
                *slot = if q.norm_squared() > 1e-8 {
                    UnitQuaternion::from_quaternion(q)
                } else {
                    UnitQuaternion::identity()
                };
            }
            for (dst_idx, &src_idx) in LEGACY28_TO_12.iter().enumerate() {
                frame[dst_idx] = legacy_frame[src_idx];
            }
        } else {
            // Native 12-bone format - read directly
            for slot in frame.iter_mut().take(RIG_BONE_COUNT) {
                let x = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
                let y = f32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
                let z = f32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
                let w = f32::from_le_bytes(bytes[offset + 12..offset + 16].try_into().unwrap());
                offset += 16;
                let q = Quaternion::new(w, x, y, z);
                *slot = if q.norm_squared() > 1e-8 {
                    UnitQuaternion::from_quaternion(q)
                } else {
                    UnitQuaternion::identity()
                };
            }
        }
        frames.push(frame);
    }

    PoseClip {
        id,
        frame_count,
        fps,
        looping: id.is_looping(),
        frames,
    }
}

fn load_all_clips() -> Vec<PoseClip> {
    let raw: [(ClipId, &[u8]); CLIP_COUNT] = [
        (ClipId::Idle, include_bytes!("../../maps/anim/idle.bin")),
        (
            ClipId::IdleBored,
            include_bytes!("../../maps/anim/idle_bored.bin"),
        ),
        (ClipId::Walk, include_bytes!("../../maps/anim/walk.bin")),
        (ClipId::Run, include_bytes!("../../maps/anim/run.bin")),
        (ClipId::Sprint, include_bytes!("../../maps/anim/sprint.bin")),
        (
            ClipId::JumpStart,
            include_bytes!("../../maps/anim/jump_start.bin"),
        ),
        (
            ClipId::JumpAir,
            include_bytes!("../../maps/anim/jump_air.bin"),
        ),
        (ClipId::Land, include_bytes!("../../maps/anim/land.bin")),
        (
            ClipId::PunchL,
            include_bytes!("../../maps/anim/punch_l.bin"),
        ),
        (
            ClipId::PunchR,
            include_bytes!("../../maps/anim/punch_r.bin"),
        ),
        (
            ClipId::ChargePunch,
            include_bytes!("../../maps/anim/charge_punch.bin"),
        ),
        (
            ClipId::Headbutt,
            include_bytes!("../../maps/anim/headbutt.bin"),
        ),
        (ClipId::Kick, include_bytes!("../../maps/anim/kick.bin")),
        (
            ClipId::Dropkick,
            include_bytes!("../../maps/anim/dropkick.bin"),
        ),
        (
            ClipId::GrabReachL,
            include_bytes!("../../maps/anim/grab_reach_l.bin"),
        ),
        (
            ClipId::GrabReachR,
            include_bytes!("../../maps/anim/grab_reach_r.bin"),
        ),
        (
            ClipId::CarryOverhead,
            include_bytes!("../../maps/anim/carry_overhead.bin"),
        ),
        (ClipId::Throw, include_bytes!("../../maps/anim/throw.bin")),
        (ClipId::Hang, include_bytes!("../../maps/anim/hang.bin")),
        (ClipId::Climb, include_bytes!("../../maps/anim/climb.bin")),
        (
            ClipId::StunnedLoop,
            include_bytes!("../../maps/anim/stunned_loop.bin"),
        ),
        (
            ClipId::KoSleep,
            include_bytes!("../../maps/anim/ko_sleep.bin"),
        ),
        (
            ClipId::GetUpFront,
            include_bytes!("../../maps/anim/get_up_front.bin"),
        ),
        (
            ClipId::GetUpBack,
            include_bytes!("../../maps/anim/get_up_back.bin"),
        ),
        (
            ClipId::WakeUpOther,
            include_bytes!("../../maps/anim/wake_up_other.bin"),
        ),
        (
            ClipId::GhostFloat,
            include_bytes!("../../maps/anim/ghost_float.bin"),
        ),
        (
            ClipId::Celebrate1,
            include_bytes!("../../maps/anim/celebrate_1.bin"),
        ),
        (
            ClipId::Celebrate2,
            include_bytes!("../../maps/anim/celebrate_2.bin"),
        ),
        (
            ClipId::Celebrate3,
            include_bytes!("../../maps/anim/celebrate_3.bin"),
        ),
        (
            ClipId::Emote1,
            include_bytes!("../../maps/anim/emote_1.bin"),
        ),
        (
            ClipId::Emote2,
            include_bytes!("../../maps/anim/emote_2.bin"),
        ),
        (
            ClipId::Emote3,
            include_bytes!("../../maps/anim/emote_3.bin"),
        ),
        (
            ClipId::Emote4,
            include_bytes!("../../maps/anim/emote_4.bin"),
        ),
        (
            ClipId::Emote5,
            include_bytes!("../../maps/anim/emote_5.bin"),
        ),
        (
            ClipId::Emote6,
            include_bytes!("../../maps/anim/emote_6.bin"),
        ),
        (
            ClipId::SkillBo,
            include_bytes!("../../maps/anim/skill_bo.bin"),
        ),
        (
            ClipId::SkillMiu,
            include_bytes!("../../maps/anim/skill_miu.bin"),
        ),
        (
            ClipId::SkillMochi,
            include_bytes!("../../maps/anim/skill_mochi.bin"),
        ),
        (
            ClipId::SkillBep,
            include_bytes!("../../maps/anim/skill_bep.bin"),
        ),
        (
            ClipId::SkillCom,
            include_bytes!("../../maps/anim/skill_com.bin"),
        ),
        (
            ClipId::SkillBong,
            include_bytes!("../../maps/anim/skill_bong.bin"),
        ),
        (
            ClipId::SkillHatde,
            include_bytes!("../../maps/anim/skill_hatde.bin"),
        ),
        (
            ClipId::SkillBu,
            include_bytes!("../../maps/anim/skill_bu.bin"),
        ),
        (
            ClipId::SkillBang,
            include_bytes!("../../maps/anim/skill_bang.bin"),
        ),
        (
            ClipId::SkillSuong,
            include_bytes!("../../maps/anim/skill_suong.bin"),
        ),
        (
            ClipId::SkillGai,
            include_bytes!("../../maps/anim/skill_gai.bin"),
        ),
        (
            ClipId::SkillBot,
            include_bytes!("../../maps/anim/skill_bot.bin"),
        ),
        (
            ClipId::SkillLi,
            include_bytes!("../../maps/anim/skill_li.bin"),
        ),
        (
            ClipId::SkillMai,
            include_bytes!("../../maps/anim/skill_mai.bin"),
        ),
    ];
    raw.into_iter()
        .map(|(id, bytes)| parse_pose_bin(id, bytes))
        .collect()
}

static POSE_LIBRARY: OnceLock<Vec<PoseClip>> = OnceLock::new();

pub fn get_clip(id: ClipId) -> &'static PoseClip {
    let lib = POSE_LIBRARY.get_or_init(load_all_clips);
    &lib[id as usize]
}

pub fn sample_clip_quats(id: ClipId, time_sec: f32) -> [UnitQuaternion<f32>; RIG_BONE_COUNT] {
    get_clip(id).sample(time_sec)
}

fn quat_to_euler_arr(q: UnitQuaternion<f32>) -> [f32; 3] {
    let (rx, ry, rz) = q.euler_angles();
    [rx, ry, rz]
}

fn hinge_angle_from_quat(q: UnitQuaternion<f32>) -> f32 {
    let angle = 2.0 * q.w.abs().clamp(0.0, 1.0).acos();
    angle.clamp(0.0, ELBOW_KNEE_MAX_RAD)
}

/// Sample a `.bin` clip at `time_sec` and convert local bone quaternions into
/// Rapier `PoseTargets` in the 12-bone Active Ragdoll's joint motor space.
pub fn sample_pose_targets(id: ClipId, time_sec: f32) -> PoseTargets {
    let q = sample_clip_quats(id, time_sec);
    let arm_down_l = UnitQuaternion::from_euler_angles(0.0, 0.0, 0.85);
    let arm_down_r = UnitQuaternion::from_euler_angles(0.0, 0.0, -0.85);

    let shoulder_l_q = q[bone_idx::UPPER_ARM_L] * arm_down_l;
    let shoulder_r_q = q[bone_idx::UPPER_ARM_R] * arm_down_r;

    PoseTargets {
        spine: quat_to_euler_arr(q[bone_idx::SPINE]),
        chest: quat_to_euler_arr(q[bone_idx::CHEST]),
        head: quat_to_euler_arr(q[bone_idx::HEAD]),
        shoulder_l: quat_to_euler_arr(shoulder_l_q),
        elbow_l: hinge_angle_from_quat(q[bone_idx::FOREARM_L]),
        shoulder_r: quat_to_euler_arr(shoulder_r_q),
        elbow_r: hinge_angle_from_quat(q[bone_idx::FOREARM_R]),
        hip_l: quat_to_euler_arr(q[bone_idx::THIGH_L]),
        knee_l: hinge_angle_from_quat(q[bone_idx::SHIN_L]),
        hip_r: quat_to_euler_arr(q[bone_idx::THIGH_R]),
        knee_r: hinge_angle_from_quat(q[bone_idx::SHIN_R]),
    }
}
