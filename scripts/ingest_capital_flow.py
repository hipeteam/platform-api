"""Internal ingestion command; never exposed as a public HTTP endpoint."""
import argparse
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from datetime import datetime, timezone
from uuid import uuid4

from app.database.session import SessionLocal
from app.integrations.capital_flow.connectors import BisConnector, CftcCotConnector, ImfConnector, TreasuryTicConnector, UnctadFdiConnector, VietnamFiaConnector, WorldBankConnector
from app.services.capital_flow_persistence import CapitalFlowPersistenceService

CONNECTORS = {"imf": ImfConnector, "bis": BisConnector, "world_bank": WorldBankConnector, "world-bank": WorldBankConnector, "treasury_tic": TreasuryTicConnector, "cftc_cot": CftcCotConnector, "vietnam_fia": VietnamFiaConnector, "unctad_fdi": UnctadFdiConnector}

def run(source: str, dry_run: bool = False, **filters) -> int:
    source = "world_bank" if source == "world-bank" else source
    connector = CONNECTORS[source]()
    run_id = str(uuid4()); started = datetime.now(timezone.utc)
    try:
        fetch_filters = dict(filters)
        if source == "world_bank":
            fetch_filters["countries"] = (filters["country"],) if filters.get("country") else ("VNM",)
            fetch_filters["start"] = int(filters["start_period"]) if filters.get("start_period") else 2020
            fetch_filters["end"] = int(filters["end_period"]) if filters.get("end_period") else 2024
        payload = connector.fetch(**fetch_filters)
        result = connector.normalize(connector.validate(connector.parse(payload, **filters)))
        if result.validation_errors:
            print(f"source={source} status=failed validation_errors={len(result.validation_errors)}", file=sys.stderr); return 1
        with SessionLocal() as db:
            summary = CapitalFlowPersistenceService(db).persist(result, payload, run_id, dry_run=dry_run)
        print(f"source={source} status=completed dry_run={dry_run} fetched=1 parsed={len(result.observations)} " + " ".join(f"{k}={v}" for k, v in summary.items() if k != "run_id"))
        return 0
    except Exception as exc:
        print(f"source={source} status=failed error={type(exc).__name__}", file=sys.stderr); return 1

def main():
    parser = argparse.ArgumentParser(); parser.add_argument("--source", choices=[*CONNECTORS, "all"], required=True); parser.add_argument("--dry-run", action="store_true"); parser.add_argument("--country"); parser.add_argument("--start-period"); parser.add_argument("--end-period"); parser.add_argument("--dataset"); parser.add_argument("--series")
    args = parser.parse_args(); sources = ["imf", "bis", "world_bank", "treasury_tic", "cftc_cot", "vietnam_fia", "unctad_fdi"] if args.source == "all" else [args.source]
    code = 0
    for source in sources: code = max(code, run(source, args.dry_run, country=args.country, start_period=args.start_period, end_period=args.end_period, dataset=args.dataset, series=args.series))
    return code
if __name__ == "__main__": raise SystemExit(main())
