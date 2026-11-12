"""SMTP email provider implementation.

Uses configuration from :class:`app.config.settings.Settings`:
  SMTP_HOST, SMTP_PORT, SMTP_USER, SMTP_PASSWORD, SMTP_FROM_NAME, FRONTEND_URL

Production delivery is BLOCKED unless SMTP_USER and SMTP_PASSWORD are set.
"""

from __future__ import annotations

import logging
import smtplib
import ssl
from email.mime.multipart import MIMEMultipart
from email.mime.text import MIMEText
from typing import Any

from app.config.settings import settings as _settings
from app.services.email_provider import (
    EmailProvider,
    EmailProviderConfigurationError,
    EmailProviderError,
)

logger = logging.getLogger(__name__)


class SmtpEmailProvider(EmailProvider):
    """SMTP-based email provider using STARTTLS.

    Safe to instantiate without credentials; delivery raises
    :class:`EmailProviderConfigurationError` when SMTP_USER/SMTP_PASSWORD
    are absent.
    """

    def __init__(self) -> None:
        self._host: str = getattr(_settings, "smtp_host", "smtp.gmail.com")
        self._port: int = int(getattr(_settings, "smtp_port", 587))
        self._user: str = getattr(_settings, "smtp_user", "") or ""
        self._password: str = getattr(_settings, "smtp_password", "") or ""
        self._from_name: str = getattr(_settings, "smtp_from_name", "DevNexus Support")
        self._frontend_url: str = getattr(_settings, "frontend_url", "https://localhost")
        self._timeout: float = 10.0

    def _is_configured(self) -> bool:
        return bool(self._user and self._password)

    def send_email(
        self,
        to_email: str,
        subject: str,
        text_body: str | None = None,
        html_body: str | None = None,
    ) -> bool:
        if not self._is_configured():
            raise EmailProviderConfigurationError(
                "SMTP not configured (SMTP_USER / SMTP_PASSWORD missing)"
            )
        if not self.validate_recipient(to_email):
            logger.warning("Invalid recipient address: %s", to_email)
            return False

        msg = MIMEMultipart("alternative")
        msg["Subject"] = subject
        msg["From"] = f"{self._from_name} <{self._user}>"
        msg["To"] = to_email
        if text_body:
            msg.attach(MIMEText(text_body, "plain", "utf-8"))
        if html_body:
            msg.attach(MIMEText(html_body, "html", "utf-8"))

        try:
            context = ssl.create_default_context()
            with smtplib.SMTP(self._host, self._port, timeout=self._timeout) as smtp:
                smtp.ehlo()
                smtp.starttls(context=context)
                smtp.login(self._user, self._password)
                smtp.sendmail(self._user, to_email, msg.as_string())
            logger.info("Email sent to %s", to_email)
            return True
        except smtplib.SMTPAuthenticationError as exc:
            logger.warning("SMTP authentication failed for %s", to_email)
            raise EmailProviderError("SMTP authentication failed") from exc
        except smtplib.SMTPServerDisconnected as exc:
            logger.warning("SMTP server disconnected for %s", to_email)
            raise EmailProviderError("SMTP server disconnected") from exc
        except (smtplib.SMTPException, OSError, ssl.SSLError) as exc:
            logger.warning("SMTP delivery failed for %s", to_email)
            raise EmailProviderError(f"SMTP delivery failed: {exc}") from exc

    def send_template(
        self,
        to_email: str,
        subject: str,
        template_name: str,
        context: dict[str, Any],
    ) -> bool:
        """Send a templated email.

        The SMTP provider renders a simple text body from the context.
        Subclasses can override for real template engines.
        """
        text_body = "\n".join(f"{k}: {v}" for k, v in context.items())
        return self.send_email(to_email=to_email, subject=subject, text_body=text_body)

    def health_check(self) -> dict[str, str]:
        if not self._is_configured():
            return {"status": "unavailable", "reason": "SMTP credentials not configured"}
        try:
            context = ssl.create_default_context()
            with smtplib.SMTP(self._host, self._port, timeout=self._timeout) as smtp:
                smtp.ehlo()
                smtp.starttls(context=context)
                if self._user and self._password:
                    smtp.login(self._user, self._password)
            return {"status": "ok"}
        except Exception as exc:  # noqa: BLE001 - health check should never crash
            return {"status": "degraded", "reason": str(exc)[:200]}


# Module-level singleton for backward compatibility.
smtp_provider = SmtpEmailProvider()
