"""Export the pre-Capital-Flow version tables before migration stamping."""
import argparse
import hashlib
import json
import sys
from datetime import date, datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from sqlalchemy import create_engine, inspect, text

from app.config.settings import settings


def encode(value):
    if isinstance(value, (datetime, date)):
        return value.isoformat()
    return value


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", default="var/versions-backup.json")
    args = parser.parse_args()
    engine = create_engine(settings.database_url)
    inspector = inspect(engine)
    payload = {"format": 1, "database": engine.url.render_as_string(hide_password=True), "tables": {}}
    with engine.connect() as connection:
        for table in ("versions", "version_changelog_items"):
            if not inspector.has_table(table):
                payload["tables"][table] = []
                continue
            rows = connection.execute(text(f'SELECT * FROM "{table}"')).mappings().all()
            payload["tables"][table] = [{key: encode(value) for key, value in row.items()} for row in rows]
    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    digest = hashlib.sha256(json.dumps(payload, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")).hexdigest()
    output.write_text(json.dumps({"sha256": digest, "payload": payload}, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"backup={output} versions={len(payload['tables']['versions'])} changelog={len(payload['tables']['version_changelog_items'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
