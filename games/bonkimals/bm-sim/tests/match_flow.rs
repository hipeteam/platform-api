use bm_protocol::{BMMapId, BMPhase, BMPlayerState};
use bm_sim::*;
use uuid::Uuid;

fn spawn_two() -> (BMWorld, Uuid, Uuid) {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    (world, p1, p2)
}

fn advance(world: &mut BMWorld, n: usize) {
    for _ in 0..n {
        world.step(vec![]).unwrap();
    }
}

/// Finish the opening countdown and reach Scramble.
fn reach_scramble(world: &mut BMWorld) {
    advance(world, 190);
}

/// Force `victim` out of bounds so the other player takes the round.
fn drop_out(world: &mut BMWorld, victim: Uuid) {
    world
        .teleport_player(victim, Vector3::new(0.0, -15.0, 0.0))
        .unwrap();
    advance(world, 5);
}

#[test]
fn test_first_to_one_ends_after_single_round() {
    // win_target = 1 with max_rounds = 3: match must end after a single round,
    // proving First-to-N short-circuits the round cap.
    let (mut world, p1, p2) = spawn_two();
    world.set_win_target(1);

    reach_scramble(&mut world);
    drop_out(&mut world, p2); // p1 wins round 1
    advance(&mut world, 200); // RoundEnd resolves -> win_target reached

    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        BMPhase::MatchEnd,
        "match ends as soon as win_target is reached"
    );
    assert_eq!(
        snap.round_number, 2,
        "only one round was played (not max_rounds)"
    );
    assert_eq!(snap.players.get(&p1).unwrap().round_wins, 1);
    assert_eq!(snap.winner_id, Some(p1), "winner_id is the champion");
    assert_eq!(snap.podium.first().unwrap().player_id, p1);
    assert_eq!(snap.podium.first().unwrap().placement, 1);
}

#[test]
fn test_match_ends_at_max_rounds_cap() {
    // win_target unreachable => the round cap decides the winner.
    let (mut world, _p1, p2) = spawn_two();
    world.set_win_target(5);

    for _ in 0..3 {
        reach_scramble(&mut world);
        drop_out(&mut world, p2);
        advance(&mut world, 200);
    }

    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        BMPhase::MatchEnd,
        "match ends after max_rounds even if target not reached"
    );
    assert!(snap.winner_id.is_some(), "a winner is crowned at the cap");
}

#[test]
fn test_restart_match_resets_scores_and_phase() {
    let (mut world, p1, p2) = spawn_two();
    world.set_win_target(1);

    reach_scramble(&mut world);
    drop_out(&mut world, p2); // someone wins a round -> score/wins > 0
    let before = world.snapshot();
    let any_wins = before.players.values().any(|p| p.round_wins > 0);
    assert!(any_wins, "a round win should exist before rematch");

    world.restart_match().unwrap();
    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        BMPhase::Countdown,
        "rematch re-enters countdown"
    );
    assert_eq!(snap.round_number, 1, "round counter reset to 1");
    assert_eq!(snap.players.get(&p1).unwrap().round_wins, 0);
    assert_eq!(snap.players.get(&p1).unwrap().score, 0);
    assert_eq!(snap.players.get(&p2).unwrap().round_wins, 0);
    assert_eq!(snap.players.get(&p2).unwrap().score, 0);
    assert_eq!(snap.winner_id, None, "no winner during countdown");
    assert_ne!(
        snap.players.get(&p2).unwrap().state,
        BMPlayerState::Eliminated,
        "players revived for rematch"
    );
}

#[test]
fn test_win_target_defaults_to_max_rounds() {
    let world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 7);
    assert_eq!(
        world.win_target(),
        3,
        "default win_target follows max_rounds"
    );
    assert!(
        world.compute_podium().is_empty(),
        "no players => empty podium"
    );
}

#[test]
fn test_p2_bo3_90s_sudden_death_after_60s() {
    use bm_sim::compute_knockout_zone;

    let half = [6.0, 0.5, 4.0];
    // At 50s elapsed (40s remaining in a 90s round), safe zone is still full size
    let z_before = compute_knockout_zone(BMMapId::VelvetValley, half, 0.0, 90.0, 40.0);
    assert!(
        (z_before.max_x - 6.0).abs() < 0.01,
        "Before 60s elapsed, arena should not shrink yet (got {})",
        z_before.max_x
    );

    // At 75s elapsed (15s remaining in a 90s round), sudden death has shrunk safe zone
    let z_during = compute_knockout_zone(BMMapId::VelvetValley, half, 0.0, 90.0, 15.0);
    assert!(
        z_during.max_x < 5.0,
        "During sudden death (after 60s), arena must shrink (got {})",
        z_during.max_x
    );

    // Bo3: max_rounds = 3, win_target = 2 ends as soon as a player reaches 2 round wins
    let (mut world, p1, p2) = spawn_two();
    world.set_win_target(2);
    advance(&mut world, 200); // Countdown -> Scramble for round 1
    drop_out(&mut world, p2);
    advance(&mut world, 200);
    assert_ne!(
        world.snapshot().phase,
        BMPhase::MatchEnd,
        "1 win should not end Bo3"
    );
    advance(&mut world, 200); // Countdown -> Scramble for round 2
    drop_out(&mut world, p2);
    advance(&mut world, 200);
    assert_eq!(
        world.snapshot().phase,
        BMPhase::MatchEnd,
        "2 wins must end Bo3"
    );
    assert_eq!(world.snapshot().players[&p1].round_wins, 2);
}
