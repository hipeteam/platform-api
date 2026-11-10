"""Gmail SMTP email sender for OTP / transactional messages.

Configuration via environment variables (see Settings):
  SMTP_HOST     – default smtp.gmail.com
  SMTP_PORT     – default 587 (STARTTLS)
  SMTP_USER     – Gmail address used as sender
  SMTP_PASSWORD – Google App Password (16-char, no spaces)
  SMTP_FROM_NAME – display name in From header (default "DevNexus Support")
  FRONTEND_URL  – used to build support links in mail body
"""

from __future__ import annotations

import logging
import smtplib
import ssl
from email.mime.multipart import MIMEMultipart
from email.mime.text import MIMEText
from typing import Optional

logger = logging.getLogger(__name__)


def _get_smtp_settings() -> tuple[str, int, str, str, str, str]:
    """Return (host, port, user, password, from_name, frontend_url) from env/settings."""
    from app.config.settings import settings as _s  # local import avoids circular deps

    host: str = getattr(_s, "smtp_host", "smtp.gmail.com")
    port: int = int(getattr(_s, "smtp_port", 587))
    user: str = getattr(_s, "smtp_user", "") or ""
    password: str = getattr(_s, "smtp_password", "") or ""
    from_name: str = getattr(_s, "smtp_from_name", "DevNexus Support")
    frontend_url: str = getattr(_s, "frontend_url", "https://hipppo.vercel.app")
    return host, port, user, password, from_name, frontend_url


def send_otp_email(to_email: str, display_name: str, otp: str) -> bool:
    """Send a 6-digit OTP reset code to *to_email*.

    Returns True on success, False if SMTP is not configured or delivery failed.
    Errors are logged but never raised – the caller decides how to handle.
    """
    host, port, user, password, from_name, frontend_url = _get_smtp_settings()

    if not user or not password:
        logger.warning(
            "SMTP not configured (SMTP_USER / SMTP_PASSWORD missing). "
            "OTP for %s: %s",
            to_email,
            otp,
        )
        return False

    subject = "Mã OTP đặt lại mật khẩu" if True else "Password Reset OTP"  # noqa: SIM210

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

    msg = MIMEMultipart("alternative")
    msg["Subject"] = subject
    msg["From"] = f"{from_name} <{user}>"
    msg["To"] = to_email
    msg.attach(MIMEText(text_body, "plain", "utf-8"))
    msg.attach(MIMEText(html_body, "html", "utf-8"))

    try:
        context = ssl.create_default_context()
        with smtplib.SMTP(host, port, timeout=10) as smtp:
            smtp.ehlo()
            smtp.starttls(context=context)
            smtp.login(user, password)
            smtp.sendmail(user, to_email, msg.as_string())
        logger.info("OTP email sent to %s", to_email)
        return True
    except Exception:
        logger.exception("Failed to send OTP email to %s", to_email)
        return False
