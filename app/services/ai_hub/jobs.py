from dataclasses import dataclass
from datetime import datetime, timezone
from enum import Enum


class JobStatus(str, Enum):
    QUEUED = "QUEUED"
    RUNNING = "RUNNING"
    COMPLETED = "COMPLETED"
    FAILED = "FAILED"
    CANCELLED = "CANCELLED"


@dataclass
class JobState:
    job_id: str
    status: JobStatus = JobStatus.QUEUED
    started_at: datetime | None = None
    completed_at: datetime | None = None
    error_code: str | None = None

    def start(self) -> None:
        if self.status != JobStatus.QUEUED:
            raise ValueError("Only queued jobs can start")
        self.status = JobStatus.RUNNING
        self.started_at = datetime.now(timezone.utc)

    def cancel(self) -> None:
        if self.status in {JobStatus.QUEUED, JobStatus.RUNNING}:
            self.status = JobStatus.CANCELLED
            self.completed_at = datetime.now(timezone.utc)

    def complete(self) -> None:
        if self.status != JobStatus.RUNNING:
            raise ValueError("Only running jobs can complete")
        self.status = JobStatus.COMPLETED
        self.completed_at = datetime.now(timezone.utc)

    def fail(self, error_code: str) -> None:
        if self.status != JobStatus.RUNNING:
            raise ValueError("Only running jobs can fail")
        self.status = JobStatus.FAILED
        self.error_code = error_code
        self.completed_at = datetime.now(timezone.utc)
