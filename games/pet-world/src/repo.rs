//! sqlx repository for the Virtual Pet World tables.

use chrono::NaiveDateTime;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SpeciesRow {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub base_stats: Value,
    pub asset_bundle_id: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PetRow {
    pub id: String,
    pub user_id: String,
    pub species_id: String,
    pub name: String,
    pub stage: String,
    pub level: i32,
    pub xp: i32,
    pub hunger: f64,
    pub happiness: f64,
    pub energy: f64,
    pub cleanliness: f64,
    pub health: f64,
    pub affection: f64,
    pub mood: String,
    pub is_sleeping: bool,
    pub sleep_started_at: Option<NaiveDateTime>,
    pub version: i32,
    pub last_evaluated_at: NaiveDateTime,
    pub adopted_at: NaiveDateTime,
}

/// Initial values for a freshly adopted pet.
pub struct NewPet<'a> {
    pub user_id: &'a str,
    pub species_id: &'a str,
    pub name: &'a str,
}

pub async fn list_species(pool: &PgPool) -> Result<Vec<SpeciesRow>, sqlx::Error> {
    sqlx::query_as::<_, SpeciesRow>(
        "SELECT * FROM pet_species_catalog WHERE is_active = TRUE ORDER BY id",
    )
    .fetch_all(pool)
    .await
}

pub async fn get_species(pool: &PgPool, id: &str) -> Result<Option<SpeciesRow>, sqlx::Error> {
    sqlx::query_as::<_, SpeciesRow>("SELECT * FROM pet_species_catalog WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Seed the initial 3 species when the catalog is empty.
pub async fn ensure_seed(pool: &PgPool) -> Result<(), sqlx::Error> {
    let exists: Option<String> = sqlx::query_scalar("SELECT id FROM pet_species_catalog LIMIT 1")
        .fetch_optional(pool)
        .await?;
    if exists.is_some() {
        return Ok(());
    }
    let seed: &[(&str, &str, &str, Value, &str)] = &[
        (
            "cat_tuxedo",
            "Tuxedo Cat (Mèo Tuxedo)",
            "Mèo tuxedo thanh lịch, thích được chải lông và rượt đuổi bóng len.",
            serde_json::json!({"hunger": 80, "energy": 85, "cleanliness": 90, "happiness": 85}),
            "cat_tuxedo_v1",
        ),
        (
            "dog_shiba",
            "Shiba Inu (Chó Shiba)",
            "Chú chó Shiba thông minh, tràn đầy năng lượng, luôn trung thành bảo vệ bạn.",
            serde_json::json!({"hunger": 85, "energy": 95, "cleanliness": 80, "happiness": 90}),
            "dog_shiba_v1",
        ),
        (
            "rabbit_cloud",
            "Cloud Rabbit (Thỏ Bông)",
            "Bé thỏ lông xù dịu dàng như kẹo bông gòn, thích gặm cà rốt tươi và ngủ trưa.",
            serde_json::json!({"hunger": 75, "energy": 80, "cleanliness": 95, "happiness": 80}),
            "rabbit_cloud_v1",
        ),
    ];
    for (id, name, desc, base, asset) in seed {
        sqlx::query(
            "INSERT INTO pet_species_catalog \
             (id, display_name, description, base_stats, growth_requirements, asset_bundle_id, is_active) \
             VALUES ($1,$2,$3,$4,$5,$6,TRUE) ON CONFLICT (id) DO NOTHING",
        )
        .bind(id)
        .bind(name)
        .bind(desc)
        .bind(base)
        .bind(serde_json::json!({"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800}))
        .bind(asset)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn list_by_user(pool: &PgPool, user_id: &str) -> Result<Vec<PetRow>, sqlx::Error> {
    sqlx::query_as::<_, PetRow>(
        "SELECT * FROM user_pets WHERE user_id = $1 ORDER BY adopted_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn get_pet(
    pool: &PgPool,
    pet_id: &str,
    user_id: &str,
) -> Result<Option<PetRow>, sqlx::Error> {
    sqlx::query_as::<_, PetRow>("SELECT * FROM user_pets WHERE id = $1 AND user_id = $2")
        .bind(pet_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn get_first_by_user(
    pool: &PgPool,
    user_id: &str,
) -> Result<Option<PetRow>, sqlx::Error> {
    sqlx::query_as::<_, PetRow>(
        "SELECT * FROM user_pets WHERE user_id = $1 ORDER BY adopted_at DESC LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

/// Get a specific pet (by id) or the most-recently adopted pet for the user.
pub async fn get_active(
    pool: &PgPool,
    user_id: &str,
    pet_id: Option<&str>,
) -> Result<Option<PetRow>, sqlx::Error> {
    match pet_id {
        Some(id) => {
            sqlx::query_as::<_, PetRow>("SELECT * FROM user_pets WHERE user_id = $1 AND id = $2")
                .bind(user_id)
                .bind(id)
                .fetch_optional(pool)
                .await
        }
        None => get_first_by_user(pool, user_id).await,
    }
}

pub async fn insert_pet(
    pool: &PgPool,
    input: &NewPet<'_>,
    now: NaiveDateTime,
) -> Result<PetRow, sqlx::Error> {
    let id = Uuid::new_v4().to_string();
    sqlx::query_as::<_, PetRow>(
        "INSERT INTO user_pets \
         (id, user_id, species_id, name, stage, level, xp, hunger, happiness, energy, \
          cleanliness, health, affection, mood, is_sleeping, version, last_evaluated_at, adopted_at) \
         VALUES ($1,$2,$3,$4,'baby',1,0,85.0,85.0,90.0,90.0,95.0,20.0,'happy',FALSE,1,$5,$5) \
         RETURNING *",
    )
    .bind(&id)
    .bind(input.user_id)
    .bind(input.species_id)
    .bind(input.name)
    .bind(now)
    .fetch_one(pool)
    .await
}

/// Persist the mutable simulation fields of a pet.
pub async fn save_pet(pool: &PgPool, pet: &PetRow) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE user_pets SET \
         stage = $2, level = $3, xp = $4, hunger = $5, happiness = $6, energy = $7, \
         cleanliness = $8, health = $9, affection = $10, mood = $11, is_sleeping = $12, \
         sleep_started_at = $13, version = $14, last_evaluated_at = $15 \
         WHERE id = $1",
    )
    .bind(&pet.id)
    .bind(&pet.stage)
    .bind(pet.level)
    .bind(pet.xp)
    .bind(pet.hunger)
    .bind(pet.happiness)
    .bind(pet.energy)
    .bind(pet.cleanliness)
    .bind(pet.health)
    .bind(pet.affection)
    .bind(&pet.mood)
    .bind(pet.is_sleeping)
    .bind(pet.sleep_started_at)
    .bind(pet.version)
    .bind(pet.last_evaluated_at)
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn insert_action_log(
    pool: &PgPool,
    pet_id: &str,
    action_type: &str,
    stat_deltas: &Value,
    item_consumed_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO user_pet_action_logs (pet_id, action_type, stat_deltas, item_consumed_id) \
         VALUES ($1,$2,$3,$4)",
    )
    .bind(pet_id)
    .bind(action_type)
    .bind(stat_deltas)
    .bind(item_consumed_id)
    .execute(pool)
    .await
    .map(|_| ())
}
