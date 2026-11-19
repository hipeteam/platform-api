-- 0014_rls_and_index_hardening.sql
-- Wave 7 Supabase hardening:
--   (a) enable RLS on all public tables (deny-all for anon/authenticated; owner/sqlx unaffected)
--   (b) add 6 missing foreign-key indexes (Supabase Performance Advisor)
--   (c) drop 6 duplicate indexes
-- Idempotent and safe on fresh local Postgres, CI, and production Supabase.
-- sqlx runs each migration in its own transaction; do not add BEGIN/COMMIT.

-- ============================================================
-- (a) RLS: enable on ALL public tables + deny-all for client roles
--     - Table owner (and BYPASSRLS roles) are not affected by ENABLE RLS
--       (FORCE is intentionally not used) so sqlx/service-role access keeps working.
--     - anon/authenticated get no permissive policy => denied by default.
--     - Role/policy guards make this safe on non-Supabase Postgres/CI.
-- ============================================================
DO $$
DECLARE
    r record;
    has_anon boolean;
    has_auth boolean;
BEGIN
    SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'anon')          INTO has_anon;
    SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'authenticated') INTO has_auth;

    FOR r IN
        SELECT tablename FROM pg_tables WHERE schemaname = 'public'
    LOOP
        EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', r.tablename);

        IF has_anon OR has_auth THEN
            IF NOT EXISTS (
                SELECT 1 FROM pg_policies
                WHERE schemaname = 'public'
                  AND tablename  = r.tablename
                  AND policyname = 'deny_all_client_roles'
            ) THEN
                IF has_anon AND has_auth THEN
                    EXECUTE format(
                        'CREATE POLICY deny_all_client_roles ON public.%I FOR ALL TO anon, authenticated USING (false) WITH CHECK (false)',
                        r.tablename);
                ELSIF has_anon THEN
                    EXECUTE format(
                        'CREATE POLICY deny_all_client_roles ON public.%I FOR ALL TO anon USING (false) WITH CHECK (false)',
                        r.tablename);
                ELSE
                    EXECUTE format(
                        'CREATE POLICY deny_all_client_roles ON public.%I FOR ALL TO authenticated USING (false) WITH CHECK (false)',
                        r.tablename);
                END IF;
            END IF;
        END IF;
    END LOOP;
END $$;

-- ============================================================
-- (b) Missing foreign-key indexes
-- ============================================================
CREATE INDEX IF NOT EXISTS ix_agentflow_run_steps_agent_id
    ON public.agentflow_run_steps (agent_id);

CREATE INDEX IF NOT EXISTS ix_ai_hub_activity_events_actor_user_identity_id
    ON public.ai_hub_activity_events (actor_user_identity_id);

CREATE INDEX IF NOT EXISTS ix_ai_hub_provider_accounts_provider_id
    ON public.ai_hub_provider_accounts (provider_id);

CREATE INDEX IF NOT EXISTS ix_ai_hub_routing_policies_provider_id
    ON public.ai_hub_routing_policies (provider_id);

CREATE INDEX IF NOT EXISTS ix_ai_hub_usage_events_account_id
    ON public.ai_hub_usage_events (account_id);

CREATE INDEX IF NOT EXISTS ix_ai_hub_usage_events_provider_id
    ON public.ai_hub_usage_events (provider_id);

-- ============================================================
-- (c) Drop duplicate indexes (safe if names differ / absent)
-- ============================================================
-- Self-duplicates or redundant with UNIQUE constraints.
DROP INDEX IF EXISTS public.ix_ai_hub_platform_quota_resets_platform_key;
DROP INDEX IF EXISTS public.ix_ai_hub_workspaces_slug;
DROP INDEX IF EXISTS public.ix_love_experiences_slug;

-- Alembic-vs-sqlx / redundant single-column duplicates.
DROP INDEX IF EXISTS public.ix_ai_hub_providers_key;
DROP INDEX IF EXISTS public.ix_ai_hub_usage_events_workspace_id;
DROP INDEX IF EXISTS public.ix_ai_hub_activity_events_workspace_id;