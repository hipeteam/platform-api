"""create love experiences table

Revision ID: 202611130012
Revises: 202611130011
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130012"
down_revision = '202611130011'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'love_experiences',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('owner_id', sa.String(36), sa.ForeignKey('users.id', ondelete='SET NULL'), nullable=True),
        sa.Column('type', sa.Enum('confession', 'love_page', 'mystery_gift', name='loveexperiencetype'), nullable=False, server_default='confession'),
        sa.Column('title', sa.String(255), nullable=False, server_default='Our Little Secret'),
        sa.Column('slug', sa.String(64), nullable=False, unique=True),
        sa.Column('recipient_name', sa.String(100), nullable=False, server_default='My Love'),
        sa.Column('status', sa.Enum('draft', 'published', 'archived', name='loveexperiencestatus'), nullable=False, server_default='draft'),
        sa.Column('theme_config', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('content_config', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('recipient_passcode_hash', sa.String(255), nullable=True),
        sa.Column('view_count', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('accepted_at', sa.DateTime(), nullable=True),
        sa.Column('created_at', sa.DateTime(), nullable=False),
        sa.Column('updated_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_love_experiences_owner_id', 'love_experiences', ['owner_id'])
    op.create_index('ix_love_experiences_slug', 'love_experiences', ['slug'], unique=True)


def downgrade() -> None:
    op.drop_index('ix_love_experiences_slug', table_name='love_experiences')
    op.drop_index('ix_love_experiences_owner_id', table_name='love_experiences')
    op.drop_table('love_experiences')
    bind = op.get_bind()
    if bind.dialect.name == "postgresql":
        for enum_name in ('loveexperiencetype', 'loveexperiencestatus'):
            op.execute(sa.text(f"DROP TYPE IF EXISTS {enum_name}"))
