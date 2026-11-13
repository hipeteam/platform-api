import asyncio
import os
import threading
import time
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from sqlalchemy import create_engine, inspect, text
from sqlalchemy.exc import SQLAlchemyError
from sqlalchemy.orm import sessionmaker

from app.database.session import Base
from app.models.distributed_counter import FailedLoginCounter, RateLimitEvent
from app.services.shared_counter_store import (
    CounterStoreUnavailableError,
    FAILED_LOGIN_SCOPE,
    HTTP_RATE_LIMIT_SCOPE,
    failed_login_check_and_increment,
    failed_login_reset,
    rate_limit_check_and_increment,
    with_counter_session,
)


def _session_factory(db_url: str):
    connect_args = {"check_same_thread": False} if db_url.startswith("sqlite") else {}
    engine = create_engine(db_url, connect_args=connect_args, pool_pre_ping=not db_url.startswith("sqlite"))
    Base.metadata.create_all(bind=engine)
    return engine, sessionmaker(bind=engine, autoflush=False, autocommit=False)


@pytest.fixture()
def sqlite_db(tmp_path):
    db_url = f"sqlite:///{tmp_path / 'counters.db'}"
    engine, factory = _session_factory(db_url)
    try:
        yield factory
    finally:
        engine.dispose()


class TestRateLimitSlidingWindow:
    def test_rate_limit_event_insertion_and_allow(self, sqlite_db):
        allowed, retry = rate_limit_check_and_increment(
            sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=3, now_sec=1000.0
        )
        assert (allowed, retry) == (True, 0)
        with sqlite_db() as db:
            rows = db.query(RateLimitEvent).all()
            assert len(rows) == 1
            assert rows[0].scope == HTTP_RATE_LIMIT_SCOPE
            assert rows[0].counter_key == "ip:1"

    def test_sliding_window_prunes_expired_and_counts_current(self, sqlite_db):
        for ts in [900.0, 950.0, 1001.0]:
            rate_limit_check_and_increment(
                sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=10, now_sec=ts
            )
        # at now=1010 window_start=950 => event at 900 pruned, 950 is <= window_start so pruned, 1001 remains
        allowed, retry = rate_limit_check_and_increment(
            sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=10, now_sec=1010.0
        )
        assert allowed is True
        with sqlite_db() as db:
            events = db.query(RateLimitEvent).filter_by(counter_key="ip:1").all()
            assert len(events) == 2  # 1001 + 1010
            assert all(e.event_ts > 950.0 for e in events)

    def test_threshold_boundary_deny_at_max(self, sqlite_db):
        for ts in [1000.0, 1001.0, 1002.0]:
            allowed, _ = rate_limit_check_and_increment(
                sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=3, now_sec=ts
            )
            assert allowed is True
        allowed, retry = rate_limit_check_and_increment(
            sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=3, now_sec=1003.0
        )
        assert allowed is False
        assert retry >= 1

    def test_retry_after_from_oldest_in_window(self, sqlite_db):
        # oldest at 1000, now 1010, window 60 => ceil(1000+60-1010)=50
        rate_limit_check_and_increment(
            sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=1, now_sec=1000.0
        )
        allowed, retry = rate_limit_check_and_increment(
            sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=1, now_sec=1010.0
        )
        assert allowed is False
        assert retry == 50


