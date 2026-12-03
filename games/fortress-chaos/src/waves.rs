//! Wave definitions and scaling for Fortress Chaos.

use crate::protocol::EnemyKind;

/// A single enemy spawn entry: (delay_secs, kind, side_index).
/// side_index: 0=North, 1=South, 2=East, 3=West.
pub type SpawnEntry = (f32, EnemyKind, usize);

/// Base wave definitions (before player-count scaling).
/// Each wave is a list of spawn entries with delays in seconds.
pub fn wave_definitions() -> Vec<Vec<SpawnEntry>> {
    vec![
        // Wave 1: 6 Goblins
        vec![
            (0.0, EnemyKind::Goblin, 0),
            (1.5, EnemyKind::Goblin, 1),
            (3.0, EnemyKind::Goblin, 2),
            (4.5, EnemyKind::Goblin, 3),
            (6.0, EnemyKind::Goblin, 0),
            (7.5, EnemyKind::Goblin, 1),
        ],
        // Wave 2: 8 Goblins + 2 Orcs
        vec![
            (0.0, EnemyKind::Goblin, 0),
            (1.0, EnemyKind::Goblin, 2),
            (2.0, EnemyKind::Goblin, 1),
            (3.0, EnemyKind::Orc, 3),
            (4.0, EnemyKind::Goblin, 0),
            (5.0, EnemyKind::Goblin, 2),
            (6.0, EnemyKind::Goblin, 1),
            (7.0, EnemyKind::Goblin, 3),
            (8.0, EnemyKind::Orc, 0),
            (9.0, EnemyKind::Goblin, 2),
        ],
        // Wave 3: 10 Goblins + 3 Orcs + 2 Sappers
        vec![
            (0.0, EnemyKind::Goblin, 0),
            (0.8, EnemyKind::Goblin, 1),
            (1.6, EnemyKind::Goblin, 2),
            (2.4, EnemyKind::Goblin, 3),
            (3.2, EnemyKind::Sapper, 0),
            (4.0, EnemyKind::Orc, 1),
            (5.0, EnemyKind::Goblin, 2),
            (5.8, EnemyKind::Goblin, 3),
            (6.6, EnemyKind::Goblin, 0),
            (7.4, EnemyKind::Sapper, 2),
            (8.2, EnemyKind::Orc, 3),
            (9.0, EnemyKind::Goblin, 1),
            (9.8, EnemyKind::Goblin, 0),
            (10.6, EnemyKind::Orc, 2),
            (11.4, EnemyKind::Goblin, 3),
        ],
        // Wave 4: 12 Goblins + 4 Orcs + 3 Sappers
        vec![
            (0.0, EnemyKind::Goblin, 0),
            (0.7, EnemyKind::Goblin, 1),
            (1.4, EnemyKind::Goblin, 2),
            (2.1, EnemyKind::Goblin, 3),
            (2.8, EnemyKind::Orc, 0),
            (3.5, EnemyKind::Sapper, 1),
            (4.2, EnemyKind::Goblin, 2),
            (4.9, EnemyKind::Goblin, 3),
            (5.6, EnemyKind::Orc, 1),
            (6.3, EnemyKind::Goblin, 0),
            (7.0, EnemyKind::Sapper, 3),
            (7.7, EnemyKind::Goblin, 2),
            (8.4, EnemyKind::Goblin, 1),
            (9.1, EnemyKind::Orc, 2),
            (9.8, EnemyKind::Goblin, 3),
            (10.5, EnemyKind::Sapper, 0),
            (11.2, EnemyKind::Orc, 3),
            (11.9, EnemyKind::Goblin, 1),
            (12.6, EnemyKind::Goblin, 2),
        ],
        // Wave 5: 15 Goblins + 5 Orcs + 4 Sappers
        vec![
            (0.0, EnemyKind::Goblin, 0),
            (0.6, EnemyKind::Goblin, 1),
            (1.2, EnemyKind::Goblin, 2),
            (1.8, EnemyKind::Goblin, 3),
            (2.4, EnemyKind::Orc, 0),
            (3.0, EnemyKind::Sapper, 1),
            (3.6, EnemyKind::Goblin, 2),
            (4.2, EnemyKind::Goblin, 3),
            (4.8, EnemyKind::Orc, 1),
            (5.4, EnemyKind::Goblin, 0),
            (6.0, EnemyKind::Sapper, 3),
            (6.6, EnemyKind::Goblin, 2),
            (7.2, EnemyKind::Goblin, 1),
            (7.8, EnemyKind::Orc, 2),
            (8.4, EnemyKind::Goblin, 3),
            (9.0, EnemyKind::Sapper, 0),
            (9.6, EnemyKind::Orc, 3),
            (10.2, EnemyKind::Goblin, 1),
            (10.8, EnemyKind::Goblin, 2),
            (11.4, EnemyKind::Orc, 0),
            (12.0, EnemyKind::Goblin, 3),
            (12.6, EnemyKind::Sapper, 2),
            (13.2, EnemyKind::Orc, 1),
            (13.8, EnemyKind::Goblin, 0),
        ],
    ]
}

