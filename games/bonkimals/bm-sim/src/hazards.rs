use std::collections::BTreeMap;

use bm_protocol::BMPlayerState;
use nalgebra::{UnitQuaternion, Vector3};
use rapier3d::prelude::*;
use uuid::Uuid;

use crate::ragdoll::{
    apply_rig_impulse, arena_collision_groups, default_target_muscle_strength, PlayerPhysics,
};
use crate::{HazardPhysics, MapArenaConfig, MapHazardConfig, FIXED_TIMESTEP};

pub fn build_hazard_physics(
    hazard_id: Uuid,
    h: &MapHazardConfig,
    arena: &MapArenaConfig,
    floor_handle: RigidBodyHandle,
    floor_collider_handle: ColliderHandle,
    rigid_body_set: &mut RigidBodySet,
    collider_set: &mut ColliderSet,
) -> HazardPhysics {
    let pos = Vector3::new(h.position[0], h.position[1], h.position[2]);
    let half = Vector3::new(
        arena.half_extents[0],
        arena.half_extents[1],
        arena.half_extents[2],
    );
    let floor_center = Vector3::new(0.0, arena.floor_y - half.y, 0.0);

    match h.hazard_type.as_str() {
        "moving_lid" => {
            let lid_half = Vector3::new(0.9, 0.25, 0.9);
            let body = RigidBodyBuilder::kinematic_position_based()
                .translation(pos)
                .build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(lid_half.x, lid_half.y, lid_half.z)
                .friction(0.6)
                .restitution(0.2)
                .sensor(false)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: lid_half * 2.0,
                active: true,
                timer: 0.0,
                params: h.params.clone(),
            }
        }
        "tilt_platform" => HazardPhysics {
            id: hazard_id,
            hazard_type: h.hazard_type.clone(),
            body_handle: Some(floor_handle),
            collider_handle: Some(floor_collider_handle),
            origin: floor_center,
            position: floor_center,
            rotation: UnitQuaternion::identity(),
            scale: half * 2.0,
            active: true,
            timer: 0.0,
            params: h.params.clone(),
        },
        "conveyor_belt" => {
            let hx = h.params["half_extents"][0].as_f64().unwrap_or(2.0) as f32;
            let hy = h.params["half_extents"][1].as_f64().unwrap_or(0.12) as f32;
            let hz = h.params["half_extents"][2].as_f64().unwrap_or(1.1) as f32;
            let body = RigidBodyBuilder::kinematic_position_based()
                .translation(pos)
                .build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(hx, hy, hz)
                .friction(0.75)
                .restitution(0.05)
                .sensor(false)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: Vector3::new(hx * 2.0, hy * 2.0, hz * 2.0),
                active: true,
                timer: 0.0,
                params: h.params.clone(),
            }
        }
        "toy_train" => {
            let hx = h.params["half_extents"][0].as_f64().unwrap_or(1.4) as f32;
            let hy = h.params["half_extents"][1].as_f64().unwrap_or(0.7) as f32;
            let hz = h.params["half_extents"][2].as_f64().unwrap_or(0.8) as f32;
            let body = RigidBodyBuilder::kinematic_position_based()
                .translation(pos)
                .build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(hx, hy, hz)
                .friction(0.4)
                .restitution(0.5)
                .sensor(false)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            let mut params = h.params.clone();
            if let Some(obj) = params.as_object_mut() {
                obj.entry("warning").or_insert(serde_json::json!(false));
            }
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: Vector3::new(hx * 2.0, hy * 2.0, hz * 2.0),
                active: false,
                timer: 0.0,
                params,
            }
        }
        "wave_surge" => {
            let body = RigidBodyBuilder::kinematic_position_based()
                .translation(pos)
                .build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(half.x + 2.0, 0.25, half.z + 2.0)
                .sensor(true)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: Vector3::new((half.x + 2.0) * 2.0, 0.5, (half.z + 2.0) * 2.0),
                active: true,
                timer: 0.0,
                params: h.params.clone(),
            }
        }
        "wind_fan" => {
            let body = RigidBodyBuilder::kinematic_position_based()
                .translation(pos)
                .build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(0.5, 0.7, 0.5)
                .sensor(false)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: Vector3::new(1.0, 1.4, 1.0),
                active: true,
                timer: 0.0,
                params: h.params.clone(),
            }
        }
        "trapdoor" => {
            let hx = h.params["half_extents"][0].as_f64().unwrap_or(1.1) as f32;
            let hy = h.params["half_extents"][1].as_f64().unwrap_or(0.15) as f32;
            let hz = h.params["half_extents"][2].as_f64().unwrap_or(1.1) as f32;
            let body = RigidBodyBuilder::kinematic_position_based()
                .translation(pos)
                .build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(hx, hy, hz)
                .friction(0.5)
                .restitution(0.1)
                .sensor(false)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: Vector3::new(hx * 2.0, hy * 2.0, hz * 2.0),
                active: true,
                timer: 0.0,
                params: h.params.clone(),
            }
        }
        _ => {
            let body = RigidBodyBuilder::fixed().translation(pos).build();
            let handle = rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(0.5, 0.5, 0.5)
                .sensor(true)
                .collision_groups(arena_collision_groups())
                .build();
            let collider_handle = collider_set.insert_with_parent(collider, handle, rigid_body_set);
            HazardPhysics {
                id: hazard_id,
                hazard_type: h.hazard_type.clone(),
                body_handle: Some(handle),
                collider_handle: Some(collider_handle),
                origin: pos,
                position: pos,
                rotation: UnitQuaternion::identity(),
                scale: Vector3::new(1.0, 1.0, 1.0),
                active: true,
                timer: 0.0,
                params: h.params.clone(),
            }
        }
    }
}

