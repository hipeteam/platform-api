"""initial production schema — explicit DDL for all tables

Revision ID: 202611100001
Revises: (none — base migration)
Create Date: 2026-11-08

This is the definitive initial schema migration for a fresh production database.
It uses explicit op.create_table / op.create_index calls so the schema is
deterministic regardless of the state of the Python models at migration time.

Tables created (in dependency order):
  Core:
    roles, users, anima_cloud_saves
  Backlog2Redmine:
    versions, version_changelog_items
  Battle Pet World (GoPet Online):
    battle_species_catalog, player_creatures, battle_records,
    battle_pvp_ratings, battle_pvp_matches, social_player_profiles
  Love Lab / Virtual Pet:
    love_experiences, love_experience_assets,
    pet_species_catalog, user_pets, user_pet_inventories, user_pet_action_logs
  Slither Arena:
    slither_score_records, slither_player_careers
  AI Hub:
    user_identities, ai_hub_workspaces, ai_hub_workspace_memberships,
    ai_hub_providers, ai_hub_provider_accounts, ai_hub_credential_references,
    ai_hub_usage_events, ai_hub_routing_policies, ai_hub_gateway_api_keys,
    ai_hub_activity_events, ai_hub_platform_quota_resets,
    ai_hub_user_quotas, ai_hub_user_quota_agents
"""

from alembic import op
import sqlalchemy as sa

revision = "202611100001"
down_revision = "20261029090000"
branch_labels = None
depends_on = None


