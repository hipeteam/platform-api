-- 0013_drop_retired_games.sql
-- Wave 7: drop retired game tables after code removal in earlier waves.
-- Keeps migrations/0008_create_pet_world_tables.sql untouched to preserve
-- _sqlx_migrations checksum (version 8) on databases already migrated.
-- Idempotent and safe on fresh, CI, and production databases.
-- sqlx runs each migration in its own transaction; do not add BEGIN/COMMIT.

-- Children before parents / dependents.
DROP TABLE IF EXISTS public.user_pet_action_logs CASCADE;             -- FK -> user_pets
DROP TABLE IF EXISTS public.user_pet_inventories CASCADE;             -- FK -> user_pets
DROP TABLE IF EXISTS public.user_pets CASCADE;                        -- FK -> pet_species_catalog
DROP TABLE IF EXISTS public.pet_species_catalog CASCADE;
DROP TABLE IF EXISTS public.faction_survival_ticket_nonces CASCADE;