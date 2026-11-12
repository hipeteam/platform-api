"""Email provider abstraction for transactional email delivery.

Defines a small, mockable interface for sending email. Concrete providers
(SMTP, transactional API) implement this interface. The application never
depends on a specific provider directly.

Security rules:
- Never log email credentials.
- Never log password reset tokens or OTPs.
- Validate recipient addresses.
- Avoid email header injection.
"""

from __future__ import annotations

import re
from abc import ABC, abstractmethod
from typing import Any

# Reasonable recipient validation: local@domain.tld, no newlines/CR to prevent
# header injection.
_EMAIL_RE = re.compile(r"^[^\s@<>]+@[^\s@<>]+\.[^\s@<>]+$")


class EmailProviderError(Exception):
    """Base error for email provider failures."""


class EmailProviderConfigurationError(EmailProviderError):
    """Provider is not configured (missing credentials, etc.)."""


class EmailProvider(ABC):
    """Abstract email provider interface.

    Implementations must be safe to instantiate without credentials (for
    test/local environments) and must raise :class:`EmailProviderConfigurationError`
    when delivery is attempted without proper configuration.
    """

    @abstractmethod
    def send_email(
        self,
        to_email: str,
        subject: str,
        text_body: str | None = None,
        html_body: str | None = None,
    ) -> bool:
        """Send an email to *to_email*.

        Returns True on successful delivery, False on transient failure.
        Raises :class:`EmailProviderConfigurationError` if the provider is
        not configured.
        """

    @abstractmethod
    def send_template(
        self,
        to_email: str,
        subject: str,
        template_name: str,
        context: dict[str, Any],
    ) -> bool:
        """Send a templated email. Returns True on success, False on failure."""

    @abstractmethod
    def health_check(self) -> dict[str, str]:
        """Return provider health status.

        Keys: "status" ("ok", "degraded", "unavailable"), optional "reason".
        Never includes credentials.
        """

    @staticmethod
    def validate_recipient(to_email: str) -> bool:
        """Validate recipient address format and reject header-injection attempts."""
        if not to_email or not isinstance(to_email, str):
            return False
        if "\n" in to_email or "\r" in to_email:
            return False
        return bool(_EMAIL_RE.match(to_email.strip()))
