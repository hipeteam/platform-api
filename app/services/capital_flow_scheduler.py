"""Small process scheduler for cron, Task Scheduler, or a long-running service.

The scheduler deliberately delegates source work to the ingestion CLI's ``run``
function so scheduled and manual ingestion share the same connector and
persistence path.  It does not delete artifacts or provenance.
"""
from __future__ import annotations

import json
import os
import time
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from typing import Callable, Iterator


class SchedulerAlreadyRunning(RuntimeError):
    pass


@contextmanager
def process_lock(path: str | Path) -> Iterator[None]:
    """Acquire an OS-level exclusive lock for the duration of one scheduler run."""
    lock_path = Path(path)
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    handle = lock_path.open("a+")
    try:
        if os.name == "nt":
            import msvcrt
            try:
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            except OSError as exc:
                raise SchedulerAlreadyRunning from exc
        else:
            import fcntl
            try:
                fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError as exc:
                raise SchedulerAlreadyRunning from exc
        handle.seek(0)
        handle.truncate()
        handle.write(str(os.getpid()))
        handle.flush()
        yield
    finally:
        if os.name == "nt":
            import msvcrt
            handle.seek(0)
            try:
                msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
            except OSError:
                pass
        else:
            import fcntl
            fcntl.flock(handle.fileno(), fcntl.LOCK_UN)
        handle.close()


def _log(event: str, **fields: object) -> None:
    print(json.dumps({"timestamp": datetime.now(timezone.utc).isoformat(), "event": event, **fields}, sort_keys=True))

def _write_state(path: str | Path | None, **fields: object) -> None:
    if not path:
        return
    target = Path(path); target.parent.mkdir(parents=True, exist_ok=True)
    current = {}
    if target.exists():
        try: current = json.loads(target.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError): current = {}
    current.update(fields)
    target.write_text(json.dumps(current, sort_keys=True), encoding="utf-8")


def run_once(
    sources: list[str],
    *,
    enabled_sources: set[str] | None = None,
    lock_path: str | Path = "./var/capital-flow-scheduler.lock",
    retries: int = 2,
    retry_delay_seconds: float = 1.0,
    runner: Callable[..., int] | None = None,
    dry_run: bool = False,
    state_path: str | Path | None = None,
) -> int:
    """Run enabled sources once and return non-zero if any source fails."""
    if retries < 0 or retry_delay_seconds < 0:
        raise ValueError("retry settings must be non-negative")
    enabled = enabled_sources if enabled_sources is not None else set(sources)
    selected = [source for source in sources if source in enabled]
    if not selected:
        _log("scheduler_skipped", reason="no_enabled_sources")
        return 0
    if runner is None:
        from scripts.ingest_capital_flow import run as runner
    try:
        with process_lock(lock_path):
            overall = 0
            for source in selected:
                source_code = 1
                for attempt in range(retries + 1):
                    _log("ingestion_started", source=source, attempt=attempt + 1, dry_run=dry_run)
                    code = runner(source, dry_run=dry_run)
                    if code == 0:
                        source_code = 0
                        _log("ingestion_completed", source=source, attempts=attempt + 1)
                        _write_state(state_path, last_success_at=datetime.now(timezone.utc).isoformat(), last_success_source=source, status="success")
                        break
                    source_code = code
                    _log("ingestion_failed", source=source, attempt=attempt + 1, code=code)
                    _write_state(state_path, last_failure_at=datetime.now(timezone.utc).isoformat(), last_failure_source=source, status="failed")
                    if attempt < retries:
                        time.sleep(retry_delay_seconds * (2**attempt))
                overall = max(overall, source_code)
            _write_state(state_path, last_cycle_at=datetime.now(timezone.utc).isoformat(), next_run_at=datetime.fromtimestamp(time.time() + retry_delay_seconds, timezone.utc).isoformat(), status="success" if overall == 0 else "failed")
            return overall
    except SchedulerAlreadyRunning:
        _log("scheduler_skipped", reason="lock_held")
        return 2