class TestFailedLoginSemantics:
    def test_anchor_to_first_failure_and_ttl_refresh(self, sqlite_db):
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0
        )
        assert (failures, allowed) == (1, True)
        with sqlite_db() as db:
            row = db.query(FailedLoginCounter).one()
            assert row.window_start == 1000.0
            first_expires = row.expires_at
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1100.0
        )
        assert failures == 2
        with sqlite_db() as db:
            row = db.query(FailedLoginCounter).one()
            assert row.window_start == 1000.0  # anchored
            assert row.expires_at >= first_expires

    def test_window_expiry_resets_anchor(self, sqlite_db):
        failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0
        )
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1301.0
        )
        assert failures == 1
        with sqlite_db() as db:
            row = db.query(FailedLoginCounter).one()
            assert row.window_start == 1301.0

    def test_threshold_10_denies_when_failures_ge_max(self, sqlite_db):
        for i in range(9):
            failures, allowed = failed_login_check_and_increment(
                sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0 + i
            )
            assert allowed is True
            assert failures == i + 1
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1010.0
        )
        assert failures == 10
        assert allowed is False  # failures < max_failures is false at 10

    def test_double_increment_caller_behavior_preserved(self, sqlite_db):
        # Simulates routes: check_login_allowed (increment+allow?) then record_failed_login (increment)
        # D4: check_login_allowed increments on every call and denies when failures >= max.
        # Effective ~5 failed attempts before block when both called per failed auth.
        for attempt in range(5):
            _f1, allowed = failed_login_check_and_increment(
                sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0 + attempt
            )
            assert allowed is True  # 1,3,5,7,9
            _f2, allowed2 = failed_login_check_and_increment(
                sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0 + attempt
            )
            if attempt < 4:
                assert allowed2 is True  # 2,4,6,8
            else:
                assert allowed2 is False  # 10th increment
        # next check should be denied (11th increment >=10)
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1100.0
        )
        assert failures >= 10
        assert allowed is False

    def test_successful_login_reset(self, sqlite_db):
        failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0
        )
        failed_login_reset(sqlite_db(), counter_key="c1")
        with sqlite_db() as db:
            assert db.query(FailedLoginCounter).count() == 0
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1001.0
        )
        assert (failures, allowed) == (1, True)


class TestFailureAndRollback:
    def test_database_unavailability_raises(self):
        engine = create_engine("sqlite:///")
        factory = sessionmaker(bind=engine, autoflush=False, autocommit=False)
        # no tables created
        with pytest.raises(CounterStoreUnavailableError):
            rate_limit_check_and_increment(
                factory(), counter_key="ip:1", window_seconds=60, max_requests=3, now_sec=1000.0
            )
        with pytest.raises(CounterStoreUnavailableError):
            failed_login_check_and_increment(
                factory(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0
            )
        with pytest.raises(CounterStoreUnavailableError):
            failed_login_reset(factory(), counter_key="c1")

    def test_transaction_rollback_on_error(self, sqlite_db, monkeypatch):
        # force flush error after state change by breaking member uniqueness? easier: monkeypatch to raise
        import app.services.shared_counter_store as scs

        original = scs.RateLimitEvent

        class BadEvent(original):  # type: ignore[misc, valid-type]
            pass

        def boom(*a, **k):
            raise SQLAlchemyError("boom")

        monkeypatch.setattr(scs, "RateLimitEvent", lambda **k: (_ for _ in ()).throw(SQLAlchemyError("boom")))
        with pytest.raises(CounterStoreUnavailableError):
            rate_limit_check_and_increment(
                sqlite_db(), counter_key="ip:1", window_seconds=60, max_requests=3, now_sec=1000.0
            )
        with sqlite_db() as db:
            assert db.query(RateLimitEvent).count() == 0


class TestProcessRestartBehavior:
    def test_state_persists_across_sessions(self, sqlite_db):
        failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1000.0
        )
        # new session (simulates restart/reconnect)
        failures, allowed = failed_login_check_and_increment(
            sqlite_db(), counter_key="c1", window_seconds=300, max_failures=10, now_sec=1001.0
        )
        assert failures == 2
        assert allowed is True