def upgrade() -> None:
    # ------------------------------------------------------------------ #
    # 1. RBAC                                                              #
    # ------------------------------------------------------------------ #
    op.create_table(
        "roles",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("code", sa.String(40), nullable=False, unique=True),
        sa.Column("name", sa.String(100), nullable=False),
        sa.Column("description", sa.String(255), nullable=True),
        sa.Column("permissions_json", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("is_system", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.UniqueConstraint("code", name="uq_roles_code"),
    )
    op.create_index("ix_roles_code", "roles", ["code"])

    # ------------------------------------------------------------------ #
    # 2. Users                                                             #
    # ------------------------------------------------------------------ #
    op.create_table(
        "users",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column("username", sa.String(50), nullable=False),
        sa.Column("email", sa.String(120), nullable=False),
        sa.Column("display_name", sa.String(100), nullable=False),
        sa.Column("password_hash", sa.String(255), nullable=False),
        sa.Column("role", sa.String(32), nullable=False, server_default="member"),
        sa.Column("permissions_json", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("starter_claimed", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("password_must_change", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("last_login_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column(
            "updated_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
            onupdate=sa.func.now(),
        ),
        sa.UniqueConstraint("username", name="uq_users_username"),
        sa.UniqueConstraint("email", name="uq_users_email"),
    )
    op.create_index("ix_users_username", "users", ["username"])
    op.create_index("ix_users_email", "users", ["email"])

    # ------------------------------------------------------------------ #
    # 3. Anima Cloud Saves (bound to users)                                #
    # ------------------------------------------------------------------ #
    op.create_table(
        "anima_cloud_saves",
        sa.Column(
            "user_id",
            sa.String(36),
            sa.ForeignKey("users.id", ondelete="CASCADE"),
            primary_key=True,
        ),
        sa.Column("revision", sa.Integer(), nullable=False, server_default="1"),
        sa.Column("snapshot", sa.JSON(), nullable=False),
        sa.Column(
            "updated_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
            onupdate=sa.func.now(),
        ),
    )

    # ------------------------------------------------------------------ #
    # 4. Backlog2Redmine — Versions                                        #
    # ------------------------------------------------------------------ #
    op.create_table(
        "versions",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "product_slug",
            sa.String(100),
            nullable=False,
            server_default="backlog2redmine",
        ),
        sa.Column("name", sa.String(100), nullable=False),
        sa.Column("description", sa.Text(), nullable=True),
        sa.Column("version_number", sa.String(50), nullable=False),
        sa.Column("is_latest", sa.Boolean(), nullable=True, server_default=sa.false()),
        sa.Column("release_date", sa.DateTime(timezone=True), nullable=True),
        sa.Column("download_url", sa.String(500), nullable=True),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=True,
            server_default=sa.func.now(),
        ),
        sa.Column("updated_at", sa.DateTime(timezone=True), nullable=True),
    )
    op.create_index("ix_versions_id", "versions", ["id"])
    op.create_index("ix_versions_name", "versions", ["name"])
    op.create_index("ix_versions_product_slug", "versions", ["product_slug"])
    op.create_index("ix_versions_version_number", "versions", ["version_number"])
    op.create_index("ix_versions_is_latest", "versions", ["is_latest"])
    # Partial unique index: at most one is_latest per product
    op.create_index(
        "uq_versions_product_single_latest",
        "versions",
        ["product_slug", "is_latest"],
        unique=True,
        postgresql_where=sa.text("is_latest = true"),
        sqlite_where=sa.text("is_latest = 1"),
    )
    op.create_index(
        "uq_versions_product_version_number",
        "versions",
        ["product_slug", "version_number"],
        unique=True,
    )

    op.create_table(
        "version_changelog_items",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "version_id",
            sa.Integer(),
            sa.ForeignKey("versions.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column("type", sa.String(50), nullable=True),
        sa.Column("text", sa.Text(), nullable=False),
        sa.Column("level", sa.Integer(), nullable=True, server_default="0"),
        sa.Column("order_index", sa.Integer(), nullable=True, server_default="0"),
    )
    op.create_index("ix_version_changelog_items_id", "version_changelog_items", ["id"])
    op.create_index(
        "ix_version_changelog_items_version_id",
        "version_changelog_items",
        ["version_id"],
    )

    # ------------------------------------------------------------------ #
    # 5. Battle Pet World (GoPet Online)                                   #
    # ------------------------------------------------------------------ #
    op.create_table(
        "battle_species_catalog",
        sa.Column("id", sa.String(50), primary_key=True),
        sa.Column("name", sa.String(100), nullable=False),
        sa.Column("title", sa.String(100), nullable=False),
        sa.Column("description", sa.Text(), nullable=False),
        sa.Column(
            "element",
            sa.Enum(
                "fire", "water", "earth", "lightning", "ice", "nature", "dark", "light",
                name="elementtype",
            ),
            nullable=False,
            server_default="fire",
        ),
        sa.Column(
            "role",
            sa.Enum(
                "attacker", "tank", "assassin", "support", "controller",
                name="combatrole",
            ),
            nullable=False,
            server_default="attacker",
        ),
        sa.Column("is_starter", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("base_hp", sa.Integer(), nullable=False, server_default="500"),
        sa.Column("base_atk", sa.Integer(), nullable=False, server_default="85"),
        sa.Column("base_def", sa.Integer(), nullable=False, server_default="50"),
        sa.Column("base_spd", sa.Integer(), nullable=False, server_default="60"),
        sa.Column("base_crit_rate", sa.Float(), nullable=False, server_default="0.05"),
        sa.Column("skills", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("evolution_line", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("asset_bundle_id", sa.String(100), nullable=False),
    )

    op.create_table(
        "player_creatures",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column("guest_id", sa.String(64), nullable=False),
        sa.Column(
            "species_id",
            sa.String(50),
            sa.ForeignKey("battle_species_catalog.id"),
            nullable=False,
        ),
        sa.Column("nickname", sa.String(100), nullable=False),
        sa.Column("level", sa.Integer(), nullable=False, server_default="1"),
        sa.Column("xp", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("evolution_tier", sa.Integer(), nullable=False, server_default="1"),
        sa.Column("is_in_team", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("team_position", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("current_hp", sa.Integer(), nullable=False, server_default="500"),
        sa.Column("max_hp", sa.Integer(), nullable=False, server_default="500"),
        sa.Column("attack", sa.Integer(), nullable=False, server_default="85"),
        sa.Column("defense", sa.Integer(), nullable=False, server_default="50"),
        sa.Column("speed", sa.Integer(), nullable=False, server_default="60"),
        sa.Column("bond", sa.Integer(), nullable=False, server_default="10"),
        sa.Column("created_at", sa.DateTime(), nullable=False),
        sa.Column("last_trained_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_player_creatures_guest_id", "player_creatures", ["guest_id"])
    op.create_index("ix_player_creatures_species_id", "player_creatures", ["species_id"])

    op.create_table(
        "battle_records",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column("guest_id", sa.String(64), nullable=False),
        sa.Column("opponent_name", sa.String(100), nullable=False),
        sa.Column("battle_type", sa.String(30), nullable=False, server_default="pve_wild"),
        sa.Column("is_victory", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("coins_reward", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("xp_reward", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("combat_log", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("created_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_battle_records_guest_id", "battle_records", ["guest_id"])

    op.create_table(
        "battle_pvp_ratings",
        sa.Column("guest_id", sa.String(64), primary_key=True),
        sa.Column("rating", sa.Integer(), nullable=False, server_default="1000"),
        sa.Column("wins", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("losses", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("streak", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("updated_at", sa.DateTime(), nullable=False),
    )

    op.create_table(
        "battle_pvp_matches",
        sa.Column("id", sa.String(50), primary_key=True),
        sa.Column("room_id", sa.String(100), nullable=False),
        sa.Column("player_a_guest_id", sa.String(64), nullable=False),
        sa.Column("player_b_guest_id", sa.String(64), nullable=False),
        sa.Column("winner_guest_id", sa.String(64), nullable=True),
        sa.Column("status", sa.String(20), nullable=False, server_default="FINISHED"),
        sa.Column("turns_total", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("rating_changes", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("combat_log", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("settled_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_battle_pvp_matches_room_id", "battle_pvp_matches", ["room_id"])
    op.create_index("ix_battle_pvp_matches_player_a_guest_id", "battle_pvp_matches", ["player_a_guest_id"])
    op.create_index("ix_battle_pvp_matches_player_b_guest_id", "battle_pvp_matches", ["player_b_guest_id"])
    op.create_index("ix_battle_pvp_matches_winner_guest_id", "battle_pvp_matches", ["winner_guest_id"])

    op.create_table(
        "social_player_profiles",
        sa.Column("guest_id", sa.String(64), primary_key=True),
        sa.Column("display_name", sa.String(100), nullable=False, server_default="Creature Tamer"),
        sa.Column("avatar_species_id", sa.String(50), nullable=False, server_default="ember_wolf"),
        sa.Column("coins", sa.Integer(), nullable=False, server_default="200"),
        sa.Column("arena_score", sa.Integer(), nullable=False, server_default="1000"),
        sa.Column("habitat_theme", sa.String(50), nullable=False, server_default="volcanic_den"),
        sa.Column("defense_power", sa.Integer(), nullable=False, server_default="150"),
        sa.Column("last_active_at", sa.DateTime(), nullable=False),
    )

    # ------------------------------------------------------------------ #
    # 6. Love Lab / Virtual Pet                                            #
    # ------------------------------------------------------------------ #
    op.create_table(
        "love_experiences",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column(
            "owner_id",
            sa.String(36),
            sa.ForeignKey("users.id", ondelete="SET NULL"),
            nullable=True,
        ),
        sa.Column(
            "type",
            sa.Enum("confession", "love_page", "mystery_gift", name="loveexperiencetype"),
            nullable=False,
            server_default="confession",
        ),
        sa.Column("title", sa.String(255), nullable=False, server_default="Our Little Secret"),
        sa.Column("slug", sa.String(64), nullable=False, unique=True),
        sa.Column("recipient_name", sa.String(100), nullable=False, server_default="My Love"),
        sa.Column(
            "status",
            sa.Enum("draft", "published", "archived", name="loveexperiencestatus"),
            nullable=False,
            server_default="draft",
        ),
        sa.Column("theme_config", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column("content_config", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column("recipient_passcode_hash", sa.String(255), nullable=True),
        sa.Column("view_count", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("accepted_at", sa.DateTime(), nullable=True),
        sa.Column("created_at", sa.DateTime(), nullable=False),
        sa.Column("updated_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_love_experiences_owner_id", "love_experiences", ["owner_id"])
    op.create_index("ix_love_experiences_slug", "love_experiences", ["slug"], unique=True)

    op.create_table(
        "love_experience_assets",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column(
            "experience_id",
            sa.String(36),
            sa.ForeignKey("love_experiences.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column("file_path", sa.String(500), nullable=False),
        sa.Column("media_type", sa.String(50), nullable=False, server_default="image"),
        sa.Column("file_size_bytes", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("created_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_love_experience_assets_experience_id", "love_experience_assets", ["experience_id"])

    op.create_table(
        "pet_species_catalog",
        sa.Column("id", sa.String(50), primary_key=True),
        sa.Column("display_name", sa.String(100), nullable=False),
        sa.Column("description", sa.Text(), nullable=False),
        sa.Column("base_stats", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column("growth_requirements", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column("asset_bundle_id", sa.String(100), nullable=False),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
    )

    op.create_table(
        "user_pets",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column("user_id", sa.String(100), nullable=False, server_default="default_caretaker"),
        sa.Column(
            "species_id",
            sa.String(50),
            sa.ForeignKey("pet_species_catalog.id"),
            nullable=False,
        ),
        sa.Column("name", sa.String(100), nullable=False, server_default="Buddy"),
        sa.Column(
            "stage",
            sa.Enum("baby", "teen", "adult", "ascended", name="petstage"),
            nullable=False,
            server_default="baby",
        ),
        sa.Column("level", sa.Integer(), nullable=False, server_default="1"),
        sa.Column("xp", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("hunger", sa.Float(), nullable=False, server_default="80.0"),
        sa.Column("happiness", sa.Float(), nullable=False, server_default="80.0"),
        sa.Column("energy", sa.Float(), nullable=False, server_default="90.0"),
        sa.Column("cleanliness", sa.Float(), nullable=False, server_default="85.0"),
        sa.Column("health", sa.Float(), nullable=False, server_default="95.0"),
        sa.Column("affection", sa.Float(), nullable=False, server_default="20.0"),
        sa.Column(
            "mood",
            sa.Enum("happy", "neutral", "hungry", "sleepy", "sick", "excited", name="petmood"),
            nullable=False,
            server_default="happy",
        ),
        sa.Column("is_sleeping", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("sleep_started_at", sa.DateTime(), nullable=True),
        sa.Column("version", sa.Integer(), nullable=False, server_default="1"),
        sa.Column("last_evaluated_at", sa.DateTime(), nullable=False),
        sa.Column("adopted_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_user_pets_user_id", "user_pets", ["user_id"])
    op.create_index("ix_user_pets_species_id", "user_pets", ["species_id"])
    op.create_index("ix_user_pets_last_evaluated_at", "user_pets", ["last_evaluated_at"])

    op.create_table(
        "user_pet_inventories",
        sa.Column("id", sa.String(36), primary_key=True),
        sa.Column("user_id", sa.String(100), nullable=False),
        sa.Column("item_id", sa.String(50), nullable=False),
        sa.Column("category", sa.String(50), nullable=False, server_default="food"),
        sa.Column("quantity", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("updated_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_user_pet_inventories_user_id", "user_pet_inventories", ["user_id"])

    op.create_table(
        "user_pet_action_logs",
        sa.Column("id", sa.Integer(), primary_key=True, autoincrement=True),
        sa.Column(
            "pet_id",
            sa.String(36),
            sa.ForeignKey("user_pets.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column(
            "action_type",
            sa.Enum(
                "feed", "play", "bathe", "sleep", "heal", "level_up", "evolve",
                name="petactiontype",
            ),
            nullable=False,
        ),
        sa.Column("stat_deltas", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column("item_consumed_id", sa.String(50), nullable=True),
        sa.Column("created_at", sa.DateTime(), nullable=False),
    )
    op.create_index("ix_user_pet_action_logs_pet_id", "user_pet_action_logs", ["pet_id"])
    op.create_index("ix_user_pet_action_logs_created_at", "user_pet_action_logs", ["created_at"])

    # ------------------------------------------------------------------ #
    # 7. Slither Arena                                                     #
    # ------------------------------------------------------------------ #
    op.create_table(
        "slither_score_records",
        sa.Column("id", sa.String(50), primary_key=True),
        sa.Column("player_name", sa.String(60), nullable=False),
        sa.Column("score", sa.Integer(), nullable=False),
        sa.Column("kills", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("max_length", sa.Integer(), nullable=False, server_default="16"),
        sa.Column("skin_id", sa.String(50), nullable=False, server_default="gold"),
        sa.Column("match_duration_seconds", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("was_top1", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index("ix_slither_score_records_player_name", "slither_score_records", ["player_name"])
    op.create_index("ix_slither_score_records_score", "slither_score_records", ["score"])
    op.create_index("ix_slither_score_records_created_at", "slither_score_records", ["created_at"])

    op.create_table(
        "slither_player_careers",
        sa.Column("player_name", sa.String(60), primary_key=True),
        sa.Column("highest_score", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("highest_kills", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("max_length", sa.Integer(), nullable=False, server_default="16"),
        sa.Column("total_matches", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("total_kills", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("total_score", sa.BigInteger(), nullable=False, server_default="0"),
        sa.Column("used_skins", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("achievements", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column("last_played_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index("ix_slither_player_careers_highest_score", "slither_player_careers", ["highest_score"])

    # ------------------------------------------------------------------ #
    # 8. AI Hub — Identity layer (must be before workspace memberships)    #
    # ------------------------------------------------------------------ #
    op.create_table(
        "user_identities",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("issuer", sa.String(500), nullable=False),
        sa.Column("subject", sa.String(255), nullable=False),
        sa.Column("email", sa.String(320), nullable=True),
        sa.Column("display_name", sa.String(255), nullable=True),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column("last_seen_at", sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint("issuer", "subject", name="uq_user_identity_issuer_subject"),
    )
    op.create_index("ix_user_identity_subject", "user_identities", ["subject"])

    # ------------------------------------------------------------------ #
    # 9. AI Hub — Workspaces                                               #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_workspaces",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("name", sa.String(255), nullable=False),
        sa.Column("slug", sa.String(120), nullable=False, unique=True),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
    )
    op.create_index("ix_ai_hub_workspaces_slug", "ai_hub_workspaces", ["slug"], unique=True)

    op.create_table(
        "ai_hub_workspace_memberships",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "workspace_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column(
            "user_identity_id",
            sa.Integer(),
            sa.ForeignKey("user_identities.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column("role", sa.String(40), nullable=False, server_default="member"),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.UniqueConstraint(
            "workspace_id", "user_identity_id", name="uq_ai_hub_workspace_member"
        ),
    )
    op.create_index(
        "ix_ai_hub_workspace_membership_user",
        "ai_hub_workspace_memberships",
        ["user_identity_id"],
    )

    # ------------------------------------------------------------------ #
    # 10. AI Hub — Providers & accounts                                    #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_providers",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("key", sa.String(120), nullable=False, unique=True),
        sa.Column("display_name", sa.String(255), nullable=False),
        sa.Column("enabled", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("capabilities_json", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
    )
    op.create_index("ix_ai_hub_providers_key", "ai_hub_providers", ["key"], unique=True)

    op.create_table(
        "ai_hub_provider_accounts",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "workspace_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column(
            "provider_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_providers.id", ondelete="RESTRICT"),
            nullable=False,
        ),
        sa.Column("name", sa.String(255), nullable=False),
        sa.Column("state", sa.String(30), nullable=False, server_default="UNKNOWN"),
        sa.Column("enabled", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column("updated_at", sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint(
            "workspace_id",
            "provider_id",
            "name",
            name="uq_ai_hub_account_workspace_provider_name",
        ),
    )
    op.create_index("ix_ai_hub_account_workspace", "ai_hub_provider_accounts", ["workspace_id"])

    op.create_table(
        "ai_hub_credential_references",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "account_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_provider_accounts.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column("secret_ref", sa.String(500), nullable=False),
        sa.Column("status", sa.String(30), nullable=False, server_default="UNKNOWN"),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column("rotated_at", sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint("account_id", name="uq_ai_hub_credential_account"),
    )

    # ------------------------------------------------------------------ #
    # 11. AI Hub — Usage events                                            #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_usage_events",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "workspace_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column(
            "provider_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_providers.id", ondelete="RESTRICT"),
            nullable=True,
        ),
        sa.Column(
            "account_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_provider_accounts.id", ondelete="SET NULL"),
            nullable=True,
        ),
        sa.Column("model", sa.String(160), nullable=False),
        sa.Column("source", sa.String(30), nullable=False, server_default="UNKNOWN"),
        sa.Column("input_tokens", sa.Integer(), nullable=True),
        sa.Column("output_tokens", sa.Integer(), nullable=True),
        sa.Column("estimated_cost", sa.Numeric(24, 8), nullable=True),
        sa.Column("status", sa.String(30), nullable=False),
        sa.Column("request_id", sa.String(120), nullable=True),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
    )
    op.create_index(
        "ix_ai_hub_usage_workspace_time", "ai_hub_usage_events", ["workspace_id", "created_at"]
    )
    op.create_index("ix_ai_hub_usage_events_request_id", "ai_hub_usage_events", ["request_id"])

    # ------------------------------------------------------------------ #
    # 12. AI Hub — Routing policies & gateway keys                         #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_routing_policies",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "workspace_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column(
            "provider_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_providers.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column("mode", sa.String(30), nullable=False, server_default="MANUAL"),
        sa.Column("allow_fallback", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column("updated_at", sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint(
            "workspace_id", "provider_id", name="uq_ai_hub_routing_workspace_provider"
        ),
    )

    op.create_table(
        "ai_hub_gateway_api_keys",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "workspace_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column("name", sa.String(255), nullable=False),
        sa.Column("key_hash", sa.String(128), nullable=False, unique=True),
        sa.Column("scopes_json", sa.JSON(), nullable=False, server_default="[]"),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column("revoked_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
    )
    op.create_index(
        "ix_ai_hub_gateway_key_workspace", "ai_hub_gateway_api_keys", ["workspace_id"]
    )

    # ------------------------------------------------------------------ #
    # 13. AI Hub — Activity events                                         #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_activity_events",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "workspace_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"),
            nullable=False,
        ),
        sa.Column(
            "actor_user_identity_id",
            sa.Integer(),
            sa.ForeignKey("user_identities.id", ondelete="SET NULL"),
            nullable=True,
        ),
        sa.Column("action", sa.String(120), nullable=False),
        sa.Column("resource_type", sa.String(80), nullable=False),
        sa.Column("resource_id", sa.String(120), nullable=True),
        sa.Column("request_id", sa.String(120), nullable=True),
        sa.Column("metadata_json", sa.JSON(), nullable=False, server_default="{}"),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
    )
    op.create_index(
        "ix_ai_hub_activity_workspace_time",
        "ai_hub_activity_events",
        ["workspace_id", "created_at"],
    )
    op.create_index(
        "ix_ai_hub_activity_events_request_id", "ai_hub_activity_events", ["request_id"]
    )

    # ------------------------------------------------------------------ #
    # 14. AI Hub — Platform quota resets                                   #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_platform_quota_resets",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("platform_key", sa.String(80), nullable=False, unique=True),
        sa.Column("platform_name", sa.String(120), nullable=False),
        sa.Column("reset_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column("timezone", sa.String(80), nullable=False, server_default="Asia/Ho_Chi_Minh"),
        sa.Column("note", sa.Text(), nullable=False, server_default=""),
        sa.Column("source", sa.String(20), nullable=False, server_default="MANUAL"),
        sa.Column(
            "updated_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
            onupdate=sa.func.now(),
        ),
    )
    op.create_index(
        "ix_ai_hub_platform_quota_resets_platform_key",
        "ai_hub_platform_quota_resets",
        ["platform_key"],
        unique=True,
    )

    # ------------------------------------------------------------------ #
    # 15. AI Hub — User quota records                                      #
    # ------------------------------------------------------------------ #
    op.create_table(
        "ai_hub_user_quotas",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("platform_key", sa.String(80), nullable=False),
        sa.Column("account_name", sa.String(120), nullable=False),
        sa.Column("user_email", sa.String(120), nullable=True),
        sa.Column("plan_tier", sa.String(80), nullable=False, server_default="Free"),
        sa.Column("quota_remaining", sa.Integer(), nullable=True),
        sa.Column("quota_limit", sa.Integer(), nullable=True),
        sa.Column("quota_unit", sa.String(40), nullable=False, server_default="requests"),
        sa.Column("reset_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column("timezone", sa.String(80), nullable=False, server_default="Asia/Ho_Chi_Minh"),
        sa.Column("cooldown_until", sa.DateTime(timezone=True), nullable=True),
        sa.Column("status", sa.String(30), nullable=False, server_default="ACTIVE"),
        sa.Column("source", sa.String(30), nullable=False, server_default="MANUAL"),
        sa.Column(
            "sync_policy_note",
            sa.String(255),
            nullable=False,
            server_default=(
                "Policy-compliant passive sync only; "
                "active scraping prohibited to prevent ban"
            ),
        ),
        sa.Column("note", sa.Text(), nullable=False, server_default=""),
        sa.Column("telemetry_json", sa.JSON(), nullable=True),
        sa.Column("quota_windows_json", sa.JSON(), nullable=True),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column(
            "updated_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
            onupdate=sa.func.now(),
        ),
        sa.UniqueConstraint(
            "platform_key", "account_name", name="uq_ai_hub_user_quotas_platform_account"
        ),
    )
    op.create_index(
        "ix_ai_hub_user_quotas_platform_key", "ai_hub_user_quotas", ["platform_key"]
    )

    op.create_table(
        "ai_hub_user_quota_agents",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column(
            "quota_id",
            sa.Integer(),
            sa.ForeignKey("ai_hub_user_quotas.id", ondelete="CASCADE"),
            nullable=False,
            unique=True,
        ),
        sa.Column("token_hash", sa.String(64), nullable=False, unique=True),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column("last_seen_at", sa.DateTime(timezone=True), nullable=True),
    )


def downgrade() -> None:
    # Drop in reverse dependency order
    op.drop_table("ai_hub_user_quota_agents")
    op.drop_table("ai_hub_user_quotas")
    op.drop_table("ai_hub_platform_quota_resets")
    op.drop_table("ai_hub_activity_events")
    op.drop_table("ai_hub_gateway_api_keys")
    op.drop_table("ai_hub_routing_policies")
    op.drop_table("ai_hub_usage_events")
    op.drop_table("ai_hub_credential_references")
    op.drop_table("ai_hub_provider_accounts")
    op.drop_table("ai_hub_providers")
    op.drop_table("ai_hub_workspace_memberships")
    op.drop_table("ai_hub_workspaces")
    op.drop_table("user_identities")
    op.drop_table("slither_player_careers")
    op.drop_table("slither_score_records")
    op.drop_table("user_pet_action_logs")
    op.drop_table("user_pet_inventories")
    op.drop_table("user_pets")
    op.drop_table("pet_species_catalog")
    op.drop_table("love_experience_assets")
    op.drop_table("love_experiences")
    op.drop_table("social_player_profiles")
    op.drop_table("battle_pvp_matches")
    op.drop_table("battle_pvp_ratings")
    op.drop_table("battle_records")
    op.drop_table("player_creatures")
    op.drop_table("battle_species_catalog")
    op.drop_table("version_changelog_items")
    op.drop_table("versions")
    op.drop_table("anima_cloud_saves")
    op.drop_table("users")
    op.drop_table("roles")
    # Drop Postgres enums created above
    for enum_name in (
        "elementtype",
        "combatrole",
        "loveexperiencetype",
        "loveexperiencestatus",
        "petstage",
        "petmood",
        "petactiontype",
    ):
        op.execute(f"DROP TYPE IF EXISTS {enum_name}")
