"""Run Capital Flow ingestion once or at a fixed interval."""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from app.services.capital_flow_scheduler import run_once


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    source_choices = ["imf", "bis", "world_bank", "treasury_tic", "cftc_cot", "vietnam_fia"]
    parser.add_argument("--source", action="append", choices=source_choices, default=[])
    parser.add_argument("--disabled-source", action="append", choices=source_choices, default=[])
    parser.add_argument("--once", action="store_true", help="run one cycle and exit")
    parser.add_argument("--interval-seconds", type=float, default=3600)
    parser.add_argument("--lock-path", default="./var/capital-flow-scheduler.lock")
    parser.add_argument("--retries", type=int, default=2)
    parser.add_argument("--retry-delay-seconds", type=float, default=5)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--state-path", default="./var/capital-flow-scheduler.json")
    parser.add_argument("--status", action="store_true", help="print the last scheduler state and exit")
    args = parser.parse_args()
    if args.status:
        state = Path(args.state_path)
        print(state.read_text(encoding="utf-8") if state.exists() else '{"status":"never_run"}')
        return 0
    sources = args.source or ["world_bank", "bis", "imf", "treasury_tic", "cftc_cot", "vietnam_fia"]
    enabled = set(sources) - set(args.disabled_source)
    if args.interval_seconds <= 0:
        parser.error("--interval-seconds must be positive")
    if args.once:
        return run_once(sources, enabled_sources=enabled, lock_path=args.lock_path, retries=args.retries, retry_delay_seconds=args.retry_delay_seconds, dry_run=args.dry_run, state_path=args.state_path)
    while True:
        code = run_once(sources, enabled_sources=enabled, lock_path=args.lock_path, retries=args.retries, retry_delay_seconds=args.retry_delay_seconds, dry_run=args.dry_run, state_path=args.state_path)
        if code not in {0, 2}:
            return code
        time.sleep(args.interval_seconds)


if __name__ == "__main__":
    raise SystemExit(main())
