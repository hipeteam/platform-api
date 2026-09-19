import json
import csv
import xml.etree.ElementTree as ET
from io import StringIO
from datetime import datetime, timezone
from typing import Any
from app.integrations.capital_flow.base import ConnectorResult
from app.integrations.capital_flow.http import HttpClient, LiveSourceError
from app.config.settings import settings

def _period_bounds(period: str):
    if not period: raise ValueError("missing observation period")
    if "-Q" in period:
        year, quarter = period.split("-Q"); month = (int(quarter) - 1) * 3 + 1
        start = f"{year}-{month:02d}-01T00:00:00+00:00"; end_month = month + 2
        end = f"{year}-{end_month:02d}-28T23:59:59+00:00"
        return start, end
    if len(period) == 7 and period[4] == "-" and period[:4].isdigit() and period[5:].isdigit(): return f"{period}-01T00:00:00+00:00", f"{period}-28T23:59:59+00:00"
    if len(period) == 4 and period.isdigit(): return f"{period}-01-01T00:00:00+00:00", f"{period}-12-31T23:59:59+00:00"
    if len(period) == 10 and period[4] == "-" and period[7] == "-": return f"{period}T00:00:00+00:00", f"{period}T23:59:59+00:00"
    raise ValueError("unsupported observation frequency")

class WorldBankConnector:
    key = "world_bank"
    def __init__(self, client: HttpClient | None = None): self.client = client or HttpClient({"api.worldbank.org"})
    def discover(self): return {"source": self.key, "base_url": "https://api.worldbank.org", "format": "json", "datasets": ["indicator API"]}
    def fetch(self, indicator="NY.GDP.MKTP.CD", countries=("VNM", "THA"), start=2000, end=2025, **_):
        url = f"https://api.worldbank.org/v2/country/{';'.join(countries)}/indicator/{indicator}?date={start}:{end}&format=json&per_page=1000"
        return self.client.get(url, accept="application/json").body
    def parse(self, payload: bytes, indicator="NY.GDP.MKTP.CD", **_):
        doc = json.loads(payload); rows = doc[1] if isinstance(doc, list) and len(doc) > 1 and doc[1] else []
        observations = []
        for row in rows:
            if row.get("value") is None: continue
            observations.append({"series_key": indicator, "concept_key": f"WB_{indicator}", "country": row.get("countryiso3code"), "frequency": "annual", "native_unit": row.get("unit") or "reported", "native_value": row["value"], "observation_period_start": f"{row['date']}-01-01T00:00:00+00:00", "observation_period_end": f"{row['date']}-12-31T23:59:59+00:00", "revision_number": 0, "method_version": "world-bank-api-v1", "quality_status": "observed", "source_url": "https://api.worldbank.org/"})
        return ConnectorResult({"key": self.key, "name": "World Bank", "base_url": "https://api.worldbank.org"}, {"key": indicator, "name": indicator, "frequency": "annual"}, observations=observations, retrieved_at=datetime.now(timezone.utc), parser_version="world-bank-v1")
    def validate(self, result):
        result.validation_errors += ["missing native value"] if any("native_value" not in x for x in result.observations) else []
        return result
    def normalize(self, result): return result


