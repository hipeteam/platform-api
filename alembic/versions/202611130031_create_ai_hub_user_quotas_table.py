"""create ai hub user quotas table

Revision ID: 202611130031
Revises: 202611130030
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130031"
down_revision = '202611130030'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_user_quotas',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('platform_key', sa.String(80), nullable=False),
        sa.Column('account_name', sa.String(120), nullable=False),
        sa.Column('user_email', sa.String(120), nullable=True),
        sa.Column('plan_tier', sa.String(80), nullable=False, server_default='Free'),
        sa.Column('quota_remaining', sa.Integer(), nullable=True),
        sa.Column('quota_limit', sa.Integer(), nullable=True),
        sa.Column('quota_unit', sa.String(40), nullable=False, server_default='requests'),
        sa.Column('reset_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('timezone', sa.String(80), nullable=False, server_default='Asia/Ho_Chi_Minh'),
        sa.Column('cooldown_until', sa.DateTime(timezone=True), nullable=True),
        sa.Column('status', sa.String(30), nullable=False, server_default='ACTIVE'),
        sa.Column('source', sa.String(30), nullable=False, server_default='MANUAL'),
        sa.Column('sync_policy_note', sa.String(255), nullable=False, server_default='Policy-compliant passive sync only; active scraping prohibited to prevent ban'),
        sa.Column('note', sa.Text(), nullable=False, server_default=''),
        sa.Column('telemetry_json', sa.JSON(), nullable=True),
        sa.Column('quota_windows_json', sa.JSON(), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now(), onupdate=sa.func.now()),
        sa.UniqueConstraint('platform_key', 'account_name', name='uq_ai_hub_user_quotas_platform_account'),
    )
    op.create_index('ix_ai_hub_user_quotas_platform_key', 'ai_hub_user_quotas', ['platform_key'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_user_quotas_platform_key', table_name='ai_hub_user_quotas')
    op.drop_table('ai_hub_user_quotas')
