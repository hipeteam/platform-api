"""Network utilities for client IP extraction with trusted proxy support."""

from ipaddress import IPv4Network, IPv6Network, ip_address, ip_network
from typing import List, Optional

from app.config.settings import settings


class TrustedProxyConfig:
    """Configuration for trusted reverse proxies."""

    def __init__(self, cidr_string: str = ""):
        self.cidrs: List[ip_network] = []
        if cidr_string:
            for cidr in cidr_string.split(","):
                cidr = cidr.strip()
                if cidr:
                    try:
                        self.cidrs.append(ip_network(cidr, strict=False))
                    except ValueError:
                        pass

    def is_trusted(self, ip: str) -> bool:
        """Check if an IP address is within trusted proxy CIDRs."""
        try:
            client_ip = ip_address(ip)
            return any(client_ip in network for network in self.cidrs)
        except ValueError:
            return False


_trusted_proxy_config: Optional[TrustedProxyConfig] = None


def get_trusted_proxy_config() -> TrustedProxyConfig:
    """Get the trusted proxy configuration (cached)."""
    global _trusted_proxy_config
    if _trusted_proxy_config is None:
        _trusted_proxy_config = TrustedProxyConfig(settings.trusted_proxy_cidrs)
    return _trusted_proxy_config


def reset_trusted_proxy_config() -> None:
    """Reset the trusted proxy configuration cache (for testing)."""
    global _trusted_proxy_config
    _trusted_proxy_config = None


def extract_client_ip(
    request_headers: dict,
    remote_addr: str,
    x_forwarded_for: Optional[str] = None,
    x_real_ip: Optional[str] = None,
) -> str:
    """
    Extract the real client IP considering trusted proxies.

    Priority (when trusted proxy is configured):
    1. X-Real-IP header (if connection is from trusted proxy)
    2. X-Forwarded-For header (first non-trusted IP, if connection is from trusted proxy)
    3. Remote address (direct connection)

    If no trusted proxy is configured, returns remote_addr directly.
    """
    config = get_trusted_proxy_config()

    # If no trusted proxies configured, return direct connection IP
    if not config.cidrs:
        return remote_addr

    # Check if the direct connection comes from a trusted proxy
    if not config.is_trusted(remote_addr):
        # Direct connection not from trusted proxy - use remote_addr
        return remote_addr

    # Connection is from trusted proxy - trust the headers set by the proxy
    # X-Real-IP takes precedence if present
    if x_real_ip:
        return x_real_ip

    # Parse X-Forwarded-For (comma-separated list: client, proxy1, proxy2...)
    if x_forwarded_for:
        forwarded_ips = [ip.strip() for ip in x_forwarded_for.split(",")]
        # Find first IP that is NOT from a trusted proxy
        for ip in forwarded_ips:
            if ip and not config.is_trusted(ip):
                return ip
        # All forwarded IPs are trusted proxies - use the first one
        if forwarded_ips:
            return forwarded_ips[0]

    # Fallback to remote address
    return remote_addr


def extract_client_ip_from_request(request) -> str:
    """
    Extract client IP from FastAPI Request object.

    Args:
        request: FastAPI Request object

    Returns:
        Client IP address string
    """
    headers = dict(request.headers)
    remote_addr = request.client.host if request.client else "unknown"

    x_forwarded_for = headers.get("x-forwarded-for")
    x_real_ip = headers.get("x-real-ip")

    return extract_client_ip(headers, remote_addr, x_forwarded_for, x_real_ip)