class OfficialCsvConnector:
    """Bounded CSV connector for official machine-readable releases.

    Column names vary between releases, so the connector accepts an explicit
    catalog mapping and rejects rows without a period or numeric value. It
    never infers values from prose or HTML.
    """
    key = "official_csv"

    def __init__(self, key: str, name: str, host: str, dataset_key: str, url: str | None, column_map: dict[str, str], client: HttpClient | None = None):
        self.key, self.name, self.host, self.dataset_key, self.url, self.column_map = key, name, host, dataset_key, url, column_map
        self.client = client or HttpClient({host})

    def discover(self):
        return {"source": self.key, "name": self.name, "base_url": self.url, "format": "csv", "dataset": self.dataset_key}

    def fetch(self, url: str | None = None, **_):
        endpoint = url or self.url
        if not endpoint:
            raise LiveSourceError("CONFIGURATION_REQUIRED", f"{self.key} official machine-readable data URL is not configured")
        return self.client.get(endpoint, accept="text/csv,text/plain,application/zip").body

    def parse(self, payload: bytes, **_):
        text = payload.decode("utf-8-sig")
        reader = csv.DictReader(StringIO(text))
        observations = []
        errors = []
        for number, row in enumerate(reader, start=2):
            period = (row.get(self.column_map["period"]) or "").strip()
            raw_value = (row.get(self.column_map["value"]) or "").strip().replace(",", "")
            if not period or not raw_value:
                continue
            try:
                float(raw_value)
                start, end = _period_bounds(period)
            except (ValueError, TypeError):
                errors.append(f"row {number}: invalid period or numeric value")
                continue
            observations.append({
                "series_key": row.get(self.column_map.get("series", ""), self.dataset_key) or self.dataset_key,
                "concept_key": self.column_map.get("concept", self.dataset_key),
                "country": row.get(self.column_map.get("country", "")) if self.column_map.get("country") else None,
                "frequency": self.column_map.get("frequency", "monthly"),
                "native_unit": row.get(self.column_map.get("unit", ""), "reported") if self.column_map.get("unit") else "reported",
                "native_value": raw_value,
                "observation_period_start": start,
                "observation_period_end": end,
                "revision_number": 0,
                "method_version": f"{self.key}-csv-v1",
                "quality_status": "observed",
                "source_url": self.url,
                "positioning_classification": self.column_map.get("positioning_classification"),
            })
        return ConnectorResult({"key": self.key, "name": self.name, "base_url": self.url}, {"key": self.dataset_key, "name": self.dataset_key}, observations=observations, validation_errors=errors, parser_version=f"{self.key}-csv-v1", retrieved_at=datetime.now(timezone.utc))

    def validate(self, result):
        if not result.observations and not result.validation_errors:
            result.validation_errors.append("CSV contained no usable observations")
        return result

    def normalize(self, result):
        return result


class TreasuryTicConnector(OfficialCsvConnector):
    key = "treasury_tic"

    def __init__(self, client=None):
        super().__init__(self.key, "U.S. Treasury TIC", "home.treasury.gov", "TIC securities transactions", settings.treasury_tic_data_url, {"period": "period", "value": "value", "series": "series", "country": "country", "unit": "unit", "frequency": "monthly", "concept": "TIC cross-border securities transaction flow"}, client)


class CftcCotConnector(OfficialCsvConnector):
    key = "cftc_cot"

    def __init__(self, client=None):
        super().__init__(self.key, "CFTC Commitments of Traders", "publicreporting.cftc.gov", "COT", settings.cftc_cot_data_url, {"period": "report_date", "value": "noncommercial_long", "series": "market_and_exchange_names", "country": "", "unit": "contracts", "frequency": "weekly", "concept": "CFTC trader positioning", "positioning_classification": "positioning"}, client)

    def parse(self, payload: bytes, **_):
        reader = csv.DictReader(StringIO(payload.decode("utf-8-sig")))
        observations = []
        errors = []
        columns = (("noncommercial_long", "long"), ("noncommercial_short", "short"), ("noncommercial_spreading", "spreading"))
        for number, row in enumerate(reader, start=2):
            period = (row.get("report_date") or "").strip()
            try:
                start, end = _period_bounds(period)
            except ValueError:
                errors.append(f"row {number}: invalid report date")
                continue
            market = (row.get("market_and_exchange_names") or row.get("market") or "").strip()
            report_type = (row.get("report_type") or row.get("cftc_contract_market_code") or "COT").strip()
            for column, classification in columns:
                raw_value = (row.get(column) or "").strip().replace(",", "")
                if not raw_value:
                    continue
                try:
                    float(raw_value)
                except ValueError:
                    errors.append(f"row {number}: invalid {column}")
                    continue
                observations.append({"series_key": f"{report_type}:{market}:{classification}", "concept_key": "CFTC trader positioning", "country": None, "instrument": market, "direction": classification, "frequency": "weekly", "native_unit": row.get("unit") or "contracts", "native_value": raw_value, "observation_period_start": start, "observation_period_end": end, "release_at": row.get("release_date") or None, "revision_number": 0, "method_version": "cftc-cot-csv-v1", "quality_status": "observed", "source_url": self.url, "positioning_classification": "positioning", "report_type": report_type})
        return ConnectorResult({"key": self.key, "name": self.name, "base_url": self.url or "https://publicreporting.cftc.gov/"}, {"key": self.dataset_key, "name": self.dataset_key, "frequency": "weekly"}, observations=observations, validation_errors=errors, parser_version="cftc-cot-csv-v1", retrieved_at=datetime.now(timezone.utc))


