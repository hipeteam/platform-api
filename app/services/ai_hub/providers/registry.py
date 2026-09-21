from .contracts import ProviderAdapter


class ProviderRegistry:
    def __init__(self, adapters: tuple[ProviderAdapter, ...] = ()):
        self._adapters = {adapter.key: adapter for adapter in adapters}

    def register(self, adapter: ProviderAdapter) -> None:
        if adapter.key in self._adapters:
            raise ValueError(f"Provider adapter already registered: {adapter.key}")
        self._adapters[adapter.key] = adapter

    def get(self, key: str) -> ProviderAdapter:
        try:
            return self._adapters[key]
        except KeyError as exc:
            raise KeyError(f"Provider adapter not registered: {key}") from exc

    def keys(self) -> tuple[str, ...]:
        return tuple(sorted(self._adapters))
