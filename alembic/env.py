from logging.config import fileConfig
from alembic import context
from sqlalchemy import engine_from_config, pool, inspect, MetaData, Table, Column, String
from app.config.settings import settings
from app.database.session import Base
from app.models import agentflow, ai_hub, anima_account, battle_pet, happy_club, love_pet, slither_arena, system_user, version  # noqa: F401

config = context.config
database_url = settings.get_database_url()
config.set_main_option("sqlalchemy.url", database_url.replace("%", "%%"))
if config.config_file_name:
    fileConfig(config.config_file_name)
target_metadata = Base.metadata


def ensure_version_table(connection):
    """Keep Alembic revision storage wide enough for timestamped revision IDs."""
    inspector = inspect(connection)
    if not inspector.has_table("alembic_version"):
        metadata = MetaData()
        Table("alembic_version", metadata, Column("version_num", String(255), primary_key=True))
        metadata.create_all(connection)
        return
    column = next((item for item in inspector.get_columns("alembic_version") if item["name"] == "version_num"), None)
    if column and getattr(column["type"], "length", None) and column["type"].length < 255 and connection.dialect.name == "postgresql":
        connection.exec_driver_sql("ALTER TABLE alembic_version ALTER COLUMN version_num TYPE VARCHAR(255)")

def run_migrations_offline():
    context.configure(url=database_url, target_metadata=target_metadata, literal_binds=True, compare_type=True)
    with context.begin_transaction(): context.run_migrations()

def run_migrations_online():
    connectable = engine_from_config(config.get_section(config.config_ini_section, {}), prefix="sqlalchemy.", poolclass=pool.NullPool)
    with connectable.connect() as connection:
        ensure_version_table(connection)
        context.configure(connection=connection, target_metadata=target_metadata, compare_type=True)
        with context.begin_transaction(): context.run_migrations()
        connection.commit()

if context.is_offline_mode(): run_migrations_offline()
else: run_migrations_online()
