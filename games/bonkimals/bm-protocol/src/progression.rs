use serde::{Deserialize, Serialize};

pub const EMOTE_WHEEL_SLOTS: usize = 12;
pub const BATTLE_PASS_MAX_TIER: u32 = 100;
pub const XP_PER_TIER: u32 = 1000;

/// Phase 7.1: Base physics/combat stat profile per plushie species.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlushieStats {
    pub move_speed_mult: f32,
    pub mass_mult: f32,
    pub max_stamina: f32,
    pub punch_power_mult: f32,
}

pub fn plushie_base_stats(species: &str) -> PlushieStats {
    match species {
        "bo" => PlushieStats {
            move_speed_mult: 1.0,
            mass_mult: 1.0,
            max_stamina: 100.0,
            punch_power_mult: 1.05,
        },
        "miu" => PlushieStats {
            move_speed_mult: 1.08,
            mass_mult: 0.92,
            max_stamina: 105.0,
            punch_power_mult: 0.96,
        },
        "mochi" => PlushieStats {
            move_speed_mult: 0.96,
            mass_mult: 1.08,
            max_stamina: 100.0,
            punch_power_mult: 1.06,
        },
        "bep" => PlushieStats {
            move_speed_mult: 0.92,
            mass_mult: 1.15,
            max_stamina: 95.0,
            punch_power_mult: 1.12,
        },
        "com" => PlushieStats {
            move_speed_mult: 1.05,
            mass_mult: 0.95,
            max_stamina: 110.0,
            punch_power_mult: 0.98,
        },
        "bong" => PlushieStats {
            move_speed_mult: 1.02,
            mass_mult: 0.98,
            max_stamina: 105.0,
            punch_power_mult: 1.02,
        },
        "hatde" => PlushieStats {
            move_speed_mult: 1.10,
            mass_mult: 0.90,
            max_stamina: 112.0,
            punch_power_mult: 0.94,
        },
        "bu" => PlushieStats {
            move_speed_mult: 0.95,
            mass_mult: 1.12,
            max_stamina: 100.0,
            punch_power_mult: 1.10,
        },
        _ => PlushieStats {
            move_speed_mult: 1.0,
            mass_mult: 1.0,
            max_stamina: 100.0,
            punch_power_mult: 1.0,
        },
    }
}

/// Phase 7.2: Costume System (Head/Eyes/Neck/Back/Body + Rarity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CosmeticSlot {
    Head,
    Eyes,
    Neck,
    Back,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CosmeticRarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CostumeLoadout {
    pub head: Option<String>,
    pub eyes: Option<String>,
    pub neck: Option<String>,
    pub back: Option<String>,
    pub body_color: Option<String>,
}

/// Phase 7.3: 12-Slot Emote Wheel Loadout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteWheelLoadout {
    pub slots: Vec<Option<String>>,
}

impl Default for EmoteWheelLoadout {
    fn default() -> Self {
        let mut slots = vec![None; EMOTE_WHEEL_SLOTS];
        let defaults = [
            "emote_1",
            "emote_2",
            "emote_3",
            "emote_4",
            "emote_5",
            "emote_6",
            "celebrate_1",
            "celebrate_2",
            "celebrate_3",
        ];
        for (i, id) in defaults.iter().enumerate() {
            slots[i] = Some((*id).to_string());
        }
        Self { slots }
    }
}

/// Phase 7.4: Seasonal Battle Pass (100 Tiers, Free + Premium).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BattlePassProgress {
    pub season_id: String,
    pub total_xp: u32,
    pub premium_unlocked: bool,
    pub claimed_free_tiers: Vec<u32>,
    pub claimed_premium_tiers: Vec<u32>,
}

impl BattlePassProgress {
    pub fn current_tier(&self) -> u32 {
        (self.total_xp / XP_PER_TIER).min(BATTLE_PASS_MAX_TIER)
    }

    pub fn add_xp(&mut self, amount: u32) -> u32 {
        self.total_xp = self
            .total_xp
            .saturating_add(amount)
            .min(BATTLE_PASS_MAX_TIER * XP_PER_TIER);
        self.current_tier()
    }
}

/// Phase 7.5: Currency Wallet + Daily/Weekly Challenges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlayerWallet {
    pub coins: u64,
    pub gems: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyChallenge {
    pub id: String,
    pub title: String,
    pub progress: u32,
    pub target: u32,
    pub reward_coins: u32,
    pub claimed: bool,
}

impl DailyChallenge {
    pub fn is_complete(&self) -> bool {
        self.progress >= self.target
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plushie_roster_stats_are_balanced() {
        for sp in ["bo", "miu", "mochi", "bep", "com", "bong", "hatde", "bu"] {
            let s = plushie_base_stats(sp);
            assert!((0.85..=1.15).contains(&s.move_speed_mult));
            assert!((0.85..=1.20).contains(&s.mass_mult));
            assert!((90.0..=120.0).contains(&s.max_stamina));
            assert!((0.90..=1.15).contains(&s.punch_power_mult));
        }
    }

    #[test]
    fn emote_wheel_has_12_slots() {
        let wheel = EmoteWheelLoadout::default();
        assert_eq!(wheel.slots.len(), EMOTE_WHEEL_SLOTS);
        assert_eq!(wheel.slots[0].as_deref(), Some("emote_1"));
    }

    #[test]
    fn battle_pass_caps_at_tier_100() {
        let mut bp = BattlePassProgress {
            season_id: "s1_plushie_party".into(),
            ..Default::default()
        };
        assert_eq!(bp.current_tier(), 0);
        assert_eq!(bp.add_xp(2500), 2);
        assert_eq!(bp.add_xp(500_000), BATTLE_PASS_MAX_TIER);
    }

    #[test]
    fn daily_challenge_completion_check() {
        let c = DailyChallenge {
            id: "ko_3".into(),
            title: "Knock out 3 rivals".into(),
            progress: 3,
            target: 3,
            reward_coins: 150,
            claimed: false,
        };
        assert!(c.is_complete());
    }
}
