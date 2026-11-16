"""add agentflow settings table

Revision ID: 202611150003
Revises: 202611150002
Create Date: 2026-11-15 19:05:00.000000

"""
from typing import Sequence, Union

from alembic import op
import sqlalchemy as sa


# revision identifiers, used by Alembic.
revision: str = '202611150003'
down_revision: Union[str, Sequence[str], None] = '202611150002'
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    op.create_table(
        'agentflow_settings',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('key', sa.String(length=100), nullable=False),
        sa.Column('value_json', sa.JSON(), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index(
        'ix_agentflow_settings_key',
        'agentflow_settings',
        ['key'],
        unique=True,
    )


def downgrade() -> None:
    op.drop_index('ix_agentflow_settings_key', table_name='agentflow_settings')
    op.drop_table('agentflow_settings')
