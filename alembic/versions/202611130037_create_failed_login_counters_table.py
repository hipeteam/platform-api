"""create failed login counters table

Revision ID: 202611130037
Revises: 202611130036
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130037"
down_revision = '202611130036'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'failed_login_counters',
        sa.Column('id', sa.Integer(), primary_key=True, autoincrement=True),
        sa.Column('scope', sa.String(length=64), nullable=False, server_default='failed_login'),
        sa.Column('counter_key', sa.String(length=512), nullable=False),
        sa.Column('window_start', sa.Float(), nullable=False),
        sa.Column('failures', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('expires_at', sa.DateTime(timezone=True), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now(), onupdate=sa.func.now()),
        sa.UniqueConstraint('scope', 'counter_key', name='uq_failed_login_counters_scope_key'),
    )
    op.create_index('ix_failed_login_counters_expires_at', 'failed_login_counters', ['expires_at'])


def downgrade() -> None:
    op.drop_index('ix_failed_login_counters_expires_at', table_name='failed_login_counters')
    op.drop_table('failed_login_counters')