class VietnamFiaConnector(OfficialCsvConnector):
    """Official-file import boundary for Vietnam FIA releases.

    The importer requires a supplied official CSV URL/file and keeps
    registered and implemented capital as distinct series. It intentionally
    does not scrape FIA HTML pages or treat a manual upload as a live API.
    """
    key = "vietnam_fia"

    def __init__(self, client=None):
        super().__init__(self.key, "Vietnam Foreign Investment Agency", "fia.mpi.gov.vn", "FDI official release", settings.vietnam_fia_data_url, {"period": "period", "value": "value", "series": "series", "country": "investor_country", "unit": "unit", "frequency": "monthly", "concept": "series", "registered_concept": "registered FDI", "implemented_concept": "implemented FDI"}, client)

    def parse(self, payload: bytes, **kwargs):
        text = payload.decode("utf-8-sig")
        reader = csv.DictReader(StringIO(text))
        observations = []
        errors = []
        for number, row in enumerate(reader, start=2):
            period = (row.get("period") or "").strip()
            try:
                start, end = _period_bounds(period)
            except ValueError:
                errors.append(f"row {number}: invalid period")
                continue
            for column, concept in (("registered_value", "registered FDI"), ("implemented_value", "implemented FDI")):
                raw_value = (row.get(column) or "").strip().replace(",", "")
                if not raw_value:
                    continue
                try:
                    float(raw_value)
                except ValueError:
                    errors.append(f"row {number}: invalid {column}")
                    continue
                observations.append({"series_key": f"{row.get('series', self.dataset_key)}:{concept}", "concept_key": concept, "country": row.get("investor_country"), "frequency": "monthly", "native_unit": row.get("unit") or "reported currency", "native_value": raw_value, "observation_period_start": start, "observation_period_end": end, "revision_number": 0, "method_version": "vietnam-fia-csv-v1", "quality_status": "observed", "source_url": self.url})
        return ConnectorResult({"key": self.key, "name": self.name, "base_url": self.url}, {"key": self.dataset_key, "name": self.dataset_key}, observations=observations, validation_errors=errors, parser_version="vietnam-fia-csv-v1", retrieved_at=datetime.now(timezone.utc))


class UnctadFdiConnector(OfficialCsvConnector):
    """UNCTADstat public CSV export boundary for annual FDI data."""
    key = "unctad_fdi"

    def __init__(self, client=None):
        super().__init__(self.key, "UN Trade and Development UNCTADstat", "unctadstat.unctad.org", "FDI flows and stock", settings.unctad_fdi_data_url, {"period": "period", "value": "value", "series": "series", "country": "country", "unit": "unit", "frequency": "annual", "concept": "foreign direct investment"}, client)

class SdmxConnector:
    def __init__(self, key: str, host: str, name: str, dataset_key: str, concept_key: str, client: HttpClient | None = None):
        self.key, self.host, self.name, self.dataset_key, self.concept_key = key, host, name, dataset_key, concept_key; self.client = client or HttpClient({host})
    def discover(self): return {"source": self.key, "name": self.name, "base_url": f"https://{self.host}", "protocol": "SDMX-REST", "dataset": self.dataset_key}
    def fetch(self, url: str | None = None, **_): return self.client.get(url or f"https://{self.host}/api/v1/data/{self.dataset_key}", accept="text/csv,application/vnd.sdmx.data+csv;version=2.0.0").body
    def parse(self, payload: bytes, **_):
        text = payload.decode("utf-8-sig"); lines = text.splitlines(); observations=[]
        if not lines: return ConnectorResult({"key":self.key,"name":self.name,"base_url":f"https://{self.host}"},{"key":self.dataset_key,"name":self.dataset_key}, validation_errors=["empty SDMX response"])
        headers = [x.strip() for x in lines[0].split(",")];
        for line in lines[1:]:
            values = [x.strip() for x in line.split(",")]; row=dict(zip(headers, values))
            if not row.get("OBS_VALUE"): continue
            period=row.get("TIME_PERIOD") or row.get("TIME_PERIOD_START")
            start, end = _period_bounds(period)
            observations.append({"series_key": self.dataset_key, "concept_key": self.concept_key, "country": row.get("REF_AREA"), "counterparty_country": row.get("COUNTERPART_AREA"), "instrument": row.get("INSTR_ASSET"), "frequency": row.get("FREQ"), "native_unit": row.get("UNIT_MEASURE") or "reported", "native_value": row["OBS_VALUE"], "observation_period_start": start, "observation_period_end": end, "revision_number": 0, "method_version": "sdmx-csv-v1", "quality_status": row.get("OBS_STATUS") or "observed", "source_url": f"https://{self.host}"})
        return ConnectorResult({"key":self.key,"name":self.name,"base_url":f"https://{self.host}"},{"key":self.dataset_key,"name":self.dataset_key},observations=observations,parser_version="sdmx-csv-v1")
    def validate(self, result): return result
    def normalize(self, result): return result

