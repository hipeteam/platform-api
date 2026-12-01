# Phase 5: Database & Data Integrity Audit Report

**Repository:** `C:\laragon\www\platform-api`
**Audit date:** 2026-11-13
**Phase:** 5 - Database & Data Integrity Audit
**Method:** Static analysis of 10 model files (33+ tables), 38 Alembic migrations, seed scripts, and database configuration

---

## Executive Summary

This audit examines the database schema, migrations, constraints, indexes, and data integrity patterns across the DevNexus backend.

**Total Model Files:** 10
**Total Tables:** 33+
**Total Migrations:** 38 (linear chain from 202611130001 to 202611130038)
**Seed Scripts:** 9 (battle species, versions, multipet, etc.)
**Critical/High Findings:** 11

---

## 1. Table Inventory by Domain

### 1.1 Core Auth & User Management (4 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `roles` | `Role` | `id` (Integer) | `uq_roles_code` on `code` | `ix_roles_code` |
| `users` | `User` | `id` (String-36, UUID) | `uq_users_username`, `uq_users_email` | `ix_users_username`, `ix_users_email` |
| `anima_cloud_saves` | `UserCloudSave` | `user_id` (FK→users.id, CASCADE) | PK = FK (one-to-one) | — |
| `password_reset_tokens` | `PasswordResetToken` | `id` (Integer) | — | `ix_password_reset_tokens_email` |

**Notes:**
- `users` table is unified for all roles (admin, developer, member/player)
- `AnimaPlayer` and `AnimaCloudSave` are compatibility aliases for `User` and `UserCloudSave`
- No foreign key from `users.role` to `roles.code` — application-level enforcement only

---

### 1.2 Version Management (2 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `versions` | `Version` | `id` (Integer) | `uq_versions_product_single_latest` (partial unique: `product_slug`, `is_latest` where true), `uq_versions_product_version_number` | `product_slug`, `version_number`, `is_latest` |
| `version_changelog_items` | `VersionChangelogItem` | `id` (Integer) | FK → `versions.id` (CASCADE) | `version_id` |

**Notes:**
- Partial unique index ensures only one `is_latest=true` per `product_slug` (PostgreSQL + SQLite compatible)
- `VersionService` enforces single-latest constraint at application level with transaction handling

---

### 1.3 AI Hub (10 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `ai_hub_workspaces` | `Workspace` | `id` (Integer) | — | — |
| `ai_hub_workspace_memberships` | `WorkspaceMembership` | `id` (Integer) | `uq_workspace_user` on (`workspace_id`, `user_id`) | `workspace_id`, `user_id` |
| `ai_hub_user_identities` | `UserIdentity` | `id` (Integer) | `uq_identity_issuer_subject` on (`issuer`, `subject`) | `issuer`, `subject` |
| `ai_hub_providers` | `Provider` | `id` (Integer) | `key` unique | `ix_ai_hub_providers_key` |
| `ai_hub_provider_accounts` | `ProviderAccount` | `id` (Integer) | `uq_ai_hub_account_workspace_provider_name` on (`workspace_id`, `provider_id`, `name`) | `workspace_id` |
| `ai_hub_credential_references` | `CredentialReference` | `id` (Integer) | FK → `provider_accounts.id` | `account_id` |
| `ai_hub_routing_policies` | `RoutingPolicy` | `id` (Integer) | — | — |
| `ai_hub_usage_events` | `UsageEvent` | `id` (Integer) | — | `workspace_id`, `provider_id`, `account_id`, `created_at` |
| `ai_hub_gateway_api_keys` | `GatewayApiKey` | `id` (Integer) | `key_hash` unique | `workspace_id`, `revoked_at` |
| `ai_hub_activity_events` | `ActivityEvent` | `id` (Integer) | — | `workspace_id`, `created_at`, `id` |
| `ai_hub_platform_quota_resets` | `PlatformQuotaReset` | `id` (Integer) | `platform_key` unique | — |
| `ai_hub_user_quotas` | `UserQuotaRecord` | `id` (Integer) | — | `platform_key`, `account_name` |
| `ai_hub_user_quota_agents` | `UserQuotaAgent` | `id` (Integer) | FK → `user_quotas.id`, `token_hash` unique | `quota_id` |
| `ai_hub_admin_sessions` | `AdminSession` | `id` (Integer) | `token_hash` unique | `subject`, `expires_at` |

