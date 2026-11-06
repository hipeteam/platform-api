"""season reset equalize all player creatures and resources to starter level

Revision ID: 20261106173000
Revises: 20261103144000
Create Date: 2026-11-06 17:30:00
"""

from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect

revision = "20261106173000"
down_revision = "20261103144000"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    inspector = inspect(bind)
    existing_tables = set(inspector.get_table_names())

    # 1. Equalize Player Creatures to Starter Level 1 (0 XP, Lv 1, Tier 1, Base Stats)
    if "player_creatures" in existing_tables:
        op.execute(
            """
            UPDATE player_creatures
            SET level = 1,
                xp = 0,
                evolution_tier = 1,
                current_hp = 500,
                max_hp = 500,
                attack = 85,
                defense = 50,
                speed = 60,
                bond = 10
            """
        )

    # 2. Equalize Player Social Profiles (Reset coins & arena scores to starter standards)
    if "social_player_profiles" in existing_tables:
        op.execute(
            """
            UPDATE social_player_profiles
            SET coins = 200,
                arena_score = 1000,
                defense_power = 150
            """
        )

    # 3. Clear Stale Battle Records so win/loss histories start fresh
    if "battle_records" in existing_tables:
        op.execute("DELETE FROM battle_records")

    # 4. Equalize Love Lab / Virtual Pets to Baby Stage Lv 1
    if "user_pets" in existing_tables:
        op.execute(
            """
            UPDATE user_pets
            SET stage = 'baby',
                level = 1,
                xp = 0,
                affection = 10,
                hunger = 100,
                cleanliness = 100,
                happiness = 100
            """
        )

    if "user_pet_action_logs" in existing_tables:
        op.execute("DELETE FROM user_pet_action_logs")


def downgrade() -> None:
    # Irreversible season equalization reset
    pass
