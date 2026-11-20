use bm_protocol::{BMGameMode, BMMapId};
use bm_sim::{BMWorld, Vector3};
use uuid::Uuid;

#[test]
fn server_rewind_returns_historical_player_position() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::GummySpringBox,
        3,
        90.0,
        77,
        false,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "P1".into(),
            "bo".into(),
            false,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "P2".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    world
        .teleport_player(p1, Vector3::new(-2.0, 1.0, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();
    let tick_a = world.snapshot().tick;

    world
        .teleport_player(p1, Vector3::new(3.0, 1.0, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();
    let tick_b = world.snapshot().tick;

    let pos_a = world
        .rewind_player_position(p1, tick_a)
        .expect("tick_a should be in rewind history");
    let pos_b = world
        .rewind_player_position(p1, tick_b)
        .expect("tick_b should be in rewind history");

    assert!(
        pos_a.x < 0.0,
        "rewound tick_a position should be near -2.0, got {}",
        pos_a.x
    );
    assert!(
        pos_b.x > 1.0,
        "rewound tick_b position should be near +3.0, got {}",
        pos_b.x
    );
}
