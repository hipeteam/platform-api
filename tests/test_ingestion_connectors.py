import json
import pytest
from app.integrations.capital_flow.connectors import BisConnector, CftcCotConnector, ImfConnector, TreasuryTicConnector, UnctadFdiConnector, VietnamFiaConnector, WorldBankConnector
from app.integrations.capital_flow.http import HttpClient, LiveSourceError

def test_imf_recorded_sdmx_sample():
    payload = b"REF_AREA,FREQ,TIME_PERIOD,UNIT_MEASURE,OBS_VALUE,OBS_STATUS\nVNM,Q,2024-Q1,USD,12.5,P\nUSA,Q,2024-Q1,USD,,M\n"
    result = ImfConnector().parse(payload)
    assert len(result.observations) == 1
    assert result.observations[0]["country"] == "VNM"
    assert result.observations[0]["quality_status"] == "P"
    assert result.observations[0]["frequency"] == "Q"

def test_sdmx_rejects_unsupported_period():
    with pytest.raises(ValueError, match="unsupported"):
        BisConnector().parse(b"TIME_PERIOD,OBS_VALUE\n2024-W1,1\n")

def test_bis_requires_discovered_v2_series_key(monkeypatch):
    from app.config import settings as settings_module
    monkeypatch.setattr(settings_module.settings, "bis_series_key", None)
    with pytest.raises(ValueError, match="series key"):
        BisConnector().fetch()

def test_http_error_taxonomy_preserves_status():
    client = HttpClient({"example.test"})
    with pytest.raises(ValueError):
        client.get("http://example.test/data")

def test_world_bank_skips_null_values_and_paginates_shape():
    payload = json.dumps([{"page": 1, "pages": 2}, [{"countryiso3code":"VNM", "date":"2024", "value":12}, {"countryiso3code":"VNM", "date":"2023", "value":None}]]).encode()
    result = WorldBankConnector().parse(payload, indicator="TEST")
    assert len(result.observations) == 1
    assert result.observations[0]["concept_key"] == "WB_TEST"

def test_sdmx_parser_keeps_claims_and_direction_separate():
    payload = b"REF_AREA,COUNTERPART_AREA,INSTR_ASSET,TIME_PERIOD,OBS_VALUE\nVN,US,CLAIMS,2024,10\nVN,US,LIABILITIES,2024,20\n"
    result = BisConnector().parse(payload)
    assert len(result.observations) == 2
    assert {x["instrument"] for x in result.observations} == {"CLAIMS", "LIABILITIES"}

def test_official_csv_connectors_preserve_source_semantics():
    cot = CftcCotConnector().parse(b"report_date,market_and_exchange_names,report_type,noncommercial_long,noncommercial_short,noncommercial_spreading,release_date\n2026-08-07,Wheat,CFTC legacy,1234,321,42,2026-08-14T00:00:00+00:00\n")
    assert {item["direction"] for item in cot.observations} == {"long", "short", "spreading"}
    assert all(item["concept_key"] == "CFTC trader positioning" and item["positioning_classification"] == "positioning" for item in cot.observations)
    assert cot.observations[0]["instrument"] == "Wheat" and cot.observations[0]["release_at"].startswith("2026-08-14")
    assert cot.observations[0]["frequency"] == "weekly"

    tic = TreasuryTicConnector().parse(b"period,series,value\n2026-07,net securities transactions,42.5\n")
    assert tic.observations[0]["concept_key"] == "TIC cross-border securities transaction flow"
    assert tic.observations[0]["frequency"] == "monthly"

def test_vietnam_fia_keeps_registered_and_implemented_fdi_separate():
    payload = b"period,series,investor_country,unit,registered_value,implemented_value\n2026-07,FDI total,JP,USD million,120,80\n"
    result = VietnamFiaConnector().parse(payload)
    assert {item["concept_key"] for item in result.observations} == {"registered FDI", "implemented FDI"}
    assert {item["series_key"] for item in result.observations} == {"FDI total:registered FDI", "FDI total:implemented FDI"}

def test_unctad_fdi_parser_preserves_annual_flow_stock_semantics():
    payload = b"period,country,series,value,unit\n2024,VNM,FDI inflows,123.4,USD million\n2024,VNM,FDI stock,987.6,USD million\n"
    result = UnctadFdiConnector().parse(payload)
    assert len(result.observations) == 2
    assert result.observations[0]["frequency"] == "annual"
    assert result.observations[0]["concept_key"] == "foreign direct investment"
    assert result.observations[0]["native_value"] == "123.4"

@pytest.mark.parametrize("connector_type", [TreasuryTicConnector, CftcCotConnector, VietnamFiaConnector])
def test_official_file_connectors_require_explicit_machine_readable_url(connector_type):
    with pytest.raises(LiveSourceError, match="not configured"):
        connector_type().fetch()
