"""Explicit, versioned deterministic calculation methods; no dynamic formulas."""
from dataclasses import dataclass
from decimal import Decimal, ROUND_HALF_UP
from typing import Callable

@dataclass(frozen=True)
class MethodDefinition:
    code: str; version: str; title: str; description: str; input_concepts: tuple[str, ...]; output_concept: str; output_unit: str; aggregation_policy: str; missing_value_policy: str; revision_policy: str; precision: int; active: bool = True; documentation: str = ""

DIRECT_OBSERVATION = MethodDefinition("DIRECT_OBSERVATION", "1.0.0", "Published observation", "Returns an authoritative published observation without transformation.", (), "same_as_input", "same_as_input", "none", "preserve_missing", "retain_vintage", 10)
PERIOD_CHANGE_ABSOLUTE = MethodDefinition("PERIOD_CHANGE_ABSOLUTE", "1.0.0", "Absolute period change", "Subtracts a compatible previous observation from the current observation.", (), "period_change_absolute", "same_as_input", "same_series_periods", "reject_missing", "retain_inputs", 10)
PERIOD_CHANGE_PERCENT = MethodDefinition("PERIOD_CHANGE_PERCENT", "1.0.0", "Percent period change", "Calculates percent change only for compatible numeric concepts with non-zero previous value.", (), "period_change_percent", "%", "same_series_periods", "reject_missing_or_zero", "retain_inputs", 6)

METHODS = {m.code: m for m in (DIRECT_OBSERVATION, PERIOD_CHANGE_ABSOLUTE, PERIOD_CHANGE_PERCENT)}

def resolve_method(code: str, version: str | None = None) -> MethodDefinition:
    method = METHODS.get(code)
    if not method or (version and method.version != version) or not method.active: raise ValueError("unknown or inactive calculation method")
    return method

def calculate(code: str, current: Decimal, previous: Decimal | None = None, version: str | None = None) -> tuple[Decimal, MethodDefinition, list[str]]:
    method = resolve_method(code, version)
    if code == "DIRECT_OBSERVATION": return current, method, []
    if previous is None: raise ValueError("previous observation is required")
    if code == "PERIOD_CHANGE_ABSOLUTE": return (current - previous).quantize(Decimal("0.0000000001")), method, []
    if previous == 0: raise ValueError("percent change previous value cannot be zero")
    return ((current - previous) / previous * Decimal(100)).quantize(Decimal("0.000001"), rounding=ROUND_HALF_UP), method, []
