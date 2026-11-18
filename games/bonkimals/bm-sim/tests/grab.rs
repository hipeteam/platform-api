//! Grab / nearest-body-part tests.
//!
//! `BMWorld::try_grab` picks the closest of the target's `head`, `left_arm`,
//! `right_arm` or `torso` and welds it to the grabber with a fixed joint. The
//! rig is built at deterministic offsets from the torso, so placing the two
//! torsos at known positions lets us predict which part must win — no physics
//! stepping required (the rig is still at its build pose).

use bm_protocol::{BMInputFlags, BMMapId, BMPlayerState, ClientInput};
use bm_sim::*;
use uuid::Uuid;

/// Rig offsets relative to the torso, mirrored from `RigBuilder::create`.
fn head_offset() -> Vector3<f32> {
    Vector3::new(0.0, 0.9, 0.0)
}
fn left_arm_offset() -> Vector3<f32> {
    Vector3::new(-0.6, 0.3, 0.0)
}
fn right_arm_offset() -> Vector3<f32> {
    Vector3::new(0.6, 0.3, 0.0)
}

fn world_with(a_pos: Vector3<f32>, b_pos: Vector3<f32>) -> (BMWorld, Uuid, Uuid) {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    world
        .add_player(a, "Grabber".into(), "bo".into(), true, a_pos)
        .unwrap();
    world
        .add_player(b, "Victim".into(), "miu".into(), false, b_pos)
        .unwrap();
    (world, a, b)
}

fn grab_input(player_id: Uuid) -> ClientInput {
    let mut i = ClientInput::new(player_id, 0, 0);
    i.flags = BMInputFlags::GRAB;
    i
}

fn assert_grabbed(world: &BMWorld, grabber: Uuid, victim: Uuid, expected_part: &str) {
    assert_eq!(
        world.grab_part_label(grabber),
        Some(expected_part),
        "grab should latch onto the nearest part ({expected_part})"
    );
    let snap = world.snapshot();
    assert_eq!(
        snap.players.get(&grabber).unwrap().state,
        BMPlayerState::Grabbing,
        "grabber enters Grabbing"
    );
    assert_eq!(
        snap.players.get(&victim).unwrap().state,
        BMPlayerState::Tumbling,
        "victim is pulled into Tumbling"
    );
    assert_eq!(
        world.grab_part_label(victim),
        None,
        "the victim is not the one grabbing"
    );
}

#[test]
fn grab_latches_onto_head_when_head_is_nearest() {
    let b_pos = Vector3::new(4.0, 1.0, 0.0);
    let (mut world, a, b) = world_with(b_pos + head_offset(), b_pos);

    world.process_input(a, &grab_input(a)).unwrap();

    assert_grabbed(&world, a, b, "head");
}

#[test]
fn grab_latches_onto_left_arm_when_left_arm_is_nearest() {
    let b_pos = Vector3::new(4.0, 1.0, 0.0);
    let (mut world, a, b) = world_with(b_pos + left_arm_offset(), b_pos);

    world.process_input(a, &grab_input(a)).unwrap();

    assert_grabbed(&world, a, b, "left_arm");
}

#[test]
fn grab_latches_onto_right_arm_when_right_arm_is_nearest() {
    let b_pos = Vector3::new(4.0, 1.0, 0.0);
    let (mut world, a, b) = world_with(b_pos + right_arm_offset(), b_pos);

    world.process_input(a, &grab_input(a)).unwrap();

    assert_grabbed(&world, a, b, "right_arm");
}

#[test]
fn grab_latches_onto_torso_when_torso_is_nearest() {
    let b_pos = Vector3::new(4.0, 1.0, 0.0);
    // 0.8 below the torso: closer to the torso (0.8) than to the feet-less
    // candidate set (head 1.7, arms ~1.25).
    let (mut world, a, b) = world_with(b_pos + Vector3::new(0.0, -0.8, 0.0), b_pos);

    world.process_input(a, &grab_input(a)).unwrap();

    assert_grabbed(&world, a, b, "torso");
}

#[test]
fn grab_does_nothing_when_no_target_in_range() {
    let (mut world, a, _b) = world_with(Vector3::new(4.0, 1.0, 0.0), Vector3::new(4.0, 1.0, 3.0));

    world.process_input(a, &grab_input(a)).unwrap();

    assert_eq!(world.grab_part_label(a), None, "no joint without a target");
    let snap = world.snapshot();
    assert_eq!(
        snap.players.get(&a).unwrap().state,
        BMPlayerState::Idle,
        "grabber stays idle when nothing is grabbable"
    );
}

#[test]
fn grab_ignores_a_stunned_grabber() {
    let b_pos = Vector3::new(4.0, 1.0, 0.0);
    let (mut world, a, b) = world_with(b_pos + head_offset(), b_pos);

    // Stun the grabber via a whiffed self-slap is awkward; instead grab once,
    // then confirm the victim cannot immediately re-grab while tumbling.
    world.process_input(a, &grab_input(a)).unwrap();
    assert_eq!(world.grab_part_label(a), Some("head"));

    // The victim is now Tumbling + stunned; its own GRAB input must be ignored.
    world.process_input(b, &grab_input(b)).unwrap();
    assert_eq!(
        world.grab_part_label(b),
        None,
        "a stunned player cannot start a grab"
    );
}
