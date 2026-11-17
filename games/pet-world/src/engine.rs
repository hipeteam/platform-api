//! Deterministic virtual-pet simulation (port of `app/services/pet_world/engine.py`).

use chrono::NaiveDateTime;

use crate::repo::PetRow;

const HUNGER_DECAY_PER_SEC: f64 = 5.0 / 3600.0;
const CLEANLINESS_DECAY_PER_SEC: f64 = 3.0 / 3600.0;
const ENERGY_DECAY_PER_SEC: f64 = 2.0 / 3600.0;
const ENERGY_SLEEP_GAIN_PER_SEC: f64 = 20.0 / 3600.0;
const HAPPINESS_DECAY_PER_SEC: f64 = 4.0 / 3600.0;
const HEALTH_DECAY_PER_SEC: f64 = 3.0 / 3600.0;
const HEALTH_GAIN_PER_SEC: f64 = 2.0 / 3600.0;
const MAX_OFFLINE_SECONDS_CAP: f64 = 7.0 * 86400.0;

/// Clamp a stat to `[0, 100]`.
pub fn clamp(val: f64) -> f64 {
    val.clamp(0.0, 100.0)
}

/// Determine the dynamic mood from core stats.
pub fn compute_mood(hunger: f64, happiness: f64, energy: f64, health: f64) -> &'static str {
    if health < 25.0 {
        "sick"
    } else if hunger < 25.0 {
        "hungry"
    } else if energy < 20.0 {
        "sleepy"
    } else if happiness > 80.0 && energy > 60.0 {
        "excited"
    } else if happiness >= 50.0 {
        "happy"
    } else {
        "neutral"
    }
}

/// Apply lazy deterministic decay/state update for the elapsed time.
pub fn evaluate_pet_state(pet: &mut PetRow, now: NaiveDateTime) {
    let last_time = pet.last_evaluated_at;
    let elapsed_seconds = (now - last_time).num_milliseconds() as f64 / 1000.0;
    if elapsed_seconds <= 0.0 {
        return;
    }
    let elapsed = elapsed_seconds.min(MAX_OFFLINE_SECONDS_CAP);

    pet.hunger = clamp(pet.hunger - elapsed * HUNGER_DECAY_PER_SEC);
    pet.cleanliness = clamp(pet.cleanliness - elapsed * CLEANLINESS_DECAY_PER_SEC);
    pet.happiness = clamp(pet.happiness - elapsed * HAPPINESS_DECAY_PER_SEC);

    if pet.is_sleeping {
        pet.energy = clamp(pet.energy + elapsed * ENERGY_SLEEP_GAIN_PER_SEC);
        if pet.energy >= 100.0 {
            pet.is_sleeping = false;
            pet.sleep_started_at = None;
        }
    } else {
        pet.energy = clamp(pet.energy - elapsed * ENERGY_DECAY_PER_SEC);
    }

    let wellbeing_avg = (pet.hunger + pet.cleanliness + pet.energy) / 3.0;
    if wellbeing_avg < 30.0 {
        pet.health = clamp(pet.health - elapsed * HEALTH_DECAY_PER_SEC);
    } else if wellbeing_avg > 70.0 && pet.health < 100.0 {
        pet.health = clamp(pet.health + elapsed * HEALTH_GAIN_PER_SEC);
    }

    pet.mood = compute_mood(pet.hunger, pet.happiness, pet.energy, pet.health).to_string();
    pet.last_evaluated_at = now;
}

/// Apply evolution rules based on level and affection. Returns `(evolved, message)`.
pub fn check_and_apply_evolution(pet: &mut PetRow) -> (bool, String) {
    if pet.level >= 20 && pet.affection >= 90.0 && pet.stage != "ascended" {
        pet.stage = "ascended".to_string();
        (
            true,
            format!("{} has ASCENDED to Mythical Form! ✨🌸", pet.name),
        )
    } else if pet.level >= 10 && pet.stage == "teen" {
        pet.stage = "adult".to_string();
        (
            true,
            format!("{} has grown into a magnificent Adult! 🐾", pet.name),
        )
    } else if pet.level >= 5 && pet.stage == "baby" {
        pet.stage = "teen".to_string();
        (
            true,
            format!("{} has evolved into an active Teenager! 🌱", pet.name),
        )
    } else {
        (false, String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn base_pet() -> PetRow {
        PetRow {
            id: "p1".into(),
            user_id: "u1".into(),
            species_id: "cat_tuxedo".into(),
            name: "Tom".into(),
            stage: "baby".into(),
            level: 1,
            xp: 0,
            hunger: 80.0,
            happiness: 80.0,
            energy: 90.0,
            cleanliness: 85.0,
            health: 95.0,
            affection: 20.0,
            mood: "happy".into(),
            is_sleeping: false,
            sleep_started_at: None,
            version: 1,
            last_evaluated_at: NaiveDate::from_ymd_opt(2026, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            adopted_at: NaiveDate::from_ymd_opt(2026, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        }
    }

    #[test]
    fn mood_thresholds() {
        assert_eq!(compute_mood(10.0, 80.0, 80.0, 90.0), "hungry");
        assert_eq!(compute_mood(80.0, 80.0, 80.0, 10.0), "sick");
        assert_eq!(compute_mood(80.0, 80.0, 10.0, 90.0), "sleepy");
        assert_eq!(compute_mood(80.0, 90.0, 80.0, 90.0), "excited");
        assert_eq!(compute_mood(80.0, 60.0, 80.0, 90.0), "happy");
        assert_eq!(compute_mood(80.0, 40.0, 80.0, 90.0), "neutral");
    }

    #[test]
    fn decay_reduces_stats_over_time() {
        let mut pet = base_pet();
        let now = NaiveDate::from_ymd_opt(2026, 1, 1)
            .unwrap()
            .and_hms_opt(1, 0, 0)
            .unwrap();
        evaluate_pet_state(&mut pet, now);
        assert!(pet.hunger < 80.0);
        assert!(pet.energy < 90.0);
        assert_eq!(pet.last_evaluated_at, now);
    }

    #[test]
    fn evolution_promotes_at_thresholds() {
        let mut pet = base_pet();
        pet.level = 5;
        let (evolved, msg) = check_and_apply_evolution(&mut pet);
        assert!(evolved);
        assert_eq!(pet.stage, "teen");
        assert!(msg.contains("Teenager"));

        pet.level = 10;
        let (evolved, _) = check_and_apply_evolution(&mut pet);
        assert!(evolved);
        assert_eq!(pet.stage, "adult");

        pet.level = 20;
        pet.affection = 95.0;
        let (evolved, _) = check_and_apply_evolution(&mut pet);
        assert!(evolved);
        assert_eq!(pet.stage, "ascended");
    }
}
