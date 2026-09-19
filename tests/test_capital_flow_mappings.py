from app.services.capital_flow_mappings import GRAPH_MAPPINGS, MAPPING_VERSION, THEME_MAPPINGS, theme_mapping


def test_mappings_are_explicit_and_versioned():
    assert MAPPING_VERSION
    assert theme_mapping("does-not-exist") is None
    assert all(item.causal is False for item in GRAPH_MAPPINGS)
    assert all(item.slug and item.source and item.dataset and item.series for item in THEME_MAPPINGS)
