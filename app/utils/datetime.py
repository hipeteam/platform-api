from datetime import datetime, timezone


def utc_now_naive() -> datetime:
    """Return current UTC time as a naive datetime (no tzinfo).

    Replaces deprecated ``datetime.utcnow()`` while preserving the naive
    behavior expected by SQLAlchemy DateTime columns without timezone.
    """
    return datetime.now(timezone.utc).replace(tzinfo=None)