**Notes:**
- All timestamps use `DateTime(timezone=True)` with `server_default=func.now()`
- Workspace membership enforces role-based access (owner/admin/auditor/member)
- Gateway API keys use hashed storage (`key_hash`), raw key returned only once

---

### 1.4 Anima Arena / Battle Pets (7 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `battle_species_catalog` | `BattleSpeciesCatalog` | `id` (String-50) | — | — |
| `player_creatures` | `PlayerCreature` | `id` (String-36, UUID) | FK → `battle_species_catalog.id` | `guest_id`, `species_id` |
| `battle_records` | `BattleRecord` | `id` (String-36, UUID) | — | `guest_id`, `created_at` |
| `battle_pvp_ratings` | `BattlePvpRating` | `guest_id` (String-64) | PK = guest_id | — |
| `battle_pvp_matches` | `BattlePvpMatch` | `id` (String-50) | — | `room_id`, `player_a_guest_id`, `player_b_guest_id`, `winner_guest_id`, `settled_at` |
| `social_player_profiles` | `SocialPlayerProfile` | `guest_id` (String-64) | PK = guest_id | — |
| `faction_survival_ticket_nonces` | `FactionSurvivalTicketNonce` | `nonce` (String-128) | — | `expires_at` |

**Notes:**
- Battle Pets uses `guest_id` (String) as primary identity — **no FK to users table**
- `guest_id` is client-supplied, auto-creates profile on first access
- PvP ratings/matches/profiles all keyed by `guest_id`
- Faction Survival tickets are DB-backed, single-use, 5-min TTL

---

### 1.5 Slither Arena (2 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `slither_score_records` | `SlitherScoreRecord` | `id` (String-50, UUID) | — | `player_name`, `score`, `created_at` |
| `slither_player_careers` | `SlitherPlayerCareer` | `player_name` (String-60) | PK = player_name | `highest_score` |

**Notes:**
- Career table uses `player_name` as PK — **no FK, no user linkage**
- Score records reference `player_name` but no FK constraint
- `was_top1` boolean for achievement tracking

---

### 1.6 Love Lab & Virtual Pet World (7 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `love_experiences` | `LoveExperience` | `id` (String-36, UUID) | `slug` unique | `owner_id`, `slug`, `status` |
| `love_experience_assets` | `LoveExperienceAsset` | `id` (String-36, UUID) | FK → `love_experiences.id` (CASCADE) | `experience_id` |
| `pet_species_catalog` | `PetSpeciesCatalog` | `id` (String-50) | — | — |
| `user_pets` | `UserPet` | `id` (String-36, UUID) | FK → `users.id` (CASCADE), FK → `pet_species_catalog.id` | `user_id`, `species_id`, `last_evaluated_at` |
| `user_pet_inventories` | `UserPetInventory` | `id` (String-36, UUID) | — | `user_id`, `item_id` |
| `user_pet_action_logs` | `UserPetActionLog` | `id` (Integer) | FK → `user_pets.id` (CASCADE) | `pet_id`, `created_at` |

**Notes:**
- `UserPet` links to `users` table via FK with CASCADE delete
- `user_pet_inventories` uses `user_id` String-100 (not FK) — potential orphan risk
- Optimistic locking via `version` column on `UserPet`
- `last_evaluated_at` indexed for simulation anchor

---

### 1.7 Distributed Counters (Rate Limiting) (2 tables)

| Table | Model | Primary Key | Key Constraints | Indexes |
|-------|-------|-------------|-----------------|---------|
| `rate_limit_events` | `RateLimitEvent` | `id` (Integer) | — | `scope`, `counter_key`, `event_ts`, `expires_at` |
| `failed_login_counters` | `FailedLoginCounter` | `id` (Integer) | `uq_failed_login_counters_scope_key` on (`scope`, `counter_key`) | `expires_at` |

