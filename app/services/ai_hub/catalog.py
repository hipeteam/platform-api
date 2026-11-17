"""Provider model catalog helpers.

Bridges the admin-managed ``ai_hub_provider_models`` catalog with the
OpenAI-compatible gateway. When a provider has no catalog rows yet we fall back
to the legacy ``capabilities_json["models"]`` list so existing providers keep
working unchanged.
"""

from __future__ import annotations

from sqlalchemy.orm import Session

from app.models.ai_hub import Provider, ProviderModel


def list_provider_models(db: Session, provider_id: int) -> list[ProviderModel]:
    return (
        db.query(ProviderModel)
        .filter(ProviderModel.provider_id == provider_id)
        .order_by(ProviderModel.model_key.asc())
        .all()
    )


def enabled_model_ids(db: Session, provider: Provider) -> list[tuple[str, str]]:
    """Return ``(public_id, canonical_model_key)`` pairs for enabled models.

    ``public_id`` is the alias when one is configured, otherwise the canonical
    key, so clients can call a model by its alias.
    """
    rows = list_provider_models(db, provider.id)
    if rows:
        pairs: list[tuple[str, str]] = []
        for row in rows:
            if not row.enabled:
                continue
            pairs.append((row.alias or row.model_key, row.model_key))
        return pairs
    models = (provider.capabilities_json or {}).get("models", [])
    return [(str(model), str(model)) for model in models]


def resolve_model(db: Session, requested: str) -> tuple[Provider, str] | None:
    """Resolve a requested model id (alias or canonical) to ``(provider, canonical)``."""
    for provider in db.query(Provider).filter(Provider.enabled.is_(True)).order_by(Provider.id.asc()).all():
        for public_id, canonical in enabled_model_ids(db, provider):
            if requested in (public_id, canonical):
                return provider, canonical
    return None