from app.integrations.capital_flow.catalog import SOURCE_CATALOG


def test_source_catalog_declares_semantics_and_official_data_boundary():
    required = {"title", "stable_key", "documentation", "official_data_url", "flow_stock", "gross_net", "inflow_outflow", "country_scope", "parser_version", "status", "terms_notes"}
    assert required <= SOURCE_CATALOG["world_bank"].keys()
    assert required <= SOURCE_CATALOG["bis"].keys()
    assert SOURCE_CATALOG["cftc_cot"]["flow_stock"] == "positioning"
    assert SOURCE_CATALOG["vietnam_fia"]["status"] == "CONFIGURATION_REQUIRED"
    assert SOURCE_CATALOG["unctad_fdi"]["frequency"] == "annual"
    assert SOURCE_CATALOG["unctad_fdi"]["status"] == "CONFIGURATION_REQUIRED"
