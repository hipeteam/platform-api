"""create user pets table

Revision ID: 202611130015
Revises: 202611130014
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130015"
down_revision = '202611130014'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'user_pets',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('user_id', sa.String(100), nullable=False, server_default='default_caretaker'),
        sa.Column('species_id', sa.String(50), sa.ForeignKey('pet_species_catalog.id'), nullable=False),
        sa.Column('name', sa.String(100), nullable=False, server_default='Buddy'),
        sa.Column('stage', sa.Enum('baby', 'teen', 'adult', 'ascended', name='petstage'), nullable=False, server_default='baby'),
        sa.Column('level', sa.Integer(), nullable=False, server_default='1'),
        sa.Column('xp', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('hunger', sa.Float(), nullable=False, server_default='80.0'),
        sa.Column('happiness', sa.Float(), nullable=False, server_default='80.0'),
        sa.Column('energy', sa.Float(), nullable=False, server_default='90.0'),
        sa.Column('cleanliness', sa.Float(), nullable=False, server_default='85.0'),
        sa.Column('health', sa.Float(), nullable=False, server_default='95.0'),
        sa.Column('affection', sa.Float(), nullable=False, server_default='20.0'),
        sa.Column('mood', sa.Enum('happy', 'neutral', 'hungry', 'sleepy', 'sick', 'excited', name='petmood'), nullable=False, server_default='happy'),
        sa.Column('is_sleeping', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('sleep_started_at', sa.DateTime(), nullable=True),
        sa.Column('version', sa.Integer(), nullable=False, server_default='1'),
        sa.Column('last_evaluated_at', sa.DateTime(), nullable=False),
        sa.Column('adopted_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_user_pets_user_id', 'user_pets', ['user_id'])
    op.create_index('ix_user_pets_species_id', 'user_pets', ['species_id'])
    op.create_index('ix_user_pets_last_evaluated_at', 'user_pets', ['last_evaluated_at'])


def downgrade() -> None:
    op.drop_index('ix_user_pets_last_evaluated_at', table_name='user_pets')
    op.drop_index('ix_user_pets_species_id', table_name='user_pets')
    op.drop_index('ix_user_pets_user_id', table_name='user_pets')
    op.drop_table('user_pets')
    bind = op.get_bind()
    if bind.dialect.name == "postgresql":
        for enum_name in ('petstage', 'petmood'):
            op.execute(sa.text(f"DROP TYPE IF EXISTS {enum_name}"))