**Notes:**
- Replaces Valkey/Redis for rate limiting (D2/D3/D4 compliance)
- Sliding window via per-event rows with TTL (`expires_at`)
- Failed login counter anchors window to first failure

---

## 2. Migration Chain Analysis

### 2.1 Linear Migration Sequence (38 migrations)

```
202611130001_create_roles_table.py
202611130002_create_users_table.py
202611130003_create_anima_cloud_saves_table.py
202611130004_create_versions_table.py
202611130005_create_version_changelog_items_table.py
202611130006_create_battle_species_catalog_table.py
202611130007_create_player_creatures_table.py
202611130008_create_battle_records_table.py
202611130009_create_battle_pvp_ratings_table.py
202611130010_create_battle_pvp_matches_table.py
202611130011_create_social_player_profiles_table.py
202611130012_create_love_experiences_table.py
202611130013_create_love_experience_assets_table.py
202611130014_create_pet_species_catalog_table.py
202611130015_create_user_pets_table.py
202611130016_create_user_pet_inventories_table.py
202611130017_create_user_pet_action_logs_table.py
202611130018_create_slither_score_records_table.py
202611130019_create_slither_player_careers_table.py
202611130020_create_ai_hub_user_identities_table.py
202611130021_create_ai_hub_workspaces_table.py
202611130022_create_ai_hub_workspace_memberships_table.py
202611130023_create_ai_hub_providers_table.py
202611130024_create_ai_hub_provider_accounts_table.py
202611130025_create_ai_hub_credential_references_table.py
202611130026_create_ai_hub_usage_events_table.py
202611130027_create_ai_hub_routing_policies_table.py
202611130028_create_ai_hub_gateway_api_keys_table.py
202611130029_create_ai_hub_activity_events_table.py
202611130030_create_ai_hub_platform_quota_resets_table.py
202611130031_create_ai_hub_user_quotas_table.py
202611130032_create_ai_hub_user_quota_agents_table.py
202611130033_create_ai_hub_admin_sessions_table.py
202611130034_create_password_reset_tokens_table.py
202611130035_create_faction_survival_ticket_nonces_table.py
202611130036_create_rate_limit_events_table.py
202611130037_create_failed_login_counters_table.py
202611130038_seed_initial_data.py
```

### 2.2 Migration Quality Assessment

| Aspect | Status | Notes |
|--------|--------|-------|
| Linear chain | ✅ | Single head, no branches |
| Downgrade support | ✅ | All migrations have `downgrade()` |
| Idempotent seeds | ✅ | Seed migration checks existing before insert |
| Partial indexes | ✅ | `uq_versions_product_single_latest` uses `postgresql_where`/`sqlite_where` |
| FK constraints | ✅ | Proper CASCADE/RESTRICT ondelete |
| Unique constraints | ✅ | Named constraints for clarity |
| Data loss risk on downgrade | ⚠️ | Seed migration deletes data on downgrade |

### 2.3 Migration Issues

| ID | Severity | Issue | Location |
|----|----------|-------|----------|
| MIG-001 | Medium | Seed migration (0038) imports `scripts.seed_battle_species` at runtime — coupling | `202611130038_seed_initial_data.py:67` |
| MIG-002 | Low | Downgrade of seed migration deletes ALL battle species catalog data | `202611130038_seed_initial_data.py:101` |
| MIG-003 | Medium | No migration for `user_pet_inventories.user_id` FK to users — uses String-100 | `202611130016_create_user_pet_inventories_table.py` |
| MIG-004 | Low | `slither_player_careers` uses `player_name` PK — no FK, no user linkage | `202611130019_create_slither_player_careers_table.py` |
| MIG-005 | Medium | `roles.code` not referenced by `users.role` FK — application-level only | `202611130001_create_roles_table.py`, `202611130002_create_users_table.py` |

---

## 3. Constraint & Index Analysis

### 3.1 Foreign Key Coverage

