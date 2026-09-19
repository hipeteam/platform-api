"""Seed a temporary database with recorded BIS and World Bank artifacts."""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from app.database.session import SessionLocal
from tests.support.seed_capital_flow import seed_recorded_sources


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--artifact-dir", required=True)
    parser.add_argument("--mode", choices=["seeded", "partial", "empty"], default="seeded")
    args = parser.parse_args()
    if args.mode == "empty":
        print({"mode": "empty"})
        return 0
    with SessionLocal() as db:
        first, second = seed_recorded_sources(db, args.artifact_dir, run_prefix="e2e", include_bis=args.mode == "seeded")
    print({"world_bank": first, "bis": second, "mode": args.mode})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
