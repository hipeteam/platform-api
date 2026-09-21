from app.services.ai_hub.usage import UsageSource, UsageStatus, normalize_usage, usage_from_rate_limit


def test_unknown_usage_is_explicit_and_rate_limit_is_not_quota():
    unknown = usage_from_rate_limit()
    assert unknown.source == UsageSource.UNKNOWN
    assert unknown.status == UsageStatus.UNKNOWN


def test_official_usage_retains_source_and_method():
    snapshot = normalize_usage(source=UsageSource.OFFICIAL_API, input_tokens=4, output_tokens=6, method_version="provider-v1")
    assert snapshot.status == UsageStatus.AVAILABLE
    assert snapshot.method_version == "provider-v1"
