"""create battle pets and love pets tables

Revision ID: 20261103144000
Revises: 20261029090000
"""

from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect

revision = "20261103144000"
down_revision = "20261029090000"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    inspector = inspect(bind)
    existing_tables = set(inspector.get_table_names())

    # --- Battle Pets Domain ---
    if "battle_species_catalog" not in existing_tables:
        op.create_table(
            "battle_species_catalog",
            sa.Column("id", sa.String(length=50), nullable=False),
            sa.Column("name", sa.String(length=100), nullable=False),
            sa.Column("title", sa.String(length=100), nullable=False),
            sa.Column("description", sa.Text(), nullable=False),
            sa.Column("element", sa.String(length=20), nullable=False),
            sa.Column("role", sa.String(length=20), nullable=False),
            sa.Column("is_starter", sa.Boolean(), nullable=False, server_default=sa.false()),
            sa.Column("base_hp", sa.Integer(), nullable=False, server_default="500"),
            sa.Column("base_atk", sa.Integer(), nullable=False, server_default="85"),
            sa.Column("base_def", sa.Integer(), nullable=False, server_default="50"),
            sa.Column("base_spd", sa.Integer(), nullable=False, server_default="60"),
            sa.Column("base_crit_rate", sa.Float(), nullable=False, server_default="0.05"),
            sa.Column("skills", sa.JSON(), nullable=False),
            sa.Column("evolution_line", sa.JSON(), nullable=False),
            sa.Column("asset_bundle_id", sa.String(length=100), nullable=False),
            sa.PrimaryKeyConstraint("id"),
        )

    if "player_creatures" not in existing_tables:
        op.create_table(
            "player_creatures",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("guest_id", sa.String(length=64), nullable=False),
            sa.Column("species_id", sa.String(length=50), nullable=False),
            sa.Column("nickname", sa.String(length=100), nullable=False),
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
            sa.ForeignKeyConstraint(["species_id"], ["battle_species_catalog.id"]),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_player_creatures_guest_id", "player_creatures", ["guest_id"])
        op.create_index("ix_player_creatures_species_id", "player_creatures", ["species_id"])

    if "battle_records" not in existing_tables:
        op.create_table(
            "battle_records",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("guest_id", sa.String(length=64), nullable=False),
            sa.Column("opponent_name", sa.String(length=100), nullable=False),
            sa.Column("battle_type", sa.String(length=30), nullable=False, server_default="pve_wild"),
            sa.Column("is_victory", sa.Boolean(), nullable=False, server_default=sa.true()),
            sa.Column("coins_reward", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("xp_reward", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("combat_log", sa.JSON(), nullable=False),
            sa.Column("created_at", sa.DateTime(), nullable=False),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_battle_records_guest_id", "battle_records", ["guest_id"])

    if "social_player_profiles" not in existing_tables:
        op.create_table(
            "social_player_profiles",
            sa.Column("guest_id", sa.String(length=64), nullable=False),
            sa.Column("display_name", sa.String(length=100), nullable=False, server_default="Creature Tamer"),
            sa.Column("avatar_species_id", sa.String(length=50), nullable=False, server_default="ember_wolf"),
            sa.Column("coins", sa.Integer(), nullable=False, server_default="200"),
            sa.Column("arena_score", sa.Integer(), nullable=False, server_default="1000"),
            sa.Column("habitat_theme", sa.String(length=50), nullable=False, server_default="volcanic_den"),
            sa.Column("defense_power", sa.Integer(), nullable=False, server_default="150"),
            sa.Column("last_active_at", sa.DateTime(), nullable=False),
            sa.PrimaryKeyConstraint("guest_id"),
        )

    # --- Love Lab Domain ---
    if "love_experiences" not in existing_tables:
        op.create_table(
            "love_experiences",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("owner_id", sa.String(length=100), nullable=False, server_default="guest_creator"),
            sa.Column("type", sa.String(length=30), nullable=False, server_default="confession"),
            sa.Column("title", sa.String(length=255), nullable=False, server_default="Our Little Secret"),
            sa.Column("slug", sa.String(length=64), nullable=False),
            sa.Column("recipient_name", sa.String(length=100), nullable=False, server_default="My Love"),
            sa.Column("status", sa.String(length=30), nullable=False, server_default="draft"),
            sa.Column("theme_config", sa.JSON(), nullable=False),
            sa.Column("content_config", sa.JSON(), nullable=False),
            sa.Column("recipient_passcode_hash", sa.String(length=255), nullable=True),
            sa.Column("view_count", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("accepted_at", sa.DateTime(), nullable=True),
            sa.Column("created_at", sa.DateTime(), nullable=False),
            sa.Column("updated_at", sa.DateTime(), nullable=False),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_love_experiences_owner_id", "love_experiences", ["owner_id"])
        op.create_index("ix_love_experiences_slug", "love_experiences", ["slug"], unique=True)

    if "love_experience_assets" not in existing_tables:
        op.create_table(
            "love_experience_assets",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("experience_id", sa.String(length=36), nullable=False),
            sa.Column("file_path", sa.String(length=500), nullable=False),
            sa.Column("media_type", sa.String(length=50), nullable=False, server_default="image"),
            sa.Column("file_size_bytes", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("created_at", sa.DateTime(), nullable=False),
            sa.ForeignKeyConstraint(["experience_id"], ["love_experiences.id"], ondelete="CASCADE"),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_love_experience_assets_experience_id", "love_experience_assets", ["experience_id"])

    # --- Virtual Pet World Domain ---
    if "pet_species_catalog" not in existing_tables:
        op.create_table(
            "pet_species_catalog",
            sa.Column("id", sa.String(length=50), nullable=False),
            sa.Column("display_name", sa.String(length=100), nullable=False),
            sa.Column("description", sa.Text(), nullable=False),
            sa.Column("base_stats", sa.JSON(), nullable=False),
            sa.Column("growth_requirements", sa.JSON(), nullable=False),
            sa.Column("asset_bundle_id", sa.String(length=100), nullable=False),
            sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
            sa.PrimaryKeyConstraint("id"),
        )

    if "user_pets" not in existing_tables:
        op.create_table(
            "user_pets",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("user_id", sa.String(length=100), nullable=False, server_default="default_caretaker"),
            sa.Column("species_id", sa.String(length=50), nullable=False),
            sa.Column("name", sa.String(length=100), nullable=False, server_default="Buddy"),
            sa.Column("stage", sa.String(length=20), nullable=False, server_default="baby"),
            sa.Column("level", sa.Integer(), nullable=False, server_default="1"),
            sa.Column("xp", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("hunger", sa.Float(), nullable=False, server_default="80.0"),
            sa.Column("happiness", sa.Float(), nullable=False, server_default="80.0"),
            sa.Column("energy", sa.Float(), nullable=False, server_default="90.0"),
            sa.Column("cleanliness", sa.Float(), nullable=False, server_default="85.0"),
            sa.Column("health", sa.Float(), nullable=False, server_default="95.0"),
            sa.Column("affection", sa.Float(), nullable=False, server_default="20.0"),
            sa.Column("mood", sa.String(length=20), nullable=False, server_default="happy"),
            sa.Column("is_sleeping", sa.Boolean(), nullable=False, server_default=sa.false()),
            sa.Column("sleep_started_at", sa.DateTime(), nullable=True),
            sa.Column("version", sa.Integer(), nullable=False, server_default="1"),
            sa.Column("last_evaluated_at", sa.DateTime(), nullable=False),
            sa.Column("adopted_at", sa.DateTime(), nullable=False),
            sa.ForeignKeyConstraint(["species_id"], ["pet_species_catalog.id"]),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_user_pets_user_id", "user_pets", ["user_id"])
        op.create_index("ix_user_pets_species_id", "user_pets", ["species_id"])
        op.create_index("ix_user_pets_last_evaluated_at", "user_pets", ["last_evaluated_at"])

    if "user_pet_inventories" not in existing_tables:
        op.create_table(
            "user_pet_inventories",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("user_id", sa.String(length=100), nullable=False),
            sa.Column("item_id", sa.String(length=50), nullable=False),
            sa.Column("category", sa.String(length=50), nullable=False, server_default="food"),
            sa.Column("quantity", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("updated_at", sa.DateTime(), nullable=False),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_user_pet_inventories_user_id", "user_pet_inventories", ["user_id"])

    if "user_pet_action_logs" not in existing_tables:
        op.create_table(
            "user_pet_action_logs",
            sa.Column("id", sa.Integer(), primary_key=True, autoincrement=True),
            sa.Column("pet_id", sa.String(length=36), nullable=False),
            sa.Column("action_type", sa.String(length=20), nullable=False),
            sa.Column("stat_deltas", sa.JSON(), nullable=False),
            sa.Column("item_consumed_id", sa.String(length=50), nullable=True),
            sa.Column("created_at", sa.DateTime(), nullable=False),
            sa.ForeignKeyConstraint(["pet_id"], ["user_pets.id"], ondelete="CASCADE"),
            sa.PrimaryKeyConstraint("id"),
        )
        op.create_index("ix_user_pet_action_logs_pet_id", "user_pet_action_logs", ["pet_id"])
        op.create_index("ix_user_pet_action_logs_created_at", "user_pet_action_logs", ["created_at"])


def downgrade() -> None:
    op.drop_table("user_pet_action_logs")
    op.drop_table("user_pet_inventories")
    op.drop_table("user_pets")
    op.drop_table("pet_species_catalog")
    op.drop_table("love_experience_assets")
    op.drop_table("love_experiences")
    op.drop_table("social_player_profiles")
    op.drop_table("battle_records")
    op.drop_table("player_creatures")
    op.drop_table("battle_species_catalog")
