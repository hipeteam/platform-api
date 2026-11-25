use std::collections::BTreeMap;

use bm_protocol::{BMGameMode, BMInputFlags, BMPlayerState, ClientInput};
use nalgebra::Vector3;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::modes::{CandyRushState, ColorRushState};
use crate::ragdoll::PlayerPhysics;
use crate::{GhostPhysics, GroundItemPhysics, MapArenaConfig};
use bm_protocol::KnockoutZoneSnapshot;
use rapier3d::prelude::RigidBodySet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BotDifficulty {
    Chill,
    #[default]
    Normal,
    Chaotic,
}

impl BotDifficulty {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "chill" => Self::Chill,
            "chaotic" => Self::Chaotic,
            _ => Self::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chill => "chill",
            Self::Normal => "normal",
            Self::Chaotic => "chaotic",
        }
    }

    fn decision_period_ticks(self) -> u32 {
        match self {
            Self::Chill => 12,
            Self::Normal => 5,
            Self::Chaotic => 2,
        }
    }

    fn move_speed_scale(self) -> f32 {
        match self {
            Self::Chill => 0.65,
            Self::Normal => 0.90,
            Self::Chaotic => 1.0,
        }
    }

    fn mash_period_ticks(self) -> u32 {
        match self {
            Self::Chill => 18,
            Self::Normal => 8,
            Self::Chaotic => 3,
        }
    }
}

pub struct BotEvalContext<'a> {
    pub tick: u32,
    pub mode: BMGameMode,
    pub team_mode: bool,
    pub arena: &'a MapArenaConfig,
    pub knockout_zone: Option<&'a KnockoutZoneSnapshot>,
    pub color_rush: &'a ColorRushState,
    pub candy_rush: &'a CandyRushState,
    pub players: &'a BTreeMap<Uuid, PlayerPhysics>,
    pub ground_items: &'a BTreeMap<Uuid, GroundItemPhysics>,
    pub ghosts: &'a BTreeMap<Uuid, GhostPhysics>,
    pub rigid_body_set: &'a RigidBodySet,
}

fn dir_and_yaw(delta: Vector3<f32>) -> (f32, f32, f32) {
    let flat = Vector3::new(delta.x, 0.0, delta.z);
    let len = flat.magnitude();
    if len > 1e-4 {
        let n = flat / len;
        let yaw = n.x.atan2(n.z);
        (n.x, n.z, yaw)
    } else {
        (0.0, 0.0, 0.0)
    }
}

