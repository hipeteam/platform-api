from urllib.parse import urlsplit


def normalize_origin(origin: str) -> str | None:
    try:
        parsed = urlsplit(origin.strip())
        port = parsed.port
    except ValueError:
        return None
    if (
        parsed.scheme.lower() not in {"http", "https"}
        or not parsed.hostname
        or parsed.username
        or parsed.password
        or parsed.path not in {"", "/"}
        or parsed.query
        or parsed.fragment
    ):
        return None

    scheme = parsed.scheme.lower()
    hostname = parsed.hostname.lower()
    host = f"[{hostname}]" if ":" in hostname else hostname
    if port is not None and not ((scheme == "http" and port == 80) or (scheme == "https" and port == 443)):
        host = f"{host}:{port}"
    return f"{scheme}://{host}"


def parse_allowed_origins(configured_origins: str) -> list[str]:
    origins: list[str] = []
    for configured_origin in configured_origins.split(","):
        value = configured_origin.strip()
        if not value:
            continue
        origin = normalize_origin(value)
        if origin is None:
            raise ValueError("CORS_ORIGINS must contain only explicit HTTP(S) origins")
        if origin not in origins:
            origins.append(origin)
    return origins


def is_origin_allowed(
    origin: str,
    allowed_origins: list[str],
) -> bool:
    normalized_origin = normalize_origin(origin)
    return normalized_origin is not None and normalized_origin in allowed_origins
