"""Common error definitions and exception classes for the DevNexus API.

Error codes follow the ERR_<CATEGORY>_<CONDITION> convention and are stable
across releases so frontend clients can program against them. HTTP status codes
are intentionally coupled to each error code.

Existing API contracts that raise fastapi.HTTPException with {"detail": "..."}
remain unchanged: FastAPI's default exception handler preserves that envelope.
This module is used by new code and by global exception handlers registered in
app/main.py.
"""

from fastapi import HTTPException
from starlette.status import (
    HTTP_400_BAD_REQUEST,
    HTTP_401_UNAUTHORIZED,
    HTTP_403_FORBIDDEN,
    HTTP_404_NOT_FOUND,
    HTTP_409_CONFLICT,
    HTTP_413_CONTENT_TOO_LARGE,
    HTTP_429_TOO_MANY_REQUESTS,
    HTTP_500_INTERNAL_SERVER_ERROR,
    HTTP_501_NOT_IMPLEMENTED,
    HTTP_503_SERVICE_UNAVAILABLE,
)

# --------------------------------------------------------------------------- #
# Error codes                                                                 #
# --------------------------------------------------------------------------- #

ERR_VALIDATION_ERROR = "ERR_VALIDATION_ERROR"
ERR_NOT_FOUND = "ERR_NOT_FOUND"
ERR_CONFLICT = "ERR_CONFLICT"
ERR_UNAUTHORIZED = "ERR_UNAUTHORIZED"
ERR_FORBIDDEN = "ERR_FORBIDDEN"
ERR_TOO_MANY_REQUESTS = "ERR_TOO_MANY_REQUESTS"
ERR_REQUEST_TOO_LARGE = "ERR_REQUEST_TOO_LARGE"
ERR_INTERNAL_SERVER_ERROR = "ERR_INTERNAL_SERVER_ERROR"
ERR_SERVICE_UNAVAILABLE = "ERR_SERVICE_UNAVAILABLE"
ERR_NOT_IMPLEMENTED = "ERR_NOT_IMPLEMENTED"

# Map error code -> default HTTP status code
ERROR_CODE_STATUS = {
    ERR_VALIDATION_ERROR: HTTP_400_BAD_REQUEST,
    ERR_NOT_FOUND: HTTP_404_NOT_FOUND,
    ERR_CONFLICT: HTTP_409_CONFLICT,
    ERR_UNAUTHORIZED: HTTP_401_UNAUTHORIZED,
    ERR_FORBIDDEN: HTTP_403_FORBIDDEN,
    ERR_TOO_MANY_REQUESTS: HTTP_429_TOO_MANY_REQUESTS,
    ERR_REQUEST_TOO_LARGE: HTTP_413_CONTENT_TOO_LARGE,
    ERR_INTERNAL_SERVER_ERROR: HTTP_500_INTERNAL_SERVER_ERROR,
    ERR_SERVICE_UNAVAILABLE: HTTP_503_SERVICE_UNAVAILABLE,
    ERR_NOT_IMPLEMENTED: HTTP_501_NOT_IMPLEMENTED,
}


# --------------------------------------------------------------------------- #
# Exception classes                                                           #
# --------------------------------------------------------------------------- #


class APIError(Exception):
    """Base class for structured API errors with a stable error code."""

    error_code: str = ERR_INTERNAL_SERVER_ERROR
    status_code: int = HTTP_500_INTERNAL_SERVER_ERROR
    message: str = "An internal server error occurred."

    def __init__(self, message: str | None = None, error_code: str | None = None):
        if message is not None:
            self.message = message
        if error_code is not None:
            self.error_code = error_code
            self.status_code = ERROR_CODE_STATUS.get(error_code, HTTP_500_INTERNAL_SERVER_ERROR)
        super().__init__(self.message)

    def to_dict(self) -> dict:
        return {
            "error": {
                "code": self.error_code,
                "message": self.message,
                "status_code": self.status_code,
            }
        }


class ValidationError(APIError):
    error_code = ERR_VALIDATION_ERROR
    status_code = HTTP_400_BAD_REQUEST
    message = "Validation failed."


class NotFoundError(APIError):
    error_code = ERR_NOT_FOUND
    status_code = HTTP_404_NOT_FOUND
    message = "Resource not found."


class ConflictError(APIError):
    error_code = ERR_CONFLICT
    status_code = HTTP_409_CONFLICT
    message = "Resource conflict."


class UnauthorizedError(APIError):
    error_code = ERR_UNAUTHORIZED
    status_code = HTTP_401_UNAUTHORIZED
    message = "Authentication required."


class ForbiddenError(APIError):
    error_code = ERR_FORBIDDEN
    status_code = HTTP_403_FORBIDDEN
    message = "Access denied."


class TooManyRequestsError(APIError):
    error_code = ERR_TOO_MANY_REQUESTS
    status_code = HTTP_429_TOO_MANY_REQUESTS
    message = "Too many requests. Please try again later."


class RequestTooLargeError(APIError):
    error_code = ERR_REQUEST_TOO_LARGE
    status_code = HTTP_413_CONTENT_TOO_LARGE
    message = "Request body too large."


class ServiceUnavailableError(APIError):
    error_code = ERR_SERVICE_UNAVAILABLE
    status_code = HTTP_503_SERVICE_UNAVAILABLE
    message = "Service temporarily unavailable."


class NotImplementedError(APIError):
    error_code = ERR_NOT_IMPLEMENTED
    status_code = HTTP_501_NOT_IMPLEMENTED
    message = "Not implemented."


def http_exception_to_api_error(exc: HTTPException) -> APIError:
    """Convert a fastapi.HTTPException to an APIError for standardized handling."""
    detail = exc.detail if isinstance(exc.detail, str) else str(exc.detail)
    code_map = {
        400: ERR_VALIDATION_ERROR,
        401: ERR_UNAUTHORIZED,
        403: ERR_FORBIDDEN,
        404: ERR_NOT_FOUND,
        409: ERR_CONFLICT,
        413: ERR_REQUEST_TOO_LARGE,
        429: ERR_TOO_MANY_REQUESTS,
        500: ERR_INTERNAL_SERVER_ERROR,
        501: ERR_NOT_IMPLEMENTED,
        503: ERR_SERVICE_UNAVAILABLE,
    }
    error_code = code_map.get(exc.status_code, ERR_INTERNAL_SERVER_ERROR)
    return APIError(message=detail, error_code=error_code)