pub fn compute_bot_input(
    bot_id: Uuid,
    difficulty: BotDifficulty,
    ctx: &BotEvalContext<'_>,
    slot_seed: u32,
) -> Option<ClientInput> {
    let bot = ctx.players.get(&bot_id)?;
    let mut input = ClientInput::new(bot_id, bot.last_processed_input_seq + 1, ctx.tick);
    let phase_tick = ctx.tick.wrapping_add(slot_seed.wrapping_mul(7));

    if matches!(bot.state, BMPlayerState::Eliminated | BMPlayerState::Ghost) {
        if let Some(ghost) = ctx.ghosts.values().find(|g| g.player_id == bot_id) {
            let nearest_alive = ctx
                .players
                .iter()
                .filter(|(pid, p)| {
                    **pid != bot_id
                        && p.state != BMPlayerState::Eliminated
                        && p.state != BMPlayerState::Ghost
                })
                .filter_map(|(_, p)| {
                    ctx.rigid_body_set
                        .get(p.body_handle)
                        .map(|b| *b.translation())
                })
                .min_by(|a, b| {
                    (*a - ghost.position)
                        .magnitude_squared()
                        .total_cmp(&(*b - ghost.position).magnitude_squared())
                });
            if let Some(target_pos) = nearest_alive {
                let (mx, mz, yaw) = dir_and_yaw(target_pos - ghost.position);
                input.move_x = mx * 0.7;
                input.move_z = mz * 0.7;
                input.look_yaw = yaw;
                if (target_pos - ghost.position).magnitude() < 3.0 && ghost.haunt_cooldown <= 0.0 {
                    input.flags |= BMInputFlags::HAUNT;
                }
            }
        }
        return Some(input);
    }

    if bot.ko_remaining > 0.0 || bot.stun_timer > 0.0 || bot.state == BMPlayerState::Ragdoll {
        if phase_tick.is_multiple_of(difficulty.mash_period_ticks()) {
            input.flags |= BMInputFlags::MASH;
        }
        return Some(input);
    }

    let bot_pos = *ctx.rigid_body_set.get(bot.body_handle)?.translation();
    let speed_scale = difficulty.move_speed_scale();

    // 1. Ledge recovery if falling below floor
    if !bot.is_grounded && bot_pos.y < ctx.arena.floor_y - 0.1 {
        let (mx, mz, yaw) = dir_and_yaw(-bot_pos);
        input.move_x = mx;
        input.move_z = mz;
        input.look_yaw = yaw;
        input.flags |= BMInputFlags::LEDGE_GRAB | BMInputFlags::JUMP;
        return Some(input);
    }

    // 2. Arena / Knockout zone edge avoidance
    let (min_x, max_x, min_z, max_z) = if let Some(kz) = ctx.knockout_zone {
        (kz.min_x, kz.max_x, kz.min_z, kz.max_z)
    } else {
        (
            -ctx.arena.half_extents[0],
            ctx.arena.half_extents[0],
            -ctx.arena.half_extents[2],
            ctx.arena.half_extents[2],
        )
    };
    let cur_r = max_x.min(max_z).max(1.5);
    let is_circular = (max_x - max_z).abs() < 0.05 && ctx.mode == BMGameMode::PlushieKnockout;
    let bot_r = bot_pos.x.hypot(bot_pos.z);

    let near_edge = if is_circular {
        bot_r > cur_r - 0.85
    } else {
        let margin = 1.15;
        bot_pos.x < min_x + margin
            || bot_pos.x > max_x - margin
            || bot_pos.z < min_z + margin
            || bot_pos.z > max_z - margin
    };

    if near_edge {
        let center = Vector3::new(0.0, ctx.arena.floor_y, 0.0);
        let (mx, mz, yaw) = dir_and_yaw(center - bot_pos);
        input.move_x = mx * speed_scale;
        input.move_z = mz * speed_scale;
        input.look_yaw = yaw;
        if difficulty == BotDifficulty::Chaotic && bot.stamina > 45.0 {
            input.flags |= BMInputFlags::DASH;
        }
        return Some(input);
    }

    // 2b. If currently carrying/grabbing a rival in PlushieKnockout, haul them to the circular rim and throw!
    if ctx.mode == BMGameMode::PlushieKnockout
        && difficulty != BotDifficulty::Chill
        && (bot.left_grab.is_some() || bot.right_grab.is_some() || bot.grab_target.is_some())
    {
        let outward = if bot_r > 0.25 {
            Vector3::new(bot_pos.x / bot_r, 0.0, bot_pos.z / bot_r)
        } else {
            let angle = (slot_seed as f32) * 1.25;
            Vector3::new(angle.cos(), 0.0, angle.sin())
        };
        let (mx, mz, yaw) = dir_and_yaw(outward);
        input.move_x = mx * speed_scale;
        input.move_z = mz * speed_scale;
        input.look_yaw = yaw;
        if bot_r >= (cur_r - 1.65).max(1.0) {
            input.flags |= BMInputFlags::THROW;
        } else {
            input.flags |= BMInputFlags::GRAB_LEFT | BMInputFlags::GRAB_RIGHT;
        }
        return Some(input);
    }

    // 3. Teammate wake_up rescue (Normal / Chaotic)
    if ctx.team_mode && difficulty != BotDifficulty::Chill {
        if let Some((_ally_id, ally_pos)) = ctx
            .players
            .iter()
            .filter(|(pid, p)| {
                **pid != bot_id
                    && p.team_id.is_some()
                    && p.team_id == bot.team_id
                    && p.ko_remaining > 0.0
                    && p.state != BMPlayerState::Eliminated
            })
            .filter_map(|(pid, p)| {
                ctx.rigid_body_set
                    .get(p.body_handle)
                    .map(|b| (*pid, *b.translation()))
            })
            .min_by(|a, b| {
                (a.1 - bot_pos)
                    .magnitude_squared()
                    .total_cmp(&(b.1 - bot_pos).magnitude_squared())
            })
        {
            let delta = ally_pos - bot_pos;
            let dist = Vector3::new(delta.x, 0.0, delta.z).magnitude();
            let (mx, mz, yaw) = dir_and_yaw(delta);
            input.move_x = mx * speed_scale;
            input.move_z = mz * speed_scale;
            input.look_yaw = yaw;
            if dist < 2.0 {
                input.flags |= BMInputFlags::WAKE_UP;
            }
            return Some(input);
        }
    }

    // 4. ColorRush safe-tile navigation
    if ctx.mode == BMGameMode::ColorRush {
        if let Some(safe_center) = ctx.color_rush.nearest_safe_tile_center(bot_pos) {
            let delta = safe_center - bot_pos;
            let dist = Vector3::new(delta.x, 0.0, delta.z).magnitude();
            if dist > 0.45 {
                let (mx, mz, yaw) = dir_and_yaw(delta);
                input.move_x = mx * speed_scale;
                input.move_z = mz * speed_scale;
                input.look_yaw = yaw;
                if difficulty == BotDifficulty::Chaotic && dist > 2.2 && bot.stamina > 50.0 {
                    input.flags |= BMInputFlags::DASH;
                }
                return Some(input);
            }
        }
    }

    // 5. GummyCandyRush basket & Giant Candy logic
    if ctx.mode == BMGameMode::GummyCandyRush {
        let my_team = bot.team_id.unwrap_or(0);
        let my_basket = ctx.candy_rush.basket_for_team(my_team);
        let holding_candy = bot.held_item.as_ref().is_some_and(|(id, _)| {
            ctx.ground_items
                .get(id)
                .is_some_and(|g| g.item_type == "small_candy" || g.item_type == "giant_candy")
        }) || bot.left_grab.is_some()
            || bot.right_grab.is_some();

        if holding_candy {
            let delta = my_basket - bot_pos;
            let dist = Vector3::new(delta.x, 0.0, delta.z).magnitude();
            let (mx, mz, yaw) = dir_and_yaw(delta);
            input.move_x = mx * speed_scale;
            input.move_z = mz * speed_scale;
            input.look_yaw = yaw;
            if bot.left_grab.is_some() || bot.right_grab.is_some() {
                input.flags |= BMInputFlags::GRAB_LEFT | BMInputFlags::GRAB_RIGHT;
            }
            if dist < 1.9 && bot.held_item.is_some() {
                input.flags |= BMInputFlags::THROW;
            }
            return Some(input);
        }

        if let Some(candy_id) = ctx.candy_rush.giant_candy_id {
            if let Some(candy_item) = ctx.ground_items.get(&candy_id) {
                if let Some(cb) = ctx.rigid_body_set.get(candy_item.body_handle) {
                    let c_pos = *cb.translation();
                    let delta = c_pos - bot_pos;
                    let dist = Vector3::new(delta.x, 0.0, delta.z).magnitude();
                    let (mx, mz, yaw) = dir_and_yaw(delta);
                    input.move_x = mx * speed_scale;
                    input.move_z = mz * speed_scale;
                    input.look_yaw = yaw;
                    if dist < 1.6 {
                        input.flags |= BMInputFlags::GRAB_LEFT | BMInputFlags::GRAB_RIGHT;
                    }
                    return Some(input);
                }
            }
        }
    }

    // 6. Combat & weapon pickup against nearest rival
    if bot.held_item.is_none() && difficulty != BotDifficulty::Chill {
        let safe_weapon_r = (cur_r - 0.70).max(1.0);
        let nearby_weapon = ctx
            .ground_items
            .values()
            .filter(|g| g.held_by.is_none() && g.item_type != "banana")
            .filter_map(|g| {
                ctx.rigid_body_set
                    .get(g.body_handle)
                    .map(|b| *b.translation())
            })
            .filter(|pos| {
                (*pos - bot_pos).magnitude() < 3.2
                    && (!is_circular || pos.x.hypot(pos.z) <= safe_weapon_r)
            })
            .min_by(|a, b| {
                (*a - bot_pos)
                    .magnitude_squared()
                    .total_cmp(&(*b - bot_pos).magnitude_squared())
            });
        if let Some(w_pos) = nearby_weapon {
            let delta = w_pos - bot_pos;
            let dist = Vector3::new(delta.x, 0.0, delta.z).magnitude();
            let (mx, mz, yaw) = dir_and_yaw(delta);
            input.move_x = mx * speed_scale;
            input.move_z = mz * speed_scale;
            input.look_yaw = yaw;
            if dist < 1.65 {
                input.flags |= BMInputFlags::GRAB;
            }
            return Some(input);
        }
    }

    let nearest_rival = ctx
        .players
        .iter()
        .filter(|(pid, p)| {
            **pid != bot_id
                && p.state != BMPlayerState::Eliminated
                && p.state != BMPlayerState::Ghost
                && (!ctx.team_mode || p.team_id.is_none() || p.team_id != bot.team_id)
        })
        .filter_map(|(pid, p)| {
            ctx.rigid_body_set
                .get(p.body_handle)
                .map(|b| (*pid, p, *b.translation()))
        })
        .min_by(|a, b| {
            (a.2 - bot_pos)
                .magnitude_squared()
                .total_cmp(&(b.2 - bot_pos).magnitude_squared())
        });

    if let Some((_rid, rival, r_pos)) = nearest_rival {
        let delta = r_pos - bot_pos;
        let dist = Vector3::new(delta.x, 0.0, delta.z).magnitude();
        let (mx, mz, yaw) = dir_and_yaw(delta);
        input.move_x = mx * speed_scale;
        input.move_z = mz * speed_scale;
        input.look_yaw = yaw;

        let act_tick = phase_tick.is_multiple_of(difficulty.decision_period_ticks());
        if rival.ko_remaining > 0.0 && dist < 1.6 && difficulty != BotDifficulty::Chill {
            if bot.left_grab.is_some() && bot.right_grab.is_some() {
                input.flags |= BMInputFlags::THROW;
            } else {
                input.flags |= BMInputFlags::GRAB_LEFT | BMInputFlags::GRAB_RIGHT;
            }
        } else if dist < 1.9 && act_tick {
            match difficulty {
                BotDifficulty::Chill => {
                    if phase_tick.is_multiple_of(24) {
                        input.flags |= BMInputFlags::SLAP;
                    }
                }
                BotDifficulty::Normal => {
                    if bot.dizzy >= 45.0 && bot.stamina >= 30.0 && phase_tick.is_multiple_of(12) {
                        input.flags |= BMInputFlags::BLOCK;
                    } else if ctx.mode != BMGameMode::PlushieKnockout
                        && bot.skill_cooldown <= 0.0
                        && bot.stamina >= 25.0
                        && phase_tick.is_multiple_of(35)
                    {
                        input.flags |= BMInputFlags::SKILL;
                    } else if phase_tick.is_multiple_of(20) && bot.stamina >= 30.0 {
                        input.flags |= BMInputFlags::DROPKICK;
                    } else if phase_tick.is_multiple_of(15) {
                        input.flags |= BMInputFlags::HEADBUTT;
                    } else {
                        input.flags |= BMInputFlags::SLAP;
                    }
                }
                BotDifficulty::Chaotic => {
                    if bot.dizzy >= 55.0
                        && bot.roll_cooldown <= 0.0
                        && bot.stamina >= 20.0
                        && phase_tick.is_multiple_of(8)
                    {
                        input.flags |= BMInputFlags::ROLL;
                    } else if bot.dizzy >= 40.0
                        && bot.stamina >= 25.0
                        && phase_tick.is_multiple_of(9)
                    {
                        input.flags |= BMInputFlags::BLOCK;
                    } else if ctx.mode != BMGameMode::PlushieKnockout
                        && bot.skill_cooldown <= 0.0
                        && bot.stamina >= 25.0
                        && phase_tick.is_multiple_of(18)
                    {
                        input.flags |= BMInputFlags::SKILL;
                    } else if phase_tick.is_multiple_of(10) && bot.stamina >= 30.0 {
                        input.flags |=
                            BMInputFlags::JUMP | BMInputFlags::DASH | BMInputFlags::DROPKICK;
                    } else if phase_tick.is_multiple_of(6) {
                        input.flags |= BMInputFlags::CHARGED_SLAP;
                    } else if phase_tick.is_multiple_of(4) {
                        input.flags |= BMInputFlags::HEADBUTT;
                    } else {
                        input.flags |= BMInputFlags::SLAP;
                    }
                }
            }
        } else if difficulty == BotDifficulty::Chaotic
            && dist > 2.8
            && dist < 5.5
            && bot.stamina > 50.0
            && phase_tick.is_multiple_of(12)
        {
            input.flags |= BMInputFlags::DASH;
        }
    }

    Some(input)
}
