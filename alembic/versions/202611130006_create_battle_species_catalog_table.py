"""create battle species catalog table

Revision ID: 202611130006
Revises: 202611130005
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130006"
down_revision = '202611130005'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'battle_species_catalog',
        sa.Column('id', sa.String(50), primary_key=True),
        sa.Column('name', sa.String(100), nullable=False),
        sa.Column('title', sa.String(100), nullable=False),
        sa.Column('description', sa.Text(), nullable=False),
        sa.Column('element', sa.Enum('fire', 'water', 'earth', 'lightning', 'ice', 'nature', 'dark', 'light', name='elementtype'), nullable=False, server_default='fire'),
        sa.Column('role', sa.Enum('attacker', 'tank', 'assassin', 'support', 'controller', name='combatrole'), nullable=False, server_default='attacker'),
        sa.Column('is_starter', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('base_hp', sa.Integer(), nullable=False, server_default='500'),
        sa.Column('base_atk', sa.Integer(), nullable=False, server_default='85'),
        sa.Column('base_def', sa.Integer(), nullable=False, server_default='50'),
        sa.Column('base_spd', sa.Integer(), nullable=False, server_default='60'),
        sa.Column('base_crit_rate', sa.Float(), nullable=False, server_default='0.05'),
        sa.Column('skills', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('evolution_line', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('asset_bundle_id', sa.String(100), nullable=False),
    )


def downgrade() -> None:
    op.drop_table('battle_species_catalog')
    bind = op.get_bind()
    if bind.dialect.name == "postgresql":
        for enum_name in ('elementtype', 'combatrole'):
            op.execute(sa.text(f"DROP TYPE IF EXISTS {enum_name}"))
