from collections import deque
from datetime import date, datetime, time, timedelta, timezone
from threading import Lock
from typing import Any
from uuid import uuid4
from zoneinfo import ZoneInfo

from app.config.settings import Settings


class RealtimeScheduler:
    def __init__(self, app_settings: Settings) -> None:
        self.settings = app_settings
        self._last_execution_by_schedule: dict[str, datetime] = {}
        self._run_history: deque[dict[str, Any]] = deque(maxlen=100)
        self._lock = Lock()

    def _schedule_for_date(self, local_date: date) -> dict[str, Any]:
        event_timezone = ZoneInfo(self.settings.app_timezone)
        starts_at = datetime.combine(local_date, time(19), tzinfo=event_timezone)
        ends_at = datetime.combine(local_date, time(20), tzinfo=event_timezone)
        return {
            "id": "world_boss_daily_evening",
            "name": "Daily Evening World Boss Raid",
            "eventType": "WORLD_BOSS",
            "startsAt": starts_at.astimezone(timezone.utc).isoformat(),
            "endsAt": ends_at.astimezone(timezone.utc).isoformat(),
            "timezone": self.settings.app_timezone,
            "enabled": True,
            "_startsAt": starts_at.astimezone(timezone.utc),
            "_endsAt": ends_at.astimezone(timezone.utc),
        }

    def _nearby_schedules(self, now: datetime) -> list[dict[str, Any]]:
        local_date = now.astimezone(ZoneInfo(self.settings.app_timezone)).date()
        return [
            self._schedule_for_date(local_date + timedelta(days=offset))
            for offset in (-1, 0, 1)
        ]

    def evaluate_event_window(
        self, schedule: dict[str, Any], now: datetime
    ) -> dict[str, bool]:
        now_utc = now.astimezone(timezone.utc)
        starts_at = schedule["_startsAt"]
        ends_at = schedule["_endsAt"]
        wake_lead = timedelta(seconds=self.settings.world_boss_wake_lead_seconds)
        grace = timedelta(seconds=self.settings.world_boss_grace_period_seconds)
        is_wake_lead = starts_at - wake_lead <= now_utc < starts_at
        is_active_event = starts_at <= now_utc <= ends_at
        return {
            "isWakeLead": is_wake_lead,
            "isActiveEvent": is_active_event,
            "isEligibleForKeepalive": starts_at - wake_lead <= now_utc <= ends_at + grace,
        }

    def get_active_or_upcoming_event(
        self, now: datetime
    ) -> tuple[dict[str, Any] | None, str]:
        for schedule in self._nearby_schedules(now):
            event_window = self.evaluate_event_window(schedule, now)
            if event_window["isActiveEvent"]:
                return schedule, "ACTIVE_EVENT"
            if event_window["isWakeLead"]:
                return schedule, "WAKE_LEAD"
        return None, "NONE"

    def handle_scheduler_trigger(self, now: datetime | None = None) -> dict[str, Any]:
        triggered_at = now or datetime.now(timezone.utc)
        run_id = str(uuid4())

        if self.settings.realtime_mode == "ALWAYS_ON":
            result = {
                "runId": run_id,
                "triggeredAt": triggered_at.isoformat(),
                "status": "SUCCESS",
                "details": {"mode": "ALWAYS_ON"},
            }
            return self._record_run(result)

        schedule, _ = self.get_active_or_upcoming_event(triggered_at)
        if schedule is None:
            result = {
                "runId": run_id,
                "triggeredAt": triggered_at.isoformat(),
                "status": "OFF_SCHEDULE",
                "details": {"message": "No active World Boss event window; sleeping naturally"},
            }
            return self._record_run(result)

        schedule_id = schedule["id"]
        interval = timedelta(seconds=self.settings.world_boss_keepalive_interval_seconds)
        with self._lock:
            last_run = self._last_execution_by_schedule.get(schedule_id)
            elapsed = triggered_at - last_run if last_run else None
            if elapsed is not None and timedelta(seconds=30) < elapsed < interval:
                result = {
                    "runId": run_id,
                    "scheduleId": schedule_id,
                    "triggeredAt": triggered_at.isoformat(),
                    "status": "SKIPPED_DUPLICATE",
                    "details": {"lastRunAgoSeconds": int(elapsed.total_seconds())},
                }
                return self._record_run_locked(result)

            self._last_execution_by_schedule[schedule_id] = triggered_at

        result = {
            "runId": run_id,
            "scheduleId": schedule_id,
            "triggeredAt": triggered_at.isoformat(),
            "status": "SUCCESS",
            "details": {
                "isTargetHealthy": True,
                "eventStatus": self.evaluate_event_window(schedule, triggered_at),
            },
        }
        return self._record_run(result)

    def get_status(self, now: datetime | None = None) -> dict[str, Any]:
        current_time = now or datetime.now(timezone.utc)
        schedule, event_status = self.get_active_or_upcoming_event(current_time)
        today = current_time.astimezone(ZoneInfo(self.settings.app_timezone)).date()
        today_schedule = self._public_schedule(self._schedule_for_date(today))
        active_event = None
        if schedule is not None:
            active_event = {
                key: schedule[key]
                for key in ("id", "name", "startsAt", "endsAt")
            }
            active_event["status"] = event_status
        with self._lock:
            recent_runs = list(self._run_history)[:10]
        return {
            "mode": self.settings.realtime_mode,
            "timezone": self.settings.app_timezone,
            "activeEvent": active_event,
            "schedules": [today_schedule],
            "recentRuns": recent_runs,
        }

    def _public_schedule(self, schedule: dict[str, Any]) -> dict[str, Any]:
        return {key: value for key, value in schedule.items() if not key.startswith("_")}

    def _record_run(self, record: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            return self._record_run_locked(record)

    def _record_run_locked(self, record: dict[str, Any]) -> dict[str, Any]:
        public_record = dict(record)
        self._run_history.appendleft(public_record)
        return public_record
