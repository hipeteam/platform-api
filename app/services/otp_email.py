"""Gmail SMTP email sender for OTP / transactional messages.

Backward-compatible wrapper around :class:`app.services.smtp_email.SmtpEmailProvider`.
Configuration via environment variables (see Settings):
  SMTP_HOST, SMTP_PORT, SMTP_USER, SMTP_PASSWORD, SMTP_FROM_NAME, FRONTEND_URL
"""

from __future__ import annotations

import logging
from typing import Optional

from app.services.email_provider import EmailProviderConfigurationError
from app.services.smtp_email import smtp_provider

logger = logging.getLogger(__name__)


def send_otp_email(to_email: str, display_name: str, otp: str) -> bool:
    """Send a 6-digit OTP reset code to *to_email*.

    Returns True on success, False if SMTP is not configured or delivery failed.
    Errors are logged but never raised – the caller decides how to handle.

    Security: the OTP value is never written to server logs.
    """
    if not smtp_provider.validate_recipient(to_email):
        logger.warning("Invalid recipient address: %s", to_email)
        return False

    subject = "Mã OTP đặt lại mật khẩu"
    frontend_url = getattr(smtp_provider, "_frontend_url", "https://localhost")

    html_body = f"""<!DOCTYPE html>
<html lang="vi">
<head><meta charset="UTF-8"/></head>
<body style="font-family:Arial,sans-serif;background:#f1f5f9;margin:0;padding:24px;">
  <div style="max-width:480px;margin:0 auto;background:#ffffff;border-radius:12px;
              padding:32px 28px;box-shadow:0 4px 16px rgba(0,0,0,0.08);">
    <h2 style="margin:0 0 8px;color:#0f172a;font-size:1.3rem;">
      🔐 Đặt lại mật khẩu
    </h2>
    <p style="color:#475569;font-size:0.95rem;margin:0 0 24px;">
      Xin chào <strong>{display_name}</strong>,<br/>
      Chúng tôi nhận được yêu cầu đặt lại mật khẩu cho tài khoản của bạn.
    </p>
    <div style="text-align:center;margin:0 0 24px;">
      <div style="display:inline-block;background:#0f172a;color:#fbbf24;
                  font-size:2rem;font-weight:900;letter-spacing:0.25em;
                  border-radius:10px;padding:12px 28px;">
        {otp}
      </div>
    </div>
    <p style="color:#64748b;font-size:0.85rem;margin:0 0 8px;">
      ⏳ Mã có hiệu lực trong <strong>10 phút</strong>.
    </p>
    <p style="color:#64748b;font-size:0.85rem;margin:0 0 24px;">
      Nếu bạn không yêu cầu đặt lại mật khẩu, hãy bỏ qua email này —
      tài khoản của bạn vẫn an toàn.
    </p>
    <hr style="border:none;border-top:1px solid #e2e8f0;margin:0 0 16px;"/>
    <p style="color:#94a3b8;font-size:0.78rem;margin:0;">
      © DevNexus · <a href="{frontend_url}" style="color:#94a3b8;">{frontend_url}</a>
    </p>
  </div>
</body>
</html>"""

    text_body = (
        f"Mã OTP đặt lại mật khẩu của bạn: {otp}\n"
        f"Hiệu lực trong 10 phút.\n"
        f"Nếu bạn không yêu cầu, hãy bỏ qua email này."
    )

    try:
        return smtp_provider.send_email(
            to_email=to_email,
            subject=subject,
            text_body=text_body,
            html_body=html_body,
        )
    except EmailProviderConfigurationError:
        logger.warning(
            "SMTP not configured (SMTP_USER / SMTP_PASSWORD missing). "
            "OTP for %s not delivered.",
            to_email,
        )
        return False
    except Exception:
        logger.exception("Failed to send OTP email to %s", to_email)
        return False


def get_email_provider() -> Optional[object]:
    """Return the configured email provider, or None if not configured."""
    if smtp_provider._is_configured():
        return smtp_provider
    return None