pub fn step_hazards(
    hazards: &mut BTreeMap<Uuid, HazardPhysics>,
    players: &mut BTreeMap<Uuid, PlayerPhysics>,
    arena: &MapArenaConfig,
    arena_floor_body: Option<RigidBodyHandle>,
    rigid_body_set: &mut RigidBodySet,
    collider_set: &mut ColliderSet,
) {
    let hazard_ids: Vec<Uuid> = hazards.keys().copied().collect();
    for hazard_id in hazard_ids {
        let Some(hazard) = hazards.get_mut(&hazard_id) else {
            continue;
        };
        hazard.timer += FIXED_TIMESTEP;

        match hazard.hazard_type.as_str() {
            "steamer" => {
                let interval = hazard.params["steam_interval"].as_f64().unwrap_or(3.0) as f32;
                if hazard.timer >= interval {
                    hazard.timer = 0.0;
                    let force = hazard.params["steam_force"].as_f64().unwrap_or(15.0) as f32;
                    let radius = hazard.params["radius"].as_f64().unwrap_or(2.0) as f32;
                    let hazard_pos = hazard.position;

                    for player in players.values_mut() {
                        if player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                        {
                            continue;
                        }
                        if let Some(target_body) = rigid_body_set.get(player.rig.pelvis) {
                            let dist = (target_body.translation() - hazard_pos).magnitude();
                            if dist < radius && dist > 0.1 {
                                let dir = (target_body.translation() - hazard_pos).normalize();
                                let impulse = dir * force + Vector3::new(0.0, force * 0.5, 0.0);
                                apply_rig_impulse(
                                    &player.rig,
                                    rigid_body_set,
                                    impulse * 0.55,
                                    0.45,
                                );
                                player.state = BMPlayerState::Tumbling;
                                player.stun_timer = 0.3;
                                player.muscle_strength =
                                    default_target_muscle_strength(BMPlayerState::Tumbling);
                            }
                        }
                    }
                }
            }
            "moving_lid" => {
                if let Some(body_handle) = hazard.body_handle {
                    let range = hazard.params["move_range"].as_f64().unwrap_or(2.0) as f32;
                    let speed = hazard.params["move_speed"].as_f64().unwrap_or(1.0) as f32;
                    let x = hazard.origin.x + (hazard.timer * speed).sin() * range;
                    let z = hazard.origin.z + (hazard.timer * speed * 0.7).cos() * range;
                    let next_pos = Vector3::new(x, hazard.origin.y, z);
                    if let Some(body_mut) = rigid_body_set.get_mut(body_handle) {
                        body_mut.set_next_kinematic_translation(next_pos);
                    }
                    hazard.position = next_pos;
                }
            }
            "tilt_platform" => {
                let angle = hazard.params["tilt_angle"].as_f64().unwrap_or(0.26) as f32;
                let period = hazard.params["tilt_period"].as_f64().unwrap_or(3.0) as f32;
                let tilt_x = (hazard.timer * 2.0 * std::f32::consts::PI / period).sin() * angle;
                let tilt_z =
                    (hazard.timer * 2.0 * std::f32::consts::PI / period * 0.7).sin() * angle;
                let rotation = UnitQuaternion::from_euler_angles(tilt_x, 0.0, tilt_z);
                if let Some(body_handle) = hazard.body_handle.or(arena_floor_body) {
                    if let Some(body_mut) = rigid_body_set.get_mut(body_handle) {
                        body_mut.set_next_kinematic_rotation(rotation);
                    }
                }
                hazard.rotation = rotation;
            }
            "conveyor_belt" => {
                let dir_x = hazard.params["direction"][0].as_f64().unwrap_or(1.0) as f32;
                let dir_z = hazard.params["direction"][2].as_f64().unwrap_or(0.0) as f32;
                let speed = hazard.params["speed"].as_f64().unwrap_or(4.0) as f32;
                let dir = Vector3::new(dir_x, 0.0, dir_z);
                let dir = if dir.magnitude_squared() > 1e-4 {
                    dir.normalize()
                } else {
                    Vector3::new(1.0, 0.0, 0.0)
                };
                let hx = hazard.scale.x * 0.5 + 0.25;
                let hz = hazard.scale.z * 0.5 + 0.25;
                for player in players.values() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                        || !player.is_grounded
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        let p = *pb.translation();
                        if (p.x - hazard.position.x).abs() <= hx
                            && (p.z - hazard.position.z).abs() <= hz
                            && (p.y - hazard.position.y).abs() <= 1.5
                        {
                            apply_rig_impulse(
                                &player.rig,
                                rigid_body_set,
                                dir * speed * FIXED_TIMESTEP * 6.0,
                                0.25,
                            );
                        }
                    }
                }
            }
            "toy_train" => {
                let period = hazard.params["period"].as_f64().unwrap_or(8.0) as f32;
                let warning_secs = hazard.params["warning_secs"].as_f64().unwrap_or(2.0) as f32;
                let cross_secs = 2.0f32;
                let phase = hazard.timer % period.max(4.5);
                let warn_start = (period - cross_secs - warning_secs).max(0.5);
                let cross_start = period - cross_secs;

                let half_x = arena.half_extents[0] + 4.0;
                let (is_warning, is_crossing, next_x) = if phase >= cross_start {
                    let u = ((phase - cross_start) / cross_secs).clamp(0.0, 1.0);
                    (false, true, -half_x + u * (half_x * 2.0))
                } else if phase >= warn_start {
                    (true, false, -half_x - 1.5)
                } else {
                    (false, false, -half_x - 4.0)
                };

                let next_pos = Vector3::new(next_x, hazard.origin.y, hazard.origin.z);
                if let Some(body_handle) = hazard.body_handle {
                    if let Some(body_mut) = rigid_body_set.get_mut(body_handle) {
                        body_mut.set_next_kinematic_translation(next_pos);
                    }
                }
                hazard.position = next_pos;
                hazard.active = is_crossing;
                if let Some(obj) = hazard.params.as_object_mut() {
                    obj.insert("warning".into(), serde_json::json!(is_warning));
                }

                if is_crossing {
                    let hx = hazard.scale.x * 0.5 + 0.45;
                    let hz = hazard.scale.z * 0.5 + 0.45;
                    for player in players.values_mut() {
                        if player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                        {
                            continue;
                        }
                        if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                            let p = *pb.translation();
                            if (p.x - next_pos.x).abs() <= hx
                                && (p.z - next_pos.z).abs() <= hz
                                && (p.y - next_pos.y).abs() <= 1.6
                            {
                                let side_z = if p.z >= next_pos.z { 1.0 } else { -1.0 };
                                let impulse = Vector3::new(10.0, 6.0, side_z * 9.0);
                                apply_rig_impulse(&player.rig, rigid_body_set, impulse * 0.5, 0.6);
                                player.state = BMPlayerState::Ragdoll;
                                player.stun_timer = player.stun_timer.max(1.0);
                                player.dizzy = (player.dizzy + 40.0).min(100.0);
                                player.dizzy_decay_delay = 1.0;
                                player.muscle_strength = 0.0;
                            }
                        }
                    }
                }
            }
            "wave_surge" => {
                let min_y = hazard.params["min_y"].as_f64().unwrap_or(-1.5) as f32;
                let max_y = hazard.params["max_y"].as_f64().unwrap_or(0.25) as f32;
                let period = hazard.params["period"].as_f64().unwrap_or(7.0) as f32;
                let push_force = hazard.params["push_force"].as_f64().unwrap_or(11.0) as f32;
                let dir_x = hazard.params["direction"][0].as_f64().unwrap_or(1.0) as f32;
                let dir_z = hazard.params["direction"][2].as_f64().unwrap_or(0.0) as f32;

                let s =
                    ((hazard.timer * std::f32::consts::TAU / period.max(1.0)).sin() + 1.0) * 0.5;
                let cur_y = min_y + (max_y - min_y) * s;
                let next_pos = Vector3::new(hazard.origin.x, cur_y, hazard.origin.z);
                if let Some(body_handle) = hazard.body_handle {
                    if let Some(body_mut) = rigid_body_set.get_mut(body_handle) {
                        body_mut.set_next_kinematic_translation(next_pos);
                    }
                }
                hazard.position = next_pos;

                if cur_y >= arena.floor_y - 0.15 {
                    let dir = Vector3::new(dir_x, 0.0, dir_z);
                    let dir = if dir.magnitude_squared() > 1e-4 {
                        dir.normalize()
                    } else {
                        Vector3::new(1.0, 0.0, 0.0)
                    };
                    for player in players.values() {
                        if player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                        {
                            continue;
                        }
                        if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                            if pb.translation().y <= cur_y + 1.1 {
                                apply_rig_impulse(
                                    &player.rig,
                                    rigid_body_set,
                                    dir * push_force * FIXED_TIMESTEP * 0.35,
                                    0.3,
                                );
                            }
                        }
                    }
                }
            }
            "wind_fan" => {
                let dir_x = hazard.params["direction"][0].as_f64().unwrap_or(1.0) as f32;
                let dir_z = hazard.params["direction"][2].as_f64().unwrap_or(0.0) as f32;
                let force = hazard.params["force"].as_f64().unwrap_or(12.0) as f32;
                let range = hazard.params["range"].as_f64().unwrap_or(7.0) as f32;
                let radius = hazard.params["radius"].as_f64().unwrap_or(2.2) as f32;
                let dir = Vector3::new(dir_x, 0.0, dir_z);
                let dir = if dir.magnitude_squared() > 1e-4 {
                    dir.normalize()
                } else {
                    Vector3::new(1.0, 0.0, 0.0)
                };

                for player in players.values() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        let delta = *pb.translation() - hazard.position;
                        let along = delta.dot(&dir);
                        let perp = (Vector3::new(delta.x, 0.0, delta.z) - dir * along).magnitude();
                        if along > 0.0 && along <= range && perp <= radius {
                            let falloff = 1.0 - (along / range) * 0.4;
                            apply_rig_impulse(
                                &player.rig,
                                rigid_body_set,
                                dir * (force * falloff * FIXED_TIMESTEP * 4.0),
                                0.3,
                            );
                        }
                    }
                }
            }
            "trapdoor" => {
                let interval = hazard.params["open_interval"].as_f64().unwrap_or(5.0) as f32;
                let open_dur = hazard.params["open_duration"].as_f64().unwrap_or(2.0) as f32;
                let cycle = hazard.timer % interval.max(2.5);
                let is_open = cycle >= (interval - open_dur).max(0.5);
                hazard.active = !is_open;
                let next_pos = if is_open {
                    hazard.origin + Vector3::new(0.0, -3.5, 0.0)
                } else {
                    hazard.origin
                };
                let next_rot = if is_open {
                    UnitQuaternion::from_euler_angles(1.4, 0.0, 0.0)
                } else {
                    UnitQuaternion::identity()
                };
                if let Some(body_handle) = hazard.body_handle {
                    if let Some(body_mut) = rigid_body_set.get_mut(body_handle) {
                        body_mut.set_next_kinematic_translation(next_pos);
                        body_mut.set_next_kinematic_rotation(next_rot);
                    }
                }
                if let Some(ch) = hazard.collider_handle {
                    if let Some(col) = collider_set.get_mut(ch) {
                        col.set_collision_groups(if is_open {
                            InteractionGroups::none()
                        } else {
                            arena_collision_groups()
                        });
                    }
                }
                hazard.position = next_pos;
                hazard.rotation = next_rot;
            }
            "laser" => {
                let interval = hazard.params["interval"].as_f64().unwrap_or(4.0) as f32;
                let active_dur = hazard.params["active_duration"].as_f64().unwrap_or(1.5) as f32;
                let length = hazard.params["length"].as_f64().unwrap_or(6.0) as f32;
                let radius = hazard.params["radius"].as_f64().unwrap_or(0.6) as f32;
                let dizzy = hazard.params["dizzy"].as_f64().unwrap_or(45.0) as f32;
                let cycle = hazard.timer % interval.max(1.0);
                hazard.active = cycle < active_dur;
                if hazard.active {
                    let yaw = hazard.timer * 0.9;
                    let dir = Vector3::new(yaw.cos(), 0.0, yaw.sin());
                    hazard.rotation = UnitQuaternion::from_euler_angles(0.0, yaw, 0.0);
                    for player in players.values_mut() {
                        if player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                        {
                            continue;
                        }
                        if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                            let delta = *pb.translation() - hazard.position;
                            let along = delta.dot(&dir);
                            let perp =
                                (Vector3::new(delta.x, 0.0, delta.z) - dir * along).magnitude();
                            if along >= 0.0 && along <= length && perp <= radius {
                                player.dizzy =
                                    (player.dizzy + dizzy * FIXED_TIMESTEP * 4.0).min(100.0);
                                apply_rig_impulse(
                                    &player.rig,
                                    rigid_body_set,
                                    Vector3::new(-dir.z, 0.6, dir.x) * 4.5,
                                    0.3,
                                );
                            }
                        }
                    }
                }
            }
            "crusher" => {
                let period = hazard.params["period"].as_f64().unwrap_or(3.5) as f32;
                let drop_height = hazard.params["drop_height"].as_f64().unwrap_or(3.0) as f32;
                let radius = hazard.params["radius"].as_f64().unwrap_or(1.2) as f32;
                let phase = (hazard.timer % period.max(1.0)) / period.max(1.0);
                let y_offset = if phase < 0.7 {
                    drop_height
                } else if phase < 0.85 {
                    drop_height * (1.0 - (phase - 0.7) / 0.15)
                } else {
                    0.0
                };
                let slamming = (0.7..0.9).contains(&phase);
                hazard.active = slamming;
                hazard.position = hazard.origin + Vector3::new(0.0, y_offset, 0.0);
                if slamming {
                    for player in players.values_mut() {
                        if player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                        {
                            continue;
                        }
                        if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                            let p = *pb.translation();
                            let horiz = ((p.x - hazard.origin.x).powi(2)
                                + (p.z - hazard.origin.z).powi(2))
                            .sqrt();
                            if horiz <= radius && p.y <= hazard.position.y + 0.6 {
                                player.dizzy =
                                    (player.dizzy + 60.0 * FIXED_TIMESTEP * 5.0).min(100.0);
                                apply_rig_impulse(
                                    &player.rig,
                                    rigid_body_set,
                                    Vector3::new(0.0, -6.0, 0.0),
                                    0.3,
                                );
                            }
                        }
                    }
                }
            }
            "pendulum" => {
                let length = hazard.params["length"].as_f64().unwrap_or(3.5) as f32;
                let max_angle = hazard.params["max_angle"].as_f64().unwrap_or(0.9) as f32;
                let speed = hazard.params["speed"].as_f64().unwrap_or(2.2) as f32;
                let radius = hazard.params["radius"].as_f64().unwrap_or(0.9) as f32;
                let knockback = hazard.params["knockback"].as_f64().unwrap_or(10.0) as f32;
                let angle = (hazard.timer * speed).sin() * max_angle;
                let ang_vel = (hazard.timer * speed).cos() * max_angle * speed;
                hazard.position =
                    hazard.origin + Vector3::new(angle.sin() * length, -angle.cos() * length, 0.0);
                hazard.rotation = UnitQuaternion::from_euler_angles(0.0, 0.0, angle);
                hazard.active = true;
                for player in players.values_mut() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        if (*pb.translation() - hazard.position).magnitude() <= radius {
                            let push_dir = Vector3::new(ang_vel.signum(), 0.4, 0.0).normalize();
                            apply_rig_impulse(
                                &player.rig,
                                rigid_body_set,
                                push_dir * knockback * FIXED_TIMESTEP * 8.0,
                                0.3,
                            );
                        }
                    }
                }
            }
            "rotating_blade" => {
                let angular_speed = hazard.params["angular_speed"].as_f64().unwrap_or(2.4) as f32;
                let length = hazard.params["length"].as_f64().unwrap_or(4.0) as f32;
                let knockback = hazard.params["knockback"].as_f64().unwrap_or(11.0) as f32;
                let yaw = hazard.timer * angular_speed;
                let dir = Vector3::new(yaw.cos(), 0.0, yaw.sin());
                hazard.rotation = UnitQuaternion::from_euler_angles(0.0, yaw, 0.0);
                hazard.active = true;
                for player in players.values_mut() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        let delta = *pb.translation() - hazard.position;
                        let along = delta.dot(&dir);
                        let perp = (Vector3::new(delta.x, 0.0, delta.z) - dir * along).magnitude();
                        if along.abs() <= length && perp <= 0.65 && delta.y.abs() <= 1.0 {
                            let tangent = Vector3::new(-dir.z, 0.45, dir.x).normalize();
                            apply_rig_impulse(
                                &player.rig,
                                rigid_body_set,
                                tangent * knockback * FIXED_TIMESTEP * 6.0,
                                0.3,
                            );
                        }
                    }
                }
            }
            "fire" => {
                let radius = hazard.params["radius"].as_f64().unwrap_or(1.5) as f32;
                let dizzy_rate = hazard.params["dizzy_per_sec"].as_f64().unwrap_or(35.0) as f32;
                let lift = hazard.params["lift_force"].as_f64().unwrap_or(8.0) as f32;
                hazard.active = true;
                for player in players.values_mut() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        let p = *pb.translation();
                        let dist = ((p.x - hazard.position.x).powi(2)
                            + (p.z - hazard.position.z).powi(2))
                        .sqrt();
                        if dist <= radius {
                            player.dizzy = (player.dizzy + dizzy_rate * FIXED_TIMESTEP).min(100.0);
                            apply_rig_impulse(
                                &player.rig,
                                rigid_body_set,
                                Vector3::new(0.0, lift * FIXED_TIMESTEP * 4.0, 0.0),
                                0.3,
                            );
                        }
                    }
                }
            }
            "oil_slick" => {
                let radius = hazard.params["radius"].as_f64().unwrap_or(2.2) as f32;
                let slip_boost = hazard.params["slip_boost"].as_f64().unwrap_or(3.5) as f32;
                hazard.active = true;
                for player in players.values() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        let p = *pb.translation();
                        let dist = ((p.x - hazard.position.x).powi(2)
                            + (p.z - hazard.position.z).powi(2))
                        .sqrt();
                        if dist <= radius {
                            let vel = *pb.linvel();
                            let horiz = Vector3::new(vel.x, 0.0, vel.z);
                            if horiz.magnitude_squared() > 0.04 {
                                apply_rig_impulse(
                                    &player.rig,
                                    rigid_body_set,
                                    horiz.normalize() * slip_boost * FIXED_TIMESTEP * 3.0,
                                    0.3,
                                );
                            }
                        }
                    }
                }
            }
            "trampoline" => {
                let radius = hazard.params["radius"].as_f64().unwrap_or(1.4) as f32;
                let bounce_impulse =
                    hazard.params["bounce_impulse"].as_f64().unwrap_or(18.0) as f32;
                hazard.active = true;
                for player in players.values() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                    {
                        continue;
                    }
                    if let Some(pb) = rigid_body_set.get(player.rig.pelvis) {
                        let p = *pb.translation();
                        let dist = ((p.x - hazard.position.x).powi(2)
                            + (p.z - hazard.position.z).powi(2))
                        .sqrt();
                        if dist <= radius && (p.y - hazard.position.y).abs() <= 1.2 {
                            apply_rig_impulse(
                                &player.rig,
                                rigid_body_set,
                                Vector3::new(0.0, bounce_impulse * FIXED_TIMESTEP * 8.0, 0.0),
                                0.3,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
