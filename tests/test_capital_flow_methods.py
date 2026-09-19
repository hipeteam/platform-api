from datetime import datetime, timezone
from decimal import Decimal
import pytest
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from app.database.session import Base
from app.services.capital_flow_methods import calculate, resolve_method
from app.services.capital_flow_calculation import CapitalFlowCalculationService

def test_methods_are_versioned_and_decimal():
    value, method, _ = calculate("PERIOD_CHANGE_PERCENT", Decimal("110"), Decimal("100"))
    assert value == Decimal("10.000000") and method.version == "1.0.0"

def test_percent_rejects_zero_and_unit_policy_is_explicit():
    with pytest.raises(ValueError, match="zero"): calculate("PERIOD_CHANGE_PERCENT", Decimal("2"), Decimal("0"))
    with pytest.raises(ValueError, match="unknown"): resolve_method("NO_SUCH_METHOD")

def test_calculation_fingerprint_is_idempotent():
    engine=create_engine("sqlite://"); Base.metadata.create_all(engine); db=sessionmaker(bind=engine)()
    service=CapitalFlowCalculationService(db); period=datetime(2024,1,1,tzinfo=timezone.utc); end=datetime(2024,12,31,tzinfo=timezone.utc)
    first, created = service.calculate_and_persist("PERIOD_CHANGE_ABSOLUTE", Decimal("110"), period, end, [1,2], [3], Decimal("100"))
    second, duplicate = service.calculate_and_persist("PERIOD_CHANGE_ABSOLUTE", Decimal("110"), period, end, [1,2], [3], Decimal("100"))
    assert created is True and duplicate is False and first.id == second.id
    db.close(); engine.dispose()
