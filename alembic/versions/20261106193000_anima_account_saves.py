"""anima account cloud saves

Revision ID: 20261106193000
Revises: 20261103144000
"""

from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect

revision = "20261106193000"
down_revision = "20261103144000"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    inspector = inspect(bind)
    tables = set(inspector.get_table_names())
    if "anima_players" not in tables:
        op.create_table(
            "anima_players",
            sa.Column("id", sa.String(length=36), nullable=False),
            sa.Column("username", sa.String(length=32), nullable=False),
            sa.Column("email", sa.String(length=120), nullable=False),
            sa.Column("display_name", sa.String(length=48), nullable=False),
            sa.Column("password_hash", sa.String(length=180), nullable=False),
            sa.Column("created_at", sa.DateTime(), nullable=False),
            sa.PrimaryKeyConstraint("id"),
            sa.UniqueConstraint("username"),
            sa.UniqueConstraint("email"),
        )
    if "anima_cloud_saves" not in tables:
        op.create_table(
            "anima_cloud_saves",
            sa.Column("player_id", sa.String(length=36), nullable=False),
            sa.Column("revision", sa.Integer(), nullable=False),
            sa.Column("snapshot", sa.JSON(), nullable=False),
            sa.Column("updated_at", sa.DateTime(), nullable=False),
            sa.PrimaryKeyConstraint("player_id"),
        )


def downgrade() -> None:
    op.drop_table("anima_cloud_saves")
    op.drop_table("anima_players")
