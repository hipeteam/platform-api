"""create version changelog items table

Revision ID: 202611130005
Revises: 202611130004
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130005"
down_revision = '202611130004'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'version_changelog_items',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('version_id', sa.Integer(), sa.ForeignKey('versions.id', ondelete='CASCADE'), nullable=False),
        sa.Column('type', sa.String(50), nullable=True),
        sa.Column('text', sa.Text(), nullable=False),
        sa.Column('level', sa.Integer(), nullable=True, server_default='0'),
        sa.Column('order_index', sa.Integer(), nullable=True, server_default='0'),
    )
    op.create_index('ix_version_changelog_items_id', 'version_changelog_items', ['id'])
    op.create_index('ix_version_changelog_items_version_id', 'version_changelog_items', ['version_id'])


def downgrade() -> None:
    op.drop_index('ix_version_changelog_items_version_id', table_name='version_changelog_items')
    op.drop_index('ix_version_changelog_items_id', table_name='version_changelog_items')
    op.drop_table('version_changelog_items')
