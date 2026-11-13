"""create love experience assets table

Revision ID: 202611130013
Revises: 202611130012
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130013"
down_revision = '202611130012'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'love_experience_assets',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('experience_id', sa.String(36), sa.ForeignKey('love_experiences.id', ondelete='CASCADE'), nullable=False),
        sa.Column('file_path', sa.String(500), nullable=False),
        sa.Column('media_type', sa.String(50), nullable=False, server_default='image'),
        sa.Column('file_size_bytes', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('created_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_love_experience_assets_experience_id', 'love_experience_assets', ['experience_id'])


def downgrade() -> None:
    op.drop_index('ix_love_experience_assets_experience_id', table_name='love_experience_assets')
    op.drop_table('love_experience_assets')
