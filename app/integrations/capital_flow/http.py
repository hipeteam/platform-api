import time
from dataclasses import dataclass
from urllib.parse import urlparse
from urllib.error import HTTPError, URLError
from urllib.request import HTTPRedirectHandler, Request, build_opener


class _AllowlistedRedirects(HTTPRedirectHandler):
    def __init__(self, allowed_hosts: set[str]):
        self.allowed_hosts = allowed_hosts

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        parsed = urlparse(newurl)
        if parsed.scheme != "https" or parsed.hostname not in self.allowed_hosts:
            raise LiveSourceError("REDIRECT_HOST_NOT_ALLOWED", "upstream redirect host is not allowlisted")
        return super().redirect_request(req, fp, code, msg, headers, newurl)

class LiveSourceError(RuntimeError):
    def __init__(self, category: str, message: str, status: int | None = None, content_type: str | None = None):
        super().__init__(message); self.category = category; self.status = status; self.content_type = content_type

@dataclass
class HttpResponse:
    body: bytes
    content_type: str
    url: str

class HttpClient:
    def __init__(self, allowed_hosts: set[str], timeout: float = 20, max_bytes: int = 20_000_000, user_agent: str = "CapitalFlowRadar/1.0", retries: int = 2):
        self.allowed_hosts, self.timeout, self.max_bytes, self.user_agent, self.retries = allowed_hosts, timeout, max_bytes, user_agent, retries
    def get(self, url: str, accept: str = "*/*") -> HttpResponse:
        parsed = urlparse(url)
        if parsed.scheme != "https" or parsed.hostname not in self.allowed_hosts:
            raise ValueError("URL host is not allowlisted")
        opener = build_opener(_AllowlistedRedirects(self.allowed_hosts))
        last = None
        for attempt in range(self.retries + 1):
            try:
                request = Request(url, headers={"User-Agent": self.user_agent, "Accept": accept})
                with opener.open(request, timeout=self.timeout) as response:
                    content_type = response.headers.get_content_type()
                    body = response.read(self.max_bytes + 1)
                    if len(body) > self.max_bytes: raise LiveSourceError("RESPONSE_TOO_LARGE", "response exceeds maximum size", response.status, content_type)
                    if content_type not in {"application/json", "text/csv", "application/xml", "text/xml"} and not content_type.endswith("+xml"):
                        raise LiveSourceError("INVALID_CONTENT_TYPE", "upstream content type is not supported", response.status, content_type)
                    return HttpResponse(body, content_type, url)
            except HTTPError as exc:
                if exc.code in (401, 403): raise LiveSourceError("HTTP_AUTH_REQUIRED" if exc.code == 401 else "HTTP_FORBIDDEN", "upstream rejected the request", exc.code, exc.headers.get_content_type())
                if exc.code == 404: raise LiveSourceError("HTTP_NOT_FOUND", "upstream endpoint was not found", exc.code)
                if exc.code == 429: last = LiveSourceError("HTTP_RATE_LIMITED", "upstream rate limit", exc.code)
                elif exc.code >= 500: last = LiveSourceError("HTTP_SERVER_ERROR", "upstream server error", exc.code)
                else: raise LiveSourceError("HTTP_ERROR", "upstream request failed", exc.code)
            except TimeoutError as exc:
                last = LiveSourceError("TIMEOUT", "upstream request timed out")
            except URLError as exc:
                last = LiveSourceError("NETWORK_CONNECT_ERROR", "upstream connection failed")
            except LiveSourceError:
                raise
            except OSError as exc:
                last = LiveSourceError("NETWORK_CONNECT_ERROR", "upstream connection failed")
            except ValueError as exc:
                raise LiveSourceError("MALFORMED_RESPONSE", "upstream response was malformed") from exc
            if last:
                if attempt < self.retries: time.sleep(0.2 * (2 ** attempt))
        raise last or LiveSourceError("NETWORK_CONNECT_ERROR", "upstream request failed")
