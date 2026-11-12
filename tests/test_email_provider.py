"""Tests for the email provider abstraction.

All tests use mocks — no real SMTP connections, no real emails sent.
"""

import smtplib
from unittest.mock import MagicMock, patch

import pytest

from app.services.email_provider import (
    EmailProvider,
    EmailProviderConfigurationError,
    EmailProviderError,
)
from app.services.smtp_email import SmtpEmailProvider


class TestEmailProviderInterface:
    """The abstract interface defines the contract."""

    def test_interface_has_required_methods(self):
        for method in ("send_email", "send_template", "health_check"):
            assert hasattr(EmailProvider, method)
            assert callable(getattr(EmailProvider, method))

    def test_validate_recipient_rejects_invalid(self):
        assert EmailProvider.validate_recipient(None) is False
        assert EmailProvider.validate_recipient("") is False
        assert EmailProvider.validate_recipient("not-an-email") is False
        assert EmailProvider.validate_recipient("user@example.com") is True
        assert EmailProvider.validate_recipient("user@example.com\n") is False
        assert EmailProvider.validate_recipient("user@example.com\r") is False


class TestSmtpEmailProvider:
    """SMTP provider tests with mocked smtplib."""

    @pytest.fixture
    def provider(self):
        return SmtpEmailProvider()

    def test_not_configured_raises_configuration_error(self, provider):
        """When SMTP_USER/SMTP_PASSWORD are absent, delivery raises configuration error."""
        with patch.object(provider, "_is_configured", return_value=False):
            with pytest.raises(EmailProviderConfigurationError):
                provider.send_email(
                    to_email="user@example.com",
                    subject="Test",
                    text_body="Hello",
                )

    def test_invalid_recipient_returns_false(self, provider):
        """Invalid recipient addresses are rejected before any SMTP call."""
        with patch.object(provider, "_is_configured", return_value=True):
            result = provider.send_email(
                to_email="not-an-email",
                subject="Test",
                text_body="Hello",
            )
            assert result is False

    def test_auth_failure_raises_provider_error(self, provider):
        """SMTP authentication failure is wrapped in EmailProviderError."""
        mock_smtp = MagicMock()
        mock_smtp.__enter__.return_value = mock_smtp
        mock_smtp.__exit__.return_value = False  # allow exceptions to propagate
        mock_smtp.login.side_effect = smtplib.SMTPAuthenticationError(535, b"creds")
        with patch.object(provider, "_is_configured", return_value=True):
            with patch("smtplib.SMTP", return_value=mock_smtp):
                with pytest.raises(EmailProviderError):
                    provider.send_email(
                        to_email="user@example.com",
                        subject="Test",
                        text_body="Hello",
                    )

    def test_server_disconnected_raises_provider_error(self, provider):
        """SMTP server disconnection is wrapped in EmailProviderError."""
        mock_smtp = MagicMock()
        mock_smtp.__enter__.return_value = mock_smtp
        mock_smtp.__exit__.return_value = False  # allow exceptions to propagate
        mock_smtp.login.side_effect = smtplib.SMTPServerDisconnected()
        with patch.object(provider, "_is_configured", return_value=True):
            with patch("smtplib.SMTP", return_value=mock_smtp):
                with pytest.raises(EmailProviderError):
                    provider.send_email(
                        to_email="user@example.com",
                        subject="Test",
                        text_body="Hello",
                    )

    def test_successful_send(self, provider):
        """Successful SMTP send returns True."""
        mock_smtp = MagicMock()
        mock_smtp.__enter__.return_value = mock_smtp
        mock_smtp.__exit__.return_value = False
        with patch.object(provider, "_is_configured", return_value=True):
            with patch("smtplib.SMTP", return_value=mock_smtp):
                result = provider.send_email(
                    to_email="user@example.com",
                    subject="Test",
                    text_body="Hello",
                )
                assert result is True


class TestSendOtpEmailBackwardCompat:
    """Backward-compatible send_otp_email wrapper tests."""

    @pytest.fixture
    def mock_provider(self):
        with patch("app.services.otp_email.smtp_provider") as mock:
            yield mock

    def test_otp_email_success(self, mock_provider):
        mock_provider.validate_recipient.return_value = True
        mock_provider._is_configured.return_value = True
        mock_provider.send_email.return_value = True

        from app.services.otp_email import send_otp_email

        result = send_otp_email("user@example.com", "User", "123456")
        assert result is True
        mock_provider.send_email.assert_called_once()

    def test_otp_email_not_configured(self, mock_provider):
        mock_provider.validate_recipient.return_value = True
        mock_provider._is_configured.return_value = False
        mock_provider.send_email.side_effect = EmailProviderConfigurationError(
            "SMTP not configured"
        )

        from app.services.otp_email import send_otp_email

        result = send_otp_email("user@example.com", "User", "123456")
        assert result is False

    def test_otp_email_invalid_recipient(self, mock_provider):
        mock_provider.validate_recipient.return_value = False

        from app.services.otp_email import send_otp_email

        result = send_otp_email("not-an-email", "User", "123456")
        assert result is False

    def test_otp_email_never_logs_otp(self, mock_provider, caplog):
        """OTP value must never appear in logs."""
        mock_provider.validate_recipient.return_value = True
        mock_provider._is_configured.return_value = True
        mock_provider.send_email.return_value = True

        from app.services.otp_email import send_otp_email

        send_otp_email("user@example.com", "User", "SECRET-OTP-123")
        log_text = caplog.text
        assert "SECRET-OTP-123" not in log_text

    def test_otp_email_exception_returns_false(self, mock_provider):
        mock_provider.validate_recipient.return_value = True
        mock_provider._is_configured.return_value = True
        mock_provider.send_email.side_effect = RuntimeError("network down")

        from app.services.otp_email import send_otp_email

        result = send_otp_email("user@example.com", "User", "123456")
        assert result is False