/// Scale a wave's spawn count by player count.
/// Formula: `0.7 + 0.3 * player_count` (2 players = 1.3x, 6 players = 2.5x).
pub fn scale_factor(player_count: usize) -> f32 {
    0.7 + 0.3 * player_count as f32
}

/// Generate the scaled spawn queue for a given wave and player count.
pub fn generate_spawn_queue(wave: u8, player_count: usize) -> Vec<SpawnEntry> {
    let defs = wave_definitions();
    let wave_idx = (wave as usize).saturating_sub(1).min(defs.len() - 1);
    let base = &defs[wave_idx];
    let factor = scale_factor(player_count);
    let scaled_count = (base.len() as f32 * factor).ceil() as usize;

    let mut queue = Vec::with_capacity(scaled_count);
    for i in 0..scaled_count {
        let entry = base[i % base.len()];
        // Slightly compress delays for larger counts to keep pace
        let delay = entry.0 * (base.len() as f32 / scaled_count as f32);
        queue.push((delay, entry.1, entry.2));
    }
    queue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_five_waves_exist() {
        let defs = wave_definitions();
        assert_eq!(defs.len(), 5);
    }

    #[test]
    fn test_wave_sizes_increase() {
        let defs = wave_definitions();
        for i in 1..defs.len() {
            assert!(
                defs[i].len() > defs[i - 1].len(),
                "Wave {} should have more enemies than Wave {}",
                i + 1,
                i
            );
        }
    }

    #[test]
    fn test_all_three_enemy_types_appear_from_wave_3() {
        let defs = wave_definitions();
        for wave in defs.iter().skip(2) {
            let kinds: Vec<EnemyKind> = wave.iter().map(|e| e.1).collect();
            assert!(kinds.contains(&EnemyKind::Goblin));
            assert!(kinds.contains(&EnemyKind::Orc));
            assert!(kinds.contains(&EnemyKind::Sapper));
        }
    }

    #[test]
    fn test_scale_factor_2_vs_6_players() {
        let f2 = scale_factor(2);
        let f6 = scale_factor(6);
        assert!((f2 - 1.3).abs() < 0.01);
        assert!((f6 - 2.5).abs() < 0.01);
        assert!(f6 > f2);
    }

    #[test]
    fn test_generate_spawn_queue_scales_with_players() {
        let q2 = generate_spawn_queue(1, 2);
        let q6 = generate_spawn_queue(1, 6);
        assert!(q6.len() > q2.len());
    }

    #[test]
    fn test_spawn_queue_delays_are_non_negative() {
        for wave in 1..=5u8 {
            let q = generate_spawn_queue(wave, 4);
            for (delay, _, _) in &q {
                assert!(*delay >= 0.0);
            }
        }
    }
}
