//! Error types for the Kuro Games API client.

pub use storekeeper_client_core::ClientError;
use storekeeper_core::FailureKind;
use thiserror::Error;

/// Error type for Kuro Games API operations.
#[derive(Error, Debug)]
pub enum Error {
    /// Base client error (HTTP, deserialization, API errors).
    #[error(transparent)]
    Client(#[from] ClientError),

    /// Server requested retry (code 1005).
    #[error("Server requested retry (code 1005)")]
    RetryRequested,

    /// Failed to parse nested JSON data.
    #[error("Failed to parse nested data: {0}")]
    NestedDataParseFailed(String),

    /// An XOR-5 payload contains a byte outside ASCII.
    #[error("XOR-5 payload is not ASCII")]
    NonAsciiXor5Payload,

    /// Error from the storekeeper-core crate.
    #[error(transparent)]
    Core(#[from] storekeeper_core::Error),
}

impl Error {
    /// Classify the error by what the user can do about it.
    ///
    /// - Every Kuro API error counts as a rejected OAuth code. Kuro does not
    ///   document its error codes, and `check_auth` applies the same rule.
    /// - A retry request (code 1005) and transient transport errors clear on a
    ///   later request.
    /// - Every other error is unexpected.
    #[must_use]
    pub fn failure_kind(&self) -> FailureKind {
        match self {
            Self::Client(ClientError::ApiError { .. }) => FailureKind::CredentialsRejected,
            Self::Client(error) if error.is_transient() => FailureKind::Temporary,
            Self::RetryRequested => FailureKind::Temporary,
            Self::Client(_)
            | Self::NestedDataParseFailed(_)
            | Self::NonAsciiXor5Payload
            | Self::Core(_) => FailureKind::Unexpected,
        }
    }
}

/// Result type alias using the Kuro Error type.
pub type Result<T> = std::result::Result<T, Error>;
impl From<reqwest::Error> for Error {
    fn from(err: reqwest::Error) -> Self {
        Self::Client(ClientError::from(err))
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Client(ClientError::from(err))
    }
}

impl From<reqwest_middleware::Error> for Error {
    fn from(err: reqwest_middleware::Error) -> Self {
        Self::Client(ClientError::from(err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_crosses_task_boundaries() {
        const fn assert_send<T: Send>() {}
        const fn assert_sync<T: Sync>() {}
        assert_send::<Error>();
        assert_sync::<Error>();
    }

    #[test]
    fn an_api_error_is_a_rejected_oauth_code() {
        let error = Error::Client(ClientError::api_error(220, "token expired"));
        assert_eq!(error.failure_kind(), FailureKind::CredentialsRejected);
    }

    #[test]
    fn a_retry_request_or_transport_failure_is_temporary() {
        let temporary = [
            Error::RetryRequested,
            Error::Client(ClientError::http_status(502, "bad gateway")),
            Error::Client(ClientError::Middleware("connector failed".to_string())),
        ];

        for error in temporary {
            assert_eq!(error.failure_kind(), FailureKind::Temporary, "{error}");
        }
    }

    #[test]
    fn an_unreadable_response_is_unexpected() {
        let unexpected = [
            Error::NestedDataParseFailed("missing roleId".to_string()),
            Error::NonAsciiXor5Payload,
            Error::Client(ClientError::http_status(404, "not found")),
        ];

        for error in unexpected {
            assert_eq!(error.failure_kind(), FailureKind::Unexpected, "{error}");
        }
    }
}