class ImfConnector(SdmxConnector):
    def __init__(self, client=None): super().__init__("imf", "data.imf.org", "IMF", "BOP", "IMF_BOP_FINANCIAL_ACCOUNT", client)
    def fetch(self, **_):
        raise LiveSourceError("AUTH_REQUIRED", "IMF API discovery requires the documented portal access flow")
class BisConnector(SdmxConnector):
    def __init__(self, client=None):
        super().__init__("bis", "stats.bis.org", "BIS", settings.bis_dataflow_id, "BIS_CROSS_BORDER_BANK_CLAIMS", client)
        self.api_base_url = settings.bis_api_base_url
    def discover(self):
        return {"source": self.key, "name": self.name, "base_url": self.api_base_url, "protocol": "SDMX-REST 2.1", "agency": settings.bis_dataflow_agency, "dataflow": self.dataset_key, "version": settings.bis_dataflow_version, "documentation": "https://stats.bis.org/api-doc/v2/"}
    def fetch(self, url: str | None = None, series_key: str | None = None, **_):
        key = series_key or settings.bis_series_key
        if not key: raise ValueError("BIS series key must be discovered/configured before live ingestion")
        endpoint = url or f"{self.api_base_url}/data/dataflow/{settings.bis_dataflow_agency}/{self.dataset_key}/{settings.bis_dataflow_version}/{key}"
        return self.client.get(endpoint, accept="application/vnd.sdmx.data+csv;version=2.0.0,text/csv,application/xml").body
    def parse(self, payload: bytes, **_):
        if payload.lstrip().startswith(b"<"):
            root = ET.fromstring(payload); observations = []
            series = next((node for node in root.iter() if node.tag.endswith("Series")), None)
            if series is None: return ConnectorResult({"key":self.key,"name":self.name,"base_url":self.api_base_url},{"key":self.dataset_key,"name":self.dataset_key,"frequency":"quarterly"}, validation_errors=["missing SDMX series"])
            attrs = {k.split("}")[-1]: v for k,v in series.attrib.items()}
            dataset_node = next((node for node in root.iter() if node.tag.endswith("DataSet")), None)
            dataset_attrs = {k.split("}")[-1]: v for k,v in (dataset_node.attrib.items() if dataset_node is not None else [])}
            for node in series:
                if not node.tag.endswith("Obs") or not node.attrib.get("OBS_VALUE"): continue
                period = node.attrib.get("TIME_PERIOD"); start, end = _period_bounds(period)
                observations.append({"series_key": settings.bis_series_key, "concept_key": self.concept_key, "country": attrs.get("L_REP_CTY"), "counterparty_country": attrs.get("L_CP_COUNTRY"), "instrument": attrs.get("L_INSTR"), "direction": attrs.get("L_POSITION"), "frequency": attrs.get("FREQ"), "native_unit": f"{dataset_attrs.get('UNIT_MEASURE', 'reported')} millions", "native_value": node.attrib["OBS_VALUE"], "observation_period_start": start, "observation_period_end": end, "revision_number": 0, "method_version": "bis-sdmx-2.1-v1", "quality_status": node.attrib.get("OBS_STATUS", "observed"), "source_url": f"{self.api_base_url}/data/dataflow/{settings.bis_dataflow_agency}/{self.dataset_key}/{settings.bis_dataflow_version}/{settings.bis_series_key}"})
            return ConnectorResult({"key":self.key,"name":self.name,"base_url":self.api_base_url},{"key":self.dataset_key,"name":self.dataset_key,"frequency":"quarterly"}, observations=observations, parser_version="bis-sdmx-2.1-v1")
        return super().parse(payload, **_)
