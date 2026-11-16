"""add happy club core tables

Revision ID: 202611140001
Revises: 202611130037
Create Date: 2026-11-14
"""

from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "202611140001"
down_revision = "202611130037"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "happy_club_ticket_nonces",
        sa.Column("nonce", sa.String(length=128), primary_key=True),
        sa.Column("room_id", sa.String(length=64), nullable=False),
        sa.Column("subject_id", sa.String(length=36), nullable=False),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("consumed_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index("ix_happy_club_ticket_nonces_expires_at", "happy_club_ticket_nonces", ["expires_at"])
    op.create_index("ix_happy_club_ticket_nonces_room_id", "happy_club_ticket_nonces", ["room_id"])
    op.create_index("ix_happy_club_ticket_nonces_subject_id", "happy_club_ticket_nonces", ["subject_id"])

    op.create_table(
        "happy_club_matches",
        sa.Column("id", sa.String(length=36), primary_key=True),
        sa.Column("room_code", sa.String(length=16), nullable=False),
        sa.Column("game_type", sa.String(length=32), nullable=False),
        sa.Column("host_subject_id", sa.String(length=36), nullable=False),
        sa.Column("status", sa.String(length=24), nullable=False),
        sa.Column("player_count", sa.Integer(), nullable=False),
        sa.Column("started_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("ended_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("duration_ms", sa.Integer(), nullable=False),
        sa.Column("config_version", sa.String(length=32), nullable=False),
        sa.Column("seed", sa.String(length=64), nullable=True),
        sa.Column("result_summary", sa.JSON().with_variant(postgresql.JSONB(), "postgresql"), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False),
        sa.CheckConstraint("player_count >= 2 AND player_count <= 10", name="ck_happy_club_matches_player_count"),
        sa.CheckConstraint("ended_at >= started_at", name="ck_happy_club_matches_time_order"),
        sa.CheckConstraint("duration_ms >= 0", name="ck_happy_club_matches_duration"),
    )
    op.create_index("ix_happy_club_matches_ended_at", "happy_club_matches", ["ended_at"])
    op.create_index("ix_happy_club_matches_host_subject_id", "happy_club_matches", ["host_subject_id"])
    op.create_index("ix_happy_club_matches_game_type", "happy_club_matches", ["game_type"])

    op.create_table(
        "happy_club_match_players",
        sa.Column("id", sa.String(length=36), primary_key=True),
        sa.Column("match_id", sa.String(length=36), sa.ForeignKey("happy_club_matches.id", ondelete="CASCADE"), nullable=False),
        sa.Column("subject_id", sa.String(length=36), nullable=False),
        sa.Column("display_name_snapshot", sa.String(length=80), nullable=False),
        sa.Column("is_guest", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("score", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("placement", sa.Integer(), nullable=False),
        sa.Column("outcome", sa.String(length=24), nullable=False),
        sa.Column("safe_rounds", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("stats", sa.JSON().with_variant(postgresql.JSONB(), "postgresql"), nullable=True),
        sa.Column("connected_end_state", sa.String(length=24), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False),
        sa.UniqueConstraint("match_id", "subject_id", name="uq_happy_club_match_players_match_subject"),
        sa.CheckConstraint("score >= 0", name="ck_happy_club_match_players_score"),
        sa.CheckConstraint("placement >= 1", name="ck_happy_club_match_players_placement"),
        sa.CheckConstraint("safe_rounds >= 0", name="ck_happy_club_match_players_safe_rounds"),
    )
    op.create_index("ix_happy_club_match_players_match_id", "happy_club_match_players", ["match_id"])
    op.create_index("ix_happy_club_match_players_subject_id", "happy_club_match_players", ["subject_id"])


def downgrade() -> None:
    op.drop_index("ix_happy_club_match_players_subject_id", table_name="happy_club_match_players")
    op.drop_index("ix_happy_club_match_players_match_id", table_name="happy_club_match_players")
    op.drop_table("happy_club_match_players")

    op.drop_index("ix_happy_club_matches_game_type", table_name="happy_club_matches")
    op.drop_index("ix_happy_club_matches_host_subject_id", table_name="happy_club_matches")
    op.drop_index("ix_happy_club_matches_ended_at", table_name="happy_club_matches")
    op.drop_table("happy_club_matches")

    op.drop_index("ix_happy_club_ticket_nonces_subject_id", table_name="happy_club_ticket_nonces")
    op.drop_index("ix_happy_club_ticket_nonces_room_id", table_name="happy_club_ticket_nonces")
    op.drop_index("ix_happy_club_ticket_nonces_expires_at", table_name="happy_club_ticket_nonces")
    op.drop_table("happy_club_ticket_nonces")
