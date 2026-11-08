"""baseline revision for the Backlog2Redmine-only database"""

revision = "20261109110000"
down_revision = None
branch_labels = None
depends_on = None


def upgrade() -> None:
    # Reuse the last deployed revision ID so existing databases can upgrade.
    pass


def downgrade() -> None:
    pass