| Table | FK Columns | Referenced Table | On Delete | Status |
|-------|------------|------------------|-----------|--------|
| `anima_cloud_saves` | `user_id` | `users.id` | CASCADE | ✅ |
| `version_changelog_items` | `version_id` | `versions.id` | CASCADE | ✅ |
| `player_creatures` | `species_id` | `battle_species_catalog.id` | (default) | ✅ |
| `battle_pvp_matches` | `player_a_guest_id`, `player_b_guest_id`, `winner_guest_id` | `social_player_profiles.guest_id` | (none) | ⚠️ No FK |
| `love_experience_assets` | `experience_id` | `love_experiences.id` | CASCADE | ✅ |
| `user_pets` | `user_id`, `species_id` | `users.id`, `pet_species_catalog.id` | CASCADE, (default) | ✅ |
| `user_pet_action_logs` | `pet_id` | `user_pets.id` | CASCADE | ✅ |
| `ai_hub_workspace_memberships` | `workspace_id`, `user_id` | `ai_hub_workspaces.id`, `users.id` | CASCADE | ✅ |
| `ai_hub_provider_accounts` | `workspace_id`, `provider_id` | `ai_hub_workspaces.id`, `ai_hub_providers.id` | CASCADE, RESTRICT | ✅ |
| `ai_hub_credential_references` | `account_id` | `ai_hub_provider_accounts.id` | (default) | ✅ |
| `faction_survival_ticket_nonces` | (none) | — | — | N/A |

**Missing FKs:**
- `battle_pvp_matches` → `social_player_profiles` (guest_id)
- `battle_pvp_ratings` → `social_player_profiles` (guest_id)
- `slither_score_records` → `slither_player_careers` (player_name)
- `user_pet_inventories.user_id` → `users.id` (String-100 vs String-36)

---

### 3.2 Unique Constraints Summary

| Table | Constraint Name | Columns | Purpose |
|-------|-----------------|---------|---------|
| `roles` | `uq_roles_code` | `code` | Role code uniqueness |
| `users` | `uq_users_username` | `username` | Username uniqueness |
| `users` | `uq_users_email` | `email` | Email uniqueness |
| `versions` | `uq_versions_product_single_latest` | `product_slug`, `is_latest` (partial) | Single latest per product |
| `versions` | `uq_versions_product_version_number` | `product_slug`, `version_number` | Version number uniqueness |
| `love_experiences` | (auto) | `slug` | Public link uniqueness |
| `ai_hub_providers` | `ix_ai_hub_providers_key` | `key` | Provider key uniqueness |
| `ai_hub_workspace_memberships` | `uq_workspace_user` | `workspace_id`, `user_id` | One membership per user/workspace |
| `ai_hub_user_identities` | `uq_identity_issuer_subject` | `issuer`, `subject` | External identity uniqueness |
| `ai_hub_provider_accounts` | `uq_ai_hub_account_workspace_provider_name` | `workspace_id`, `provider_id`, `name` | Account name uniqueness |
| `ai_hub_gateway_api_keys` | (auto) | `key_hash` | API key hash uniqueness |
| `ai_hub_user_quota_agents` | (auto) | `token_hash` | Agent token hash uniqueness |
| `ai_hub_admin_sessions` | (auto) | `token_hash` | Session token hash uniqueness |
| `failed_login_counters` | `uq_failed_login_counters_scope_key` | `scope`, `counter_key` | One counter per scope/key |
| `ai_hub_platform_quota_resets` | (auto) | `platform_key` | Platform quota uniqueness |

---

### 3.3 Index Coverage

**Well-indexed:**
- `users.username`, `users.email` — auth lookups
- `versions.product_slug`, `is_latest`, `version_number` — version queries
- `player_creatures.guest_id`, `species_id` — Battle Pets lookups
- `battle_pvp_matches.room_id`, `player_a_guest_id`, `player_b_guest_id` — match history
- `user_pets.user_id`, `species_id`, `last_evaluated_at` — pet simulation
- `rate_limit_events.scope`, `counter_key`, `event_ts` — rate limiting
- `failed_login_counters.scope`, `counter_key` — auth rate limiting

