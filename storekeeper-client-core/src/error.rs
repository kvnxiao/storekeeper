//! Base error types for API clients.

use thiserror::Error;

/// Base error type shared by all API clients.
///
/// Client implementations should create their own error enum that wraps
/// this type via `#[from]` and adds client-specific variants.
#[derive(Error, Debug)]
pub enum ClientError {
    /// HTTP request failed.
    #[error("HTTP request failed: {0}")]
    HttpRequest(#[from] reqwest::Error),

    /// Failed to deserialize API response.
    #[error("Failed to deserialize response: {0}")]
    Deserialize(#[from] serde_json::Error),

    /// API returned an error response.
    ///
    /// `code` is the API code from the response body. API codes and HTTP status
    /// codes use separate numeric ranges; non-success HTTP responses map to
    /// [`ClientError::HttpStatus`].
    #[error("API error (code {code}): {message}")]
    ApiError {
        /// Error code from the API.
        code: i32,
        /// Error message from the API.
        message: String,
    },

    /// HTTP response has a non-success status.
    #[error("HTTP {status}: {message}")]
    HttpStatus {
        /// HTTP status code from the response.
        status: u16,
        /// Description of the HTTP failure.
        message: String,
    },

    /// Request middleware failed.
    #[error("Request middleware failed: {0}")]
    Middleware(String),

    /// Authentication failed or expired.
    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),

    /// Invalid configuration.
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
}

impl ClientError {
    /// Creates a new API error.
    #[must_use]
    pub fn api_error(code: i32, message: impl Into<String>) -> Self {
        Self::ApiError {
            code,
            message: message.into(),
        }
    }

    /// Creates a new HTTP status error.
    #[must_use]
    pub fn http_status(status: u16, message: impl Into<String>) -> Self {
        Self::HttpStatus {
            status,
            message: message.into(),
        }
    }

    /// Creates a new authentication error.
    #[must_use]
    pub fn auth_failed(reason: impl Into<String>) -> Self {
        Self::AuthenticationFailed(reason.into())
    }

    /// Creates a new configuration error.
    #[must_use]
    pub fn invalid_config(reason: impl Into<String>) -> Self {
        Self::InvalidConfig(reason.into())
    }

    /// Returns whether repeating the request unchanged can succeed.
    ///
    /// - True for connection and timeout failures, middleware failures, and
    ///   HTTP 408, 429, and 5xx statuses.
    /// - False for API errors, which each client classifies by its own codes,
    ///   for requests that cannot be built or redirected, and for unreadable
    ///   responses and configuration errors.
    #[must_use]
    pub fn is_transient(&self) -> bool {
        match self {
            Self::HttpRequest(error) => {
                !(error.is_builder() || error.is_redirect() || error.is_decode())
            }
            Self::Middleware(_) => true,
            Self::HttpStatus { status, .. } => matches!(status, 408 | 429 | 500..=599),
            Self::Deserialize(_)
            | Self::ApiError { .. }
            | Self::AuthenticationFailed(_)
            | Self::InvalidConfig(_) => false,
        }
    }

    /// Returns the error code if this is an API error.
    #[must_use]
    pub fn api_error_code(&self) -> Option<i32> {
        match self {
            Self::ApiError { code, .. } => Some(*code),
            Self::HttpRequest(_)
            | Self::Deserialize(_)
            | Self::HttpStatus { .. }
            | Self::Middleware(_)
            | Self::AuthenticationFailed(_)
            | Self::InvalidConfig(_) => None,
        }
    }
}

impl From<reqwest_middleware::Error> for ClientError {
    fn from(err: reqwest_middleware::Error) -> Self {
        match err {
            reqwest_middleware::Error::Reqwest(e) => Self::HttpRequest(e),
            reqwest_middleware::Error::Middleware(e) => Self::Middleware(e.to_string()),
        }
    }
}

/// Result type alias using the base `ClientError` type.
pub type Result<T> = std::result::Result<T, ClientError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_crosses_task_boundaries() {
        const fn assert_send<T: Send>() {}
        const fn assert_sync<T: Sync>() {}
        assert_send::<ClientError>();
        assert_sync::<ClientError>();
    }

    #[test]
    fn throttles_server_errors_and_middleware_failures_are_transient() {
        let transient = [
            ClientError::http_status(408, "request timeout"),
            ClientError::http_status(429, "too many requests"),
            ClientError::http_status(503, "service unavailable"),
            ClientError::Middleware("connector failed".to_string()),
        ];

        for error in transient {
            assert!(error.is_transient(), "{error} is transient");
        }
    }

    #[test]
    fn api_client_and_parse_errors_are_not_transient() {
        let lasting = [
            ClientError::http_status(403, "forbidden"),
            ClientError::http_status(404, "not found"),
            ClientError::api_error(-100, "Cookies are not valid."),
            ClientError::from(serde_json::from_str::<u8>("x").expect_err("not a number")),
            ClientError::auth_failed("expired"),
            ClientError::invalid_config("missing uid"),
            ClientError::from(
                reqwest::Client::new()
                    .get("http://localhost")
                    .header(
                        "cookie", "a
b",
                    )
                    .build()
                    .expect_err("a header value cannot hold a newline"),
            ),
        ];

        for error in lasting {
            assert!(!error.is_transient(), "{error} is not transient");
        }
    }
}
