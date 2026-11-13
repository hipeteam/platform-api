"""create pet species catalog table

Revision ID: 202611130014
Revises: 202611130013
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130014"
down_revision = '202611130013'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'pet_species_catalog',
        sa.Column('id', sa.String(50), primary_key=True),
        sa.Column('display_name', sa.String(100), nullable=False),
        sa.Column('description', sa.Text(), nullable=False),
        sa.Column('base_stats', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('growth_requirements', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('asset_bundle_id', sa.String(100), nullable=False),
        sa.Column('is_active', sa.Boolean(), nullable=False, server_default=sa.true()),
    )


def downgrade() -> None:
    op.drop_table('pet_species_catalog')