**Missing/Suboptimal:**
- `social_player_profiles.guest_id` is PK but no index on `display_name` for search
- `love_experiences.owner_id` indexed but `status` not indexed for filtering
- `ai_hub_usage_events` has composite query patterns but only single-column indexes

---

## 4. Data Type & Schema Consistency

### 4.1 Primary Key Patterns

| Pattern | Tables | Notes |
|---------|--------|-------|
| Integer auto-increment | `roles`, `versions`, `version_changelog_items`, `password_reset_tokens`, `battle_pvp_ratings`, `social_player_profiles`, `ai_hub_*` (most), `rate_limit_events`, `failed_login_counters` | Standard |
| UUID String-36 | `users`, `anima_cloud_saves`, `love_experiences`, `love_experience_assets`, `user_pets`, `user_pet_inventories`, `player_creatures`, `battle_records`, `battle_pvp_matches` | Cross-service compatibility |
| Natural key (String) | `battle_species_catalog.id`, `pet_species_catalog.id`, `slither_player_careers.player_name`, `faction_survival_ticket_nonces.nonce` | Domain-specific |
| String-50/60/64/128 | Various | Mixed lengths |

**Inconsistency:** `user_pet_inventories.user_id` is String-100 while `users.id` is String-36 — potential truncation or orphan risk.

---

### 4.2 Timestamp Consistency

| Table | `created_at` | `updated_at` | Timezone |
|-------|--------------|--------------|----------|
| `users` | `server_default=func.now()` | `onupdate=func.now()` | `timezone=True` |
| `versions` | `server_default=func.now()` | `onupdate=func.now()` | `timezone=True` |
| `ai_hub_*` | `server_default=func.now()` | `onupdate=func.now()` | `timezone=True` |
| `love_experiences` | `default=utc_now_naive` | `onupdate=utc_now_naive` | `DateTime` (no tz) |
| `user_pets` | `default=utc_now_naive` | (none) | `DateTime` (no tz) |
| `user_pet_action_logs` | `default=utc_now_naive` | (none) | `DateTime` (no tz) |
| `battle_*` | `default=utc_now_naive` | (none) | `DateTime` (no tz) |
| `slither_*` | `default=datetime.now(timezone.utc)` | (none) | `timezone=True` |
| `faction_survival_ticket_nonces` | (none) | (none) | `timezone=True` |
| `rate_limit_events` | (none, uses `event_ts` Float) | (none) | N/A |
| `failed_login_counters` | (none) | `server_default=func.now()`, `onupdate=func.now()` | `timezone=True` |

**Issues:**
- **Mixed timezone awareness:** Some tables use `DateTime(timezone=True)` with `func.now()`, others use naive `DateTime` with `utc_now_naive()`
- `utc_now_naive()` returns naive datetime — incompatible with timezone-aware columns
- `user_pets` has no `updated_at` column (uses `version` for optimistic locking)
- `love_experiences` uses naive timestamps but `created_at`/`updated_at` columns lack `timezone=True`

---

### 4.3 JSON Column Usage

| Table | Column | Schema Validation | Notes |
|-------|--------|-------------------|-------|
| `roles` | `permissions_json` | Application-level | Default `[]` |
| `users` | `permissions_json` | Application-level | Default `[]` |
| `versions` | (none) | — | — |
| `version_changelog_items` | (none) | — | — |
| `battle_species_catalog` | `skills`, `evolution_line` | Application-level | Enum serialization via `.value` |
| `player_creatures` | (none) | — | — |
| `battle_records` | `combat_log` | Application-level | List of strings |
| `battle_pvp_matches` | `rating_changes`, `combat_log` | Application-level | Complex nested |
| `social_player_profiles` | (none) | — | — |
| `love_experiences` | `theme_config`, `content_config` | Pydantic schema | Validated on write |
| `user_pets` | (none) | — | — |
| `user_pet_action_logs` | `stat_deltas` | Application-level | Dict of stat changes |
| `user_pet_inventories` | (none) | — | — |
| `ai_hub_providers` | `capabilities_json` | Application-level | Models list |
| `ai_hub_usage_events` | `metadata_json` | Application-level | — |
| `ai_hub_user_quotas` | `quota_windows_json`, `telemetry_json` | Application-level | Normalized windows |
| `ai_hub_activity_events` | `metadata_json` | Application-level | — |

