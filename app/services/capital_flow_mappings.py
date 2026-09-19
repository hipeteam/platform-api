"""Versioned, reviewable analytical allowlists.

Mappings are explicit by stable source/dataset/series identity. No keyword
matching is used, and an absent mapping must produce a partial/empty state.
"""
from dataclasses import dataclass


MAPPING_VERSION = "capital-flow-mappings-1.0.0"


@dataclass(frozen=True)
class OverviewMapping:
    key: str
    source: str
    dataset: str
    series: str
    title: str
    unit: str
    method_code: str = "DIRECT_OBSERVATION"
    method_version: str = "1.0.0"


@dataclass(frozen=True)
class ThemeMapping:
    slug: str
    source: str
    dataset: str
    series: str
    concept: str


@dataclass(frozen=True)
class GraphMapping:
    key: str
    source_entity: str
    target_entity: str
    relationship_type: str
    evidence_ids: tuple[str, ...]
    causal: bool = False
    limitation: str = "Relationship is not causal evidence."


OVERVIEW_MAPPINGS: tuple[OverviewMapping, ...] = ()
THEME_MAPPINGS: tuple[ThemeMapping, ...] = ()
GRAPH_MAPPINGS: tuple[GraphMapping, ...] = ()


def theme_mapping(slug: str) -> ThemeMapping | None:
    return next((item for item in THEME_MAPPINGS if item.slug == slug), None)


def overview_mapping(key: str) -> OverviewMapping | None:
    return next((item for item in OVERVIEW_MAPPINGS if item.key == key), None)
