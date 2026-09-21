import pytest

from app.services.ai_hub.jobs import JobState, JobStatus


def test_job_lifecycle_and_cancellation_are_explicit():
    job = JobState("job-1")
    job.start()
    assert job.status == JobStatus.RUNNING
    job.cancel()
    assert job.status == JobStatus.CANCELLED
    with pytest.raises(ValueError):
        job.complete()