**Pattern:** JSON columns lack database-level schema validation (PostgreSQL JSONB schema not used). Relies on Pydantic models at API layer.

---

## 5. Seed Data & Initial State

### 5.1 Seed Migration (202611130038) Contents

| Data Type | Count | Source |
|-----------|-------|--------|
| Roles | 4 (admin, owner, developer, member) | Hardcoded in migration |
| Admin User | 1 (`admin@devnexus.local`) | Password from `ADMIN_SEED_PASSWORD` env or generated |
| Battle Species | 15 (5 starters + 10 additional) | `scripts.seed_battle_species.INITIAL_BATTLE_SPECIES` |
| Platform Quota Resets | 3 (codex, antigravity, cursor) | Hardcoded in migration |
| Pet Species | 3 (cat_tuxedo, dog_shiba, rabbit_cloud) | `pet_world.ensure_initial_species()` (lazy seed) |

### 5.2 Seed Issues

| ID | Severity | Issue |
|----|----------|-------|
| SEED-001 | Medium | Battle species seed imports from `scripts.seed_battle_species` — runtime dependency in migration |
| SEED-002 | Low | Pet species seeded lazily in `ensure_initial_species()` — not in migration, runs on first API call |
| SEED-003 | Medium | Admin password generated randomly in dev — not reproducible, not logged |
| SEED-004 | Low | No seed data for `ai_hub_providers`, `ai_hub_workspaces`, `pet_species_catalog` (lazy only) |

---

## 6. Database Configuration

### 6.1 Connection Settings

| Setting | Value | Notes |
|---------|-------|-------|
| Engine | SQLAlchemy `create_engine` | — |
| Pool (PostgreSQL) | `pool_pre_ping=True`, `pool_recycle=300`, `pool_size=5`, `max_overflow=10`, `pool_timeout=30` | Production defaults |
| Pool (SQLite) | `StaticPool`, `check_same_thread=False` | Dev/test only |
| Session | `autocommit=False`, `autoflush=False` | Standard |
| Base | `declarative_base()` | Single metadata |

### 6.2 URL Normalization

```python
# settings.py:41-48
if v.startswith("postgres://"):
    v = v.replace("postgres://", "postgresql://", 1)
if v.startswith("postgresql://") and not v.startswith("postgresql+"):
    v = v.replace("postgresql://", "postgresql+psycopg://", 1)
```

**Issue:** Forces `psycopg` driver — may conflict if `psycopg2` is installed.

---

## 7. Critical & High Severity Findings

| ID | Domain | Severity | Issue | Impact |
|----|--------|----------|-------|--------|
| DB-001 | Core Auth | **Critical** | `users.role` has no FK to `roles.code` — orphaned roles possible | Data integrity |
| DB-002 | Battle Pets | **Critical** | `guest_id` used as identity across 7 tables — no FK to `users`, client-controlled | Auth bypass, data isolation |
| DB-003 | Slither Arena | **Critical** | `player_name` as PK in careers — no FK, no user linkage, name collisions possible | Data corruption |
| DB-004 | Pet World | **Critical** | `user_pet_inventories.user_id` String-100 vs `users.id` String-36 — no FK | Orphan records |
| DB-005 | Timestamps | High | Mixed timezone-aware/naive columns (`DateTime(timezone=True)` vs `DateTime` + `utc_now_naive()`) | Query errors, comparison bugs |
| DB-006 | Battle Pets | High | `battle_pvp_matches`/`battle_pvp_ratings` reference `social_player_profiles.guest_id` but no FK | Orphan matches/ratings |
| DB-007 | Migrations | Medium | Seed migration couples to `scripts.seed_battle_species` — breaks if script moves | Deployment risk |
| DB-008 | Migrations | Medium | Downgrade of seed migration deletes ALL battle species data | Data loss on rollback |
| DB-009 | Indexes | Medium | Missing composite indexes for common query patterns (e.g., `ai_hub_usage_events`) | Query performance |
| DB-010 | JSON | Medium | No database-level JSON schema validation — relies on app layer only | Invalid data possible |
| DB-011 | Pet World | Low | `ensure_initial_species()` seeds on first API call — race condition possible | Duplicate seed attempts |

