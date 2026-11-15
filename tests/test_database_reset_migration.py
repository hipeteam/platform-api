import os
from pathlib import Path
import subprocess
import sys

from sqlalchemy import create_engine, inspect, text

TEST_ADMIN_PASSWORD = "Migration!Test_85River"


def test_fresh_database_upgrade_creates_complete_feature_schema(tmp_path):
    backend = Path(__file__).parents[1]
    database = tmp_path / "fresh.sqlite"
    env = os.environ.copy()
    env["DATABASE_URL_LOCAL"] = f"sqlite:///{database.as_posix()}"
    env.pop("DATABASE_URL", None)
    env.pop("DATABASE_URL_PRODUCTION", None)
    env["DATABASE_RESET_BACKUP_DIR"] = str(tmp_path / "backups")
    env["APP_ENV"] = "test"
    env["ADMIN_SEED_PASSWORD"] = TEST_ADMIN_PASSWORD
    for _ in range(2):
        subprocess.run(
            [sys.executable, "-m", "alembic", "upgrade", "head"],
            cwd=backend,
            env=env,
            check=True,
            capture_output=True,
            text=True,
        )

    migrated = create_engine(f"sqlite:///{database.as_posix()}")
    with migrated.connect() as connection:
        tables = set(inspect(connection).get_table_names())
        assert {
            "alembic_version",
            "versions",
            "version_changelog_items",
            "roles",
            "users",
            "anima_cloud_saves",
            "ai_hub_platform_quota_resets",
            "ai_hub_admin_sessions",
            "ai_hub_user_quotas",
            "battle_species_catalog",
            "password_reset_tokens",
            "faction_survival_ticket_nonces",
            "rate_limit_events",
            "failed_login_counters",
            "happy_club_ticket_nonces",
            "happy_club_matches",
            "happy_club_match_players",
            "agentflow_runtimes",
            "agentflow_runtime_commands",
            "agentflow_agents",
            "agentflow_providers",
            "agentflow_workflows",
            "agentflow_runs",
            "agentflow_run_steps",
            "agentflow_approvals",
            "agentflow_workspaces",
            "agentflow_mcp_servers",
            "agentflow_skills",
            "agentflow_settings",
        }.issubset(tables)
        assert connection.execute(text("SELECT version_num FROM alembic_version")).scalar_one() == "202611150001"
        assert connection.execute(text("SELECT count(*) FROM roles")).scalar_one() == 4
        assert connection.execute(text("SELECT count(*) FROM users WHERE username='admin'")).scalar_one() == 1
        from app.services.system_user_passwords import verify_password

        admin_hash = connection.execute(
            text("SELECT password_hash FROM users WHERE username='admin'")
        ).scalar_one()
        assert verify_password(TEST_ADMIN_PASSWORD, admin_hash)
    migrated.dispose()
