from datetime import datetime, timezone

from app.config.settings import Settings
from app.services.realtime_scheduler import RealtimeScheduler


def build_scheduler(**overrides: str) -> RealtimeScheduler:
    return RealtimeScheduler(Settings(_env_file=None, app_env="test", **overrides))


def test_daily_schedule_uses_configured_timezone_and_wake_window() -> None:
    scheduler = build_scheduler()
    wake_lead = datetime(2026, 1, 1, 11, 55, tzinfo=timezone.utc)
    schedule, status = scheduler.get_active_or_upcoming_event(wake_lead)

    assert schedule is not None
    assert status == "WAKE_LEAD"
    assert schedule["startsAt"] == "2026-01-01T12:00:00+00:00"
    assert scheduler.evaluate_event_window(schedule, wake_lead) == {
        "isWakeLead": True,
        "isActiveEvent": False,
        "isEligibleForKeepalive": True,
    }


def test_scheduler_trigger_deduplicates_within_keepalive_interval() -> None:
    scheduler = build_scheduler()
    first_run = datetime(2026, 1, 1, 11, 55, tzinfo=timezone.utc)
    duplicate_run = datetime(2026, 1, 1, 12, 1, tzinfo=timezone.utc)
    next_run = datetime(2026, 1, 1, 12, 11, tzinfo=timezone.utc)

    assert scheduler.handle_scheduler_trigger(first_run)["status"] == "SUCCESS"
    duplicate = scheduler.handle_scheduler_trigger(duplicate_run)
    assert duplicate["status"] == "SKIPPED_DUPLICATE"
    assert duplicate["details"]["lastRunAgoSeconds"] == 360
    assert scheduler.handle_scheduler_trigger(next_run)["status"] == "SUCCESS"


def test_scheduler_trigger_reports_off_schedule() -> None:
    scheduler = build_scheduler()
    result = scheduler.handle_scheduler_trigger(datetime(2026, 1, 1, 4, 0, tzinfo=timezone.utc))

    assert result["status"] == "OFF_SCHEDULE"


def test_always_on_mode_runs_outside_event_window() -> None:
    scheduler = build_scheduler(realtime_mode="ALWAYS_ON")
    result = scheduler.handle_scheduler_trigger(datetime(2026, 1, 1, 4, 0, tzinfo=timezone.utc))

    assert result["status"] == "SUCCESS"
    assert result["details"] == {"mode": "ALWAYS_ON"}
