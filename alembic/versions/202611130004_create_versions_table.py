"""create versions table

Revision ID: 202611130004
Revises: 202611130003
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130004"
down_revision = '202611130003'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'versions',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('product_slug', sa.String(100), nullable=False, server_default='backlog2redmine'),
        sa.Column('name', sa.String(100), nullable=False),
        sa.Column('description', sa.Text(), nullable=True),
        sa.Column('version_number', sa.String(50), nullable=False),
        sa.Column('is_latest', sa.Boolean(), nullable=True, server_default=sa.false()),
        sa.Column('release_date', sa.DateTime(timezone=True), nullable=True),
        sa.Column('download_url', sa.String(500), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=True, server_default=sa.func.now()),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=True),
    )
    op.create_index('ix_versions_id', 'versions', ['id'])
    op.create_index('ix_versions_name', 'versions', ['name'])
    op.create_index('ix_versions_product_slug', 'versions', ['product_slug'])
    op.create_index('ix_versions_version_number', 'versions', ['version_number'])
    op.create_index('ix_versions_is_latest', 'versions', ['is_latest'])
    op.create_index('uq_versions_product_single_latest', 'versions', ['product_slug', 'is_latest'], unique=True, postgresql_where=sa.text('is_latest = true'), sqlite_where=sa.text('is_latest = 1'))
    op.create_index('uq_versions_product_version_number', 'versions', ['product_slug', 'version_number'], unique=True)


def downgrade() -> None:
    op.drop_index('uq_versions_product_version_number', table_name='versions')
    op.drop_index('uq_versions_product_single_latest', table_name='versions')
    op.drop_index('ix_versions_is_latest', table_name='versions')
    op.drop_index('ix_versions_version_number', table_name='versions')
    op.drop_index('ix_versions_product_slug', table_name='versions')
    op.drop_index('ix_versions_name', table_name='versions')
    op.drop_index('ix_versions_id', table_name='versions')
    op.drop_table('versions')
