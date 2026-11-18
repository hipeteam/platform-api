//! sqlx repository for the Anima Arena (Battle Pet World) tables.

use crate::species;
use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

const CREATURE_SELECT: &str = "SELECT c.id, c.guest_id, c.species_id, c.nickname, c.level, c.xp, \
     c.evolution_tier, c.is_in_team, c.current_hp, c.max_hp, c.attack, c.defense, c.speed, c.bond, \
     s.name AS species_name, s.title AS species_title, s.element AS species_element, \
     s.role AS species_role, s.skills AS species_skills, s.evolution_line AS species_evolution_line \
     FROM player_creatures c JOIN battle_species_catalog s ON s.id = c.species_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Species {
    pub id: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub element: String,
    pub role: String,
    pub is_starter: bool,
    pub base_hp: i32,
    pub base_atk: i32,
    pub base_def: i32,
    pub base_spd: i32,
    pub base_crit_rate: f64,
    pub skills: Value,
    pub evolution_line: Value,
    pub asset_bundle_id: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CreatureSpeciesRow {
    pub id: String,
    pub guest_id: String,
    pub species_id: String,
    pub nickname: String,
    pub level: i32,
    pub xp: i32,
    pub evolution_tier: i32,
    pub is_in_team: bool,
    pub current_hp: i32,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub speed: i32,
    pub bond: i32,
    pub species_name: String,
    pub species_title: String,
    pub species_element: String,
    pub species_role: String,
    pub species_skills: Value,
    pub species_evolution_line: Value,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SocialProfile {
    pub guest_id: String,
    pub display_name: String,
    pub avatar_species_id: String,
    pub coins: i32,
    pub arena_score: i32,
    pub habitat_theme: String,
    pub defense_power: i32,
    pub last_active_at: NaiveDateTime,
}

/// Mutable creature fields written by train/evolve.
pub struct CreatureUpdate {
    pub level: i32,
    pub xp: i32,
    pub evolution_tier: i32,
    pub max_hp: i32,
    pub current_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub speed: i32,
    pub bond: i32,
    pub nickname: Option<String>,
}

/// Seed the 15-species catalog on first use (idempotent).
pub async fn ensure_seeded(pool: &PgPool) -> Result<(), sqlx::Error> {
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM battle_species_catalog")
        .fetch_one(pool)
        .await?;
    if count.0 > 0 {
        return Ok(());
    }
    for s in species::species_seed() {
        sqlx::query(
            "INSERT INTO battle_species_catalog \
             (id, name, title, description, element, role, is_starter, base_hp, base_atk, base_def, base_spd, base_crit_rate, skills, evolution_line, asset_bundle_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15) \
             ON CONFLICT (id) DO UPDATE SET name=EXCLUDED.name, title=EXCLUDED.title, \
             description=EXCLUDED.description, element=EXCLUDED.element, role=EXCLUDED.role, \
             is_starter=EXCLUDED.is_starter, base_hp=EXCLUDED.base_hp, base_atk=EXCLUDED.base_atk, \
             base_def=EXCLUDED.base_def, base_spd=EXCLUDED.base_spd, skills=EXCLUDED.skills, \
             evolution_line=EXCLUDED.evolution_line",
        )
        .bind(s.id)
        .bind(s.name)
        .bind(s.title)
        .bind(s.description)
        .bind(s.element)
        .bind(s.role)
        .bind(s.is_starter)
        .bind(s.base_hp)
        .bind(s.base_atk)
        .bind(s.base_def)
        .bind(s.base_spd)
        .bind(s.base_crit_rate)
        .bind(&s.skills)
        .bind(&s.evolution_line)
        .bind(s.asset_bundle_id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn list_species(pool: &PgPool, starters_only: bool) -> Result<Vec<Species>, sqlx::Error> {
    if starters_only {
        sqlx::query_as::<_, Species>(
            "SELECT * FROM battle_species_catalog WHERE is_starter = TRUE ORDER BY id",
        )
        .fetch_all(pool)
        .await
    } else {
        sqlx::query_as::<_, Species>("SELECT * FROM battle_species_catalog ORDER BY id")
            .fetch_all(pool)
            .await
    }
}

pub async fn get_species(pool: &PgPool, id: &str) -> Result<Option<Species>, sqlx::Error> {
    sqlx::query_as::<_, Species>("SELECT * FROM battle_species_catalog WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn list_creatures(
    pool: &PgPool,
    guest_id: &str,
) -> Result<Vec<CreatureSpeciesRow>, sqlx::Error> {
    let query = format!("{CREATURE_SELECT} WHERE c.guest_id = $1 ORDER BY c.created_at ASC");
    sqlx::query_as::<_, CreatureSpeciesRow>(&query)
        .bind(guest_id)
        .fetch_all(pool)
        .await
}

pub async fn get_creature(
    pool: &PgPool,
    id: &str,
    guest_id: &str,
) -> Result<Option<CreatureSpeciesRow>, sqlx::Error> {
    let query = format!("{CREATURE_SELECT} WHERE c.id = $1 AND c.guest_id = $2");
    sqlx::query_as::<_, CreatureSpeciesRow>(&query)
        .bind(id)
        .bind(guest_id)
        .fetch_optional(pool)
        .await
}

pub async fn get_creature_by_id(
    pool: &PgPool,
    id: &str,
) -> Result<Option<CreatureSpeciesRow>, sqlx::Error> {
    let query = format!("{CREATURE_SELECT} WHERE c.id = $1");
    sqlx::query_as::<_, CreatureSpeciesRow>(&query)
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn creature_exists_by_species(
    pool: &PgPool,
    guest_id: &str,
    species_id: &str,
) -> Result<Option<CreatureSpeciesRow>, sqlx::Error> {
    let query = format!("{CREATURE_SELECT} WHERE c.guest_id = $1 AND c.species_id = $2");
    sqlx::query_as::<_, CreatureSpeciesRow>(&query)
        .bind(guest_id)
        .bind(species_id)
        .fetch_optional(pool)
        .await
}

pub async fn insert_creature(
    pool: &PgPool,
    id: &str,
    guest_id: &str,
    nickname: &str,
    sp: &Species,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO player_creatures \
         (id, guest_id, species_id, nickname, level, xp, evolution_tier, is_in_team, current_hp, max_hp, attack, defense, speed, bond, created_at, last_trained_at) \
         VALUES ($1,$2,$3,$4,1,0,1,TRUE,$5,$5,$6,$7,$8,15,NOW(),NOW())",
    )
    .bind(id)
    .bind(guest_id)
    .bind(&sp.id)
    .bind(nickname)
    .bind(sp.base_hp)
    .bind(sp.base_atk)
    .bind(sp.base_def)
    .bind(sp.base_spd)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn save_creature(
    pool: &PgPool,
    id: &str,
    update: &CreatureUpdate,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE player_creatures SET level=$2, xp=$3, evolution_tier=$4, max_hp=$5, current_hp=$6, \
         attack=$7, defense=$8, speed=$9, bond=$10, nickname=COALESCE($11, nickname), last_trained_at=NOW() \
         WHERE id=$1",
    )
    .bind(id)
    .bind(update.level)
    .bind(update.xp)
    .bind(update.evolution_tier)
    .bind(update.max_hp)
    .bind(update.current_hp)
    .bind(update.attack)
    .bind(update.defense)
    .bind(update.speed)
    .bind(update.bond)
    .bind(&update.nickname)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_battle_record(
    pool: &PgPool,
    id: &str,
    guest_id: &str,
    opponent_name: &str,
    is_victory: bool,
    coins: i32,
    xp: i32,
    logs: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO battle_records \
         (id, guest_id, opponent_name, battle_type, is_victory, coins_reward, xp_reward, combat_log, created_at) \
         VALUES ($1,$2,$3,'pve_wild',$4,$5,$6,$7,NOW())",
    )
    .bind(id)
    .bind(guest_id)
    .bind(opponent_name)
    .bind(is_victory)
    .bind(coins)
    .bind(xp)
    .bind(logs)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_profile(
    pool: &PgPool,
    guest_id: &str,
) -> Result<Option<SocialProfile>, sqlx::Error> {
    sqlx::query_as::<_, SocialProfile>("SELECT * FROM social_player_profiles WHERE guest_id = $1")
        .bind(guest_id)
        .fetch_optional(pool)
        .await
}

fn short_guest(guest_id: &str) -> String {
    let chars: Vec<char> = guest_id.chars().collect();
    let start = chars.len().saturating_sub(4);
    chars[start..].iter().collect()
}

/// Create the player profile if missing (mirrors `ensure_player_profile`).
pub async fn ensure_profile(
    pool: &PgPool,
    guest_id: &str,
    starter_species_id: &str,
) -> Result<SocialProfile, sqlx::Error> {
    if let Some(profile) = get_profile(pool, guest_id).await? {
        return Ok(profile);
    }
    let display_name = format!("Tamer_{}", short_guest(guest_id));
    sqlx::query(
        "INSERT INTO social_player_profiles \
         (guest_id, display_name, avatar_species_id, coins, arena_score, habitat_theme, defense_power, last_active_at) \
         VALUES ($1,$2,$3,150,1000,'volcanic_den',180,NOW()) ON CONFLICT (guest_id) DO NOTHING",
    )
    .bind(guest_id)
    .bind(&display_name)
    .bind(starter_species_id)
    .execute(pool)
    .await?;
    get_profile(pool, guest_id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

pub async fn add_coins(pool: &PgPool, guest_id: &str, delta: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE social_player_profiles SET coins = coins + $2, last_active_at = NOW() WHERE guest_id = $1",
    )
    .bind(guest_id)
    .bind(delta)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn add_coins_and_score(
    pool: &PgPool,
    guest_id: &str,
    coins_delta: i32,
    score_delta: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE social_player_profiles SET coins = coins + $2, arena_score = arena_score + $3, last_active_at = NOW() WHERE guest_id = $1",
    )
    .bind(guest_id)
    .bind(coins_delta)
    .bind(score_delta)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_profiles(
    pool: &PgPool,
    exclude_guest_id: &str,
    limit: i64,
) -> Result<Vec<SocialProfile>, sqlx::Error> {
    sqlx::query_as::<_, SocialProfile>(
        "SELECT * FROM social_player_profiles WHERE guest_id <> $1 ORDER BY last_active_at DESC LIMIT $2",
    )
    .bind(exclude_guest_id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Convenience: generate a fresh UUID string id.
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Returns true when the lazy `PgPool` points to the sentinel unconfigured URL
/// (`127.0.0.1:1`), allowing offline unit/router tests to skip TCP waits.
pub fn is_unconfigured_pool(pool: &PgPool) -> bool {
    let opts = pool.connect_options();
    opts.get_host() == "127.0.0.1" && opts.get_port() == 1
}

// ---------------------------------------------------------------------------
// PvP ratings, match history & leaderboard
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct PvpRatingRow {
    pub guest_id: String,
    pub rating: i32,
    pub wins: i32,
    pub losses: i32,
    pub streak: i32,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct PvpLeaderboardRow {
    pub guest_id: String,
    pub display_name: String,
    pub avatar_species_id: String,
    pub rating: i32,
    pub wins: i32,
    pub losses: i32,
    pub streak: i32,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct PvpMatchRow {
    pub id: String,
    pub room_id: String,
    pub player_a_guest_id: String,
    pub player_b_guest_id: String,
    pub winner_guest_id: Option<String>,
    pub status: String,
    pub turns_total: i32,
    pub rating_changes: Value,
    pub combat_log: Value,
    pub settled_at: NaiveDateTime,
}

pub async fn get_pvp_rating(
    pool: &PgPool,
    guest_id: &str,
) -> Result<Option<PvpRatingRow>, sqlx::Error> {
    sqlx::query_as::<_, PvpRatingRow>(
        "SELECT guest_id, rating, wins, losses, streak, updated_at \
         FROM battle_pvp_ratings WHERE guest_id = $1",
    )
    .bind(guest_id)
    .fetch_optional(pool)
    .await
}

pub async fn list_pvp_leaderboard(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<PvpLeaderboardRow>, sqlx::Error> {
    sqlx::query_as::<_, PvpLeaderboardRow>(
        "SELECT r.guest_id, \
                COALESCE(p.display_name, r.guest_id) AS display_name, \
                COALESCE(p.avatar_species_id, 'ember_wolf') AS avatar_species_id, \
                r.rating, r.wins, r.losses, r.streak, r.updated_at \
         FROM battle_pvp_ratings r \
         LEFT JOIN social_player_profiles p ON p.guest_id = r.guest_id \
         ORDER BY r.rating DESC, r.wins DESC, r.updated_at ASC \
         LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn count_pvp_players(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM battle_pvp_ratings")
        .fetch_one(pool)
        .await
}

pub async fn list_pvp_matches(
    pool: &PgPool,
    guest_id: Option<&str>,
    limit: i64,
) -> Result<Vec<PvpMatchRow>, sqlx::Error> {
    if let Some(gid) = guest_id.map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query_as::<_, PvpMatchRow>(
            "SELECT id, room_id, player_a_guest_id, player_b_guest_id, winner_guest_id, \
                    status, turns_total, rating_changes, combat_log, settled_at \
             FROM battle_pvp_matches \
             WHERE player_a_guest_id = $1 OR player_b_guest_id = $1 \
             ORDER BY settled_at DESC LIMIT $2",
        )
        .bind(gid)
        .bind(limit)
        .fetch_all(pool)
        .await
    } else {
        sqlx::query_as::<_, PvpMatchRow>(
            "SELECT id, room_id, player_a_guest_id, player_b_guest_id, winner_guest_id, \
                    status, turns_total, rating_changes, combat_log, settled_at \
             FROM battle_pvp_matches \
             ORDER BY settled_at DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(pool)
        .await
    }
}

fn clamp_db_id(raw: &str, max_len: usize) -> String {
    raw.trim().chars().take(max_len).collect()
}

async fn upsert_rating_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    guest_id: &str,
    new_rating: i32,
    won: bool,
    lost: bool,
) -> Result<PvpRatingRow, sqlx::Error> {
    let wins_inc = if won { 1 } else { 0 };
    let losses_inc = if lost { 1 } else { 0 };
    let initial_streak = if won { 1 } else { 0 };
    sqlx::query_as::<_, PvpRatingRow>(
        "INSERT INTO battle_pvp_ratings (guest_id, rating, wins, losses, streak, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) \
         ON CONFLICT (guest_id) DO UPDATE SET \
           rating = EXCLUDED.rating, \
           wins = battle_pvp_ratings.wins + EXCLUDED.wins, \
           losses = battle_pvp_ratings.losses + EXCLUDED.losses, \
           streak = CASE \
             WHEN EXCLUDED.wins > 0 THEN battle_pvp_ratings.streak + 1 \
             WHEN EXCLUDED.losses > 0 THEN 0 \
             ELSE battle_pvp_ratings.streak \
           END, \
           updated_at = NOW() \
         RETURNING guest_id, rating, wins, losses, streak, updated_at",
    )
    .bind(guest_id)
    .bind(new_rating)
    .bind(wins_inc)
    .bind(losses_inc)
    .bind(initial_streak)
    .fetch_one(&mut **tx)
    .await
}

/// Atomically persist a settled PvP match into `battle_pvp_ratings` and `battle_pvp_matches`.
#[allow(clippy::too_many_arguments)]
pub async fn record_pvp_match_result(
    pool: &PgPool,
    match_id: &str,
    room_id: &str,
    player_a_guest_id: &str,
    player_b_guest_id: &str,
    winner_guest_id: Option<&str>,
    status: &str,
    turns_total: i32,
    a_new_rating: i32,
    b_new_rating: i32,
    rating_changes: &Value,
    combat_log: &Value,
) -> Result<(Option<PvpRatingRow>, Option<PvpRatingRow>), sqlx::Error> {
    let mid = clamp_db_id(match_id, 50);
    let rid = clamp_db_id(room_id, 100);
    let a_gid = clamp_db_id(player_a_guest_id, 64);
    let b_gid = clamp_db_id(player_b_guest_id, 64);
    let win_gid = winner_guest_id
        .map(|w| clamp_db_id(w, 64))
        .filter(|w| !w.is_empty());

    let mut tx = pool.begin().await?;

    let mut a_row = None;
    let mut b_row = None;

    if status != "ANNULLED" {
        let a_won = win_gid.as_deref() == Some(a_gid.as_str()) && !a_gid.is_empty();
        let b_won = win_gid.as_deref() == Some(b_gid.as_str()) && !b_gid.is_empty();
        let is_draw = win_gid.is_none();

        if !a_gid.is_empty() {
            a_row = Some(
                upsert_rating_tx(
                    &mut tx,
                    &a_gid,
                    a_new_rating.clamp(0, 100_000),
                    a_won,
                    !is_draw && !a_won,
                )
                .await?,
            );
        }
        if !b_gid.is_empty() && b_gid != a_gid {
            b_row = Some(
                upsert_rating_tx(
                    &mut tx,
                    &b_gid,
                    b_new_rating.clamp(0, 100_000),
                    b_won,
                    !is_draw && !b_won,
                )
                .await?,
            );
        }
    }

    sqlx::query(
        "INSERT INTO battle_pvp_matches \
         (id, room_id, player_a_guest_id, player_b_guest_id, winner_guest_id, status, turns_total, rating_changes, combat_log, settled_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&mid)
    .bind(&rid)
    .bind(&a_gid)
    .bind(&b_gid)
    .bind(&win_gid)
    .bind(clamp_db_id(status, 20))
    .bind(turns_total.max(0))
    .bind(rating_changes)
    .bind(combat_log)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((a_row, b_row))
}