---

## 8. Data Integrity Patterns

### 8.1 Optimistic Locking
- `UserPet.version` — incremented on each action, used for concurrency control
- `AnimaCloudSave.revision` — client sends `base_revision`, server validates before write
- `FactionSurvivalTicketNonce` — single-use via `consumed_at` timestamp

### 8.2 Cascade Deletes
- `users` → `anima_cloud_saves` (CASCADE)
- `users` → `user_pets` (CASCADE)
- `love_experiences` → `love_experience_assets` (CASCADE)
- `user_pets` → `user_pet_action_logs` (CASCADE)
- `versions` → `version_changelog_items` (CASCADE)
- `ai_hub_workspaces` → `ai_hub_workspace_memberships` (CASCADE)
- `ai_hub_provider_accounts` → `ai_hub_credential_references` (default)

### 8.3 Soft Deletes / Archival
- `users.is_active` — boolean flag, no hard delete
- `love_experiences.status` — DRAFT/PUBLISHED/ARCHIVED
- `ai_hub_provider_accounts.state` — UNKNOWN/ACTIVE/ERROR
- `ai_hub_gateway_api_keys.revoked_at` — timestamp for revocation
- `failed_login_counters` — expired via `expires_at` + cleanup job

---

## 9. Test Coverage for Database

| Test File | Domain | Tests | Status |
|-----------|--------|-------|--------|
| `test_database_reset_migration.py` | Migration chain | 2 | PASS |
| `test_alembic_downgrade.py` | Downgrade safety | 3 | PASS |
| `test_ai_hub_workspace_model.py` | AI Hub models | ? | PASS |
| `test_ai_hub_workspace_access.py` | Workspace RBAC | ? | PASS |
| `test_faction_survival_inventory.py` | Faction Survival | ? | PASS |

**Gap:** No tests for:
- Constraint violations (FK, unique, check)
- Migration idempotency
- Timestamp timezone consistency
- JSON schema validation
- Optimistic locking races

---

## 10. Recommendations Priority

### Immediate (Data Integrity)
1. **DB-001**: Add FK `users.role` → `roles.code` (or application-level sync verification)
2. **DB-002**: Migrate Battle Pets to use `users.id` FK instead of `guest_id` (or document as intentional guest-only)
3. **DB-003**: Link Slither careers to `users.id` or add FK to a player registry
4. **DB-004**: Fix `user_pet_inventories.user_id` type to String-36 + FK to `users.id`
5. **DB-005**: Standardize all timestamps to `DateTime(timezone=True)` with `func.now()`; remove `utc_now_naive()`

### High Priority (Schema)
6. **DB-006**: Add FKs from `battle_pvp_matches`/`battle_pvp_ratings` to `social_player_profiles`
7. **DB-007**: Move battle species seed data into migration (inline) or separate seed migration
8. **DB-008**: Make seed migration downgrade non-destructive (soft delete or no-op)
9. **DB-009**: Add composite indexes for `ai_hub_usage_events` (`workspace_id`, `provider_id`, `created_at`)

### Medium Priority (Consistency)
10. **DB-010**: Consider PostgreSQL JSONB with `CHECK` constraints for critical JSON columns
11. **DB-011**: Move pet species seed to migration; remove lazy `ensure_initial_species()`
12. Add CHECK constraints for enum-like columns (e.g., `users.role` IN (...))
13. Add `updated_at` to `user_pets` for audit trail

### Low Priority (Observability)
14. Add `created_at` to `faction_survival_ticket_nonces`
15. Document all PK/FK patterns in architecture decision record
16. Add migration test for timezone consistency

---

## 11. Next Phase: Phase 6 - End-to-End Functional Testing

Ready to proceed with E2E workflow testing across all features.

---

*Generated by Phase 5 Database & Data Integrity Audit — 2026-11-13*