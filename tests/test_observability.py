import logging

from app.observability import record_event


def test_observability_allowlists_fields(caplog):
    with caplog.at_level(logging.INFO, logger="dev_tool_platform"):
        record_event("test", request_id="req-1", prompt="must-not-log", status="OK")
    assert "req-1" in caplog.text
    assert "must-not-log" not in caplog.text
