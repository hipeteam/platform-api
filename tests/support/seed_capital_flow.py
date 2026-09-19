"""Deterministic recorded-artifact seed for database-mode API tests."""
from pathlib import Path
from app.integrations.capital_flow.connectors import BisConnector, WorldBankConnector
from app.integrations.capital_flow.storage import RawArtifactStorage
from app.services.capital_flow_persistence import CapitalFlowPersistenceService

WORLD_BANK_SAMPLE = b'''[{"page":1,"pages":1},[{"countryiso3code":"VNM","date":"2024","value":12},{"countryiso3code":"VNM","date":"2023","value":10},{"countryiso3code":"USA","date":"2024","value":99}]]'''
BIS_SAMPLE = b'''REF_AREA,COUNTERPART_AREA,INSTR_ASSET,TIME_PERIOD,OBS_VALUE,FREQ,UNIT_MEASURE\nVN,US,CLAIMS,2024-Q1,20,Q,USD\nVN,US,CLAIMS,2023-Q4,18,Q,USD\n'''

def seed_recorded_sources(db, artifact_dir: str | Path, run_prefix: str = "seed", include_bis: bool = True):
    storage = RawArtifactStorage(str(artifact_dir))
    service = CapitalFlowPersistenceService(db, storage)
    wb = WorldBankConnector().parse(WORLD_BANK_SAMPLE, indicator="NY.GDP.MKTP.CD")
    first = service.persist(wb, WORLD_BANK_SAMPLE, f"{run_prefix}-world-bank")
    second = None
    if include_bis:
        bis = BisConnector().parse(BIS_SAMPLE)
        second = service.persist(bis, BIS_SAMPLE, f"{run_prefix}-bis")
    return first, second
