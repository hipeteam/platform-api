from pathlib import Path
from uuid import uuid4

from app.services.capital_flow_scheduler import SchedulerAlreadyRunning, process_lock, run_once


def _lock_path() -> Path:
    return Path.cwd() / f".scheduler-test-{uuid4().hex}.lock"


def test_scheduler_runs_enabled_sources_and_retries() -> None:
    lock = _lock_path()
    calls = []
    attempts = {"bis": 0}

    def runner(source: str, **_):
        calls.append(source)
        attempts[source] += 1
        return 1 if source == "bis" and attempts[source] == 1 else 0

    assert run_once(["bis", "imf"], enabled_sources={"bis"}, lock_path=lock, retries=1, retry_delay_seconds=0, runner=runner) == 0
    assert calls == ["bis", "bis"]
    lock.unlink(missing_ok=True)


def test_scheduler_skips_when_lock_is_held() -> None:
    lock = _lock_path()
    with process_lock(lock):
        assert run_once(["bis"], lock_path=lock, runner=lambda *_args, **_kwargs: 0) == 2
    lock.unlink(missing_ok=True)


def test_scheduler_lock_is_released_after_run() -> None:
    lock = _lock_path()
    assert run_once(["bis"], lock_path=lock, runner=lambda *_args, **_kwargs: 0) == 0
    with process_lock(lock):
        pass
    lock.unlink(missing_ok=True)