@pytest.mark.skipif(not os.environ.get("COUNTER_TEST_PG_URL"), reason="COUNTER_TEST_PG_URL not set")
class TestPostgresIntegration:
    def _migrated_factory(self):
        url = os.environ["COUNTER_TEST_PG_URL"]
        env = os.environ.copy()
        env["DATABASE_URL"] = url
        repo = Path(__file__).resolve().parents[1]
        r = subprocess.run(
            [sys.executable, "-m", "alembic", "upgrade", "head"],
            cwd=repo,
            env=env,
            capture_output=True,
            text=True,
        )
        assert r.returncode == 0, r.stdout + "\n" + r.stderr
        engine = create_engine(url, pool_pre_ping=True)
        return engine, sessionmaker(bind=engine, autoflush=False, autocommit=False)

    def _ensure_counter_tables(self):
        # For concurrency/process tests on a DB that may be empty (no Alembic history);
        # create only counter tables to avoid enum/type conflicts with full metadata.
        url = os.environ["COUNTER_TEST_PG_URL"]
        engine = create_engine(url, pool_pre_ping=True)
        try:
            Base.metadata.create_all(bind=engine, tables=[RateLimitEvent.__table__, FailedLoginCounter.__table__])
        finally:
            engine.dispose()
        return create_engine(url, pool_pre_ping=True), sessionmaker(
            bind=create_engine(url, pool_pre_ping=True), autoflush=False, autocommit=False
        )

    def test_pg_migration_schema_matches(self):
        url = os.environ["COUNTER_TEST_PG_URL"]
        env = os.environ.copy()
        env["DATABASE_URL"] = url
        repo = Path(__file__).resolve().parents[1]
        r = subprocess.run([sys.executable, "-m", "alembic", "upgrade", "head"], cwd=repo, env=env, capture_output=True, text=True)
        assert r.returncode == 0, r.stdout + "\n" + r.stderr
        engine = create_engine(url)
        try:
            insp = inspect(engine)
            assert "rate_limit_events" in insp.get_table_names()
            assert "failed_login_counters" in insp.get_table_names()
            cols = {c["name"] for c in insp.get_columns("rate_limit_events")}
            assert {"scope", "counter_key", "event_ts", "member", "expires_at"}.issubset(cols)
            cols = {c["name"] for c in insp.get_columns("failed_login_counters")}
            assert {"scope", "counter_key", "window_start", "failures", "expires_at"}.issubset(cols)
            with engine.connect() as c:
                ver = c.execute(text("SELECT version_num FROM alembic_version")).scalar_one()
            assert ver == "202611130038"
        finally:
            engine.dispose()

    def test_pg_concurrent_updates_atomic(self):
        url = os.environ["COUNTER_TEST_PG_URL"]
        engine = create_engine(url, pool_pre_ping=True)
        Base.metadata.create_all(bind=engine, tables=[RateLimitEvent.__table__, FailedLoginCounter.__table__])
        factory = sessionmaker(bind=engine, autoflush=False, autocommit=False)
        try:
            with engine.begin() as c:
                c.execute(text("DELETE FROM failed_login_counters"))

            def inc(i):
                db = factory()
                try:
                    failed_login_check_and_increment(
                        db, counter_key="cc", window_seconds=300, max_failures=1000, now_sec=1000.0 + i
                    )
                    db.commit()
                finally:
                    db.close()

            with ThreadPoolExecutor(max_workers=8) as ex:
                list(ex.map(inc, range(20)))
            with factory() as db:
                row = db.query(FailedLoginCounter).filter_by(scope=FAILED_LOGIN_SCOPE, counter_key="cc").one()
                assert row.failures == 20
        finally:
            engine.dispose()

    def test_pg_multiple_independent_processes(self):
        url = os.environ["COUNTER_TEST_PG_URL"]
        engine = create_engine(url, pool_pre_ping=True)
        Base.metadata.create_all(bind=engine, tables=[RateLimitEvent.__table__, FailedLoginCounter.__table__])
        try:
            with engine.begin() as c:
                c.execute(text("DELETE FROM failed_login_counters"))
        finally:
            engine.dispose()
        repo = Path(__file__).resolve().parents[1]
        code = (
            "import os,sys;"
            "sys.path.insert(0, os.getcwd());"
            "from sqlalchemy import create_engine;"
            "from sqlalchemy.orm import sessionmaker;"
            "from app.services.shared_counter_store import failed_login_check_and_increment;"
            "e=create_engine(os.environ['COUNTER_TEST_PG_URL']);"
            "S=sessionmaker(bind=e,autoflush=False,autocommit=False);"
            "db=S();\n"
            "try:\n"
            " failed_login_check_and_increment(db,counter_key='mp',window_seconds=300,max_failures=1000,now_sec=1000.0); db.commit()\n"
            "finally: db.close(); e.dispose()"
        )
        env = os.environ.copy()
        procs = [subprocess.Popen([sys.executable, "-c", code], cwd=repo, env=env) for _ in range(6)]
        codes = [p.wait(timeout=60) for p in procs]
        assert all(c == 0 for c in codes), codes
        engine = create_engine(url)
        S = sessionmaker(bind=engine)
        try:
            with S() as db:
                row = db.query(FailedLoginCounter).filter_by(scope=FAILED_LOGIN_SCOPE, counter_key="mp").one()
                assert row.failures == 6
        finally:
            engine.dispose()
