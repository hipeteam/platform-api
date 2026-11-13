"""create rate limit events table

Revision ID: 202611130036
Revises: 202611130035
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130036"
down_revision = '202611130035'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'rate_limit_events',
        sa.Column('id', sa.Integer(), primary_key=True, autoincrement=True),
        sa.Column('scope', sa.String(length=64), nullable=False, server_default='http_rate_limit'),
        sa.Column('counter_key', sa.String(length=512), nullable=False),
        sa.Column('event_ts', sa.Float(), nullable=False),
        sa.Column('member', sa.String(length=128), nullable=False),
        sa.Column('expires_at', sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index('ix_rate_limit_events_scope_key_ts', 'rate_limit_events', ['scope', 'counter_key', 'event_ts'])
    op.create_index('ix_rate_limit_events_expires_at', 'rate_limit_events', ['expires_at'])


def downgrade() -> None:
    op.drop_index('ix_rate_limit_events_expires_at', table_name='rate_limit_events')
    op.drop_index('ix_rate_limit_events_scope_key_ts', table_name='rate_limit_events')
    op.drop_table('rate_limit_events')
