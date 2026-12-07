//! Error types for the HoYoLab API client.

use crate::retcode;
use crate::retcode::RetcodeKind;
pub use storekeeper_client_core::ClientError;
use storekeeper_core::FailureKind;
use thiserror::Error;

/// Error type for HoYoLab API operations.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum Error {
    /// Base client error (HTTP, deserialization, API errors).
    #[error(transparent)]
    Client(#[from] ClientError),

    /// Temporary throttle reported in the response body.
    #[error("HoYoLab rate limit (retcode {retcode}): {message}")]
    RateLimited {
        /// API retcode for the throttle.
        retcode: i32,
        /// API message returned with the retcode.
        message: String,
    },

    /// The sign endpoint accepted the request but the follow-up status remains
    /// unsigned.
    #[error("Sign accepted but the reward is still unclaimed (risk_code {risk_code:?})")]
    ClaimNotRegistered {
        /// Risk-control code returned by the sign endpoint, when present.
        risk_code: Option<i32>,
    },

    /// Error from the storekeeper-core crate.
    #[error(transparent)]
    Core(#[from] storekeeper_core::Error),
}

impl Error {
    /// Return whether retrying the error can succeed.
    ///
    /// Return `false` for core errors and API errors classified as
    /// rate-limited, cookie, account, already-claimed, or redemption
    /// failures. Return `true` for other errors, including the
    /// `RateLimited` variant, transport and deserialization failures,
    /// geetest and request errors, and unknown API retcodes.
    #[must_use]
    pub fn is_recoverable(&self) -> bool {
        match self {
            Self::Client(ClientError::ApiError { code, .. }) => {
                retcode::lookup(*code).is_none_or(|entry| match entry.kind {
                    RetcodeKind::Cooldown | RetcodeKind::Geetest | RetcodeKind::Request => true,
                    RetcodeKind::RateLimited
                    | RetcodeKind::Cookie
                    | RetcodeKind::Account
                    | RetcodeKind::AlreadyClaimed
                    | RetcodeKind::Redemption => false,
                })
            }
            Self::Client(error @ ClientError::HttpStatus { .. }) => error.is_transient(),
            Self::Core(_) => false,
            _ => true,
        }
    }

    /// Classify the error by what the user can do about it.
    ///
    /// - Cookie retcodes mean the configured cookie is rejected.
    /// - Cooldown and quota retcodes, the `RateLimited` variant, and transient
    ///   transport errors clear on a later request.
    /// - Every other error is unexpected.
    #[must_use]
    pub fn failure_kind(&self) -> FailureKind {
        match self {
            Self::Client(ClientError::ApiError { code, .. }) => {
                match retcode::lookup(*code).map(|entry| entry.kind) {
                    Some(RetcodeKind::Cookie) => FailureKind::CredentialsRejected,
                    Some(RetcodeKind::Cooldown | RetcodeKind::RateLimited) => {
                        FailureKind::Temporary
                    }
                    Some(
                        RetcodeKind::Account
                        | RetcodeKind::AlreadyClaimed
                        | RetcodeKind::Geetest
                        | RetcodeKind::Redemption
                        | RetcodeKind::Request,
                    )
                    | None => FailureKind::Unexpected,
                }
            }
            Self::Client(error) if error.is_transient() => FailureKind::Temporary,
            Self::RateLimited { .. } => FailureKind::Temporary,
            Self::Client(_) | Self::ClaimNotRegistered { .. } | Self::Core(_) => {
                FailureKind::Unexpected
            }
        }
    }
}

/// Result type alias using the HoYoLab Error type.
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
    fn a_self_clearing_failure_is_recoverable() {
        let recoverable: [Error; 7] = [
            Error::RateLimited {
                retcode: -1004,
                message: "Too many attempts. Please try again later.".to_string(),
            },
            Error::ClaimNotRegistered { risk_code: None },
            Error::Client(ClientError::api_error(-3102, "geetest")),
            Error::Client(ClientError::api_error(-10001, "malformed")),
            Error::Client(ClientError::api_error(-1002, "unrecognized")),
            Error::Client(ClientError::http_status(503, "service unavailable")),
            Error::Client(ClientError::Middleware("connector failed".to_string())),
        ];

        for error in recoverable {
            assert!(error.is_recoverable(), "{error} is recoverable");
        }
    }

    #[test]
    fn a_failure_needing_the_user_or_the_next_day_is_not_recoverable() {
        let permanent: [Error; 6] = [
            Error::Client(ClientError::api_error(-100, "not logged in")),
            Error::Client(ClientError::api_error(-10002, "no game account")),
            Error::Client(ClientError::api_error(-5003, "already signed")),
            Error::Client(ClientError::api_error(10101, "30 accounts per day")),
            Error::Client(ClientError::api_error(-2016, "redemption cooldown")),
            Error::Client(ClientError::http_status(403, "forbidden")),
        ];

        for error in permanent {
            assert!(!error.is_recoverable(), "{error} is not recoverable");
        }
    }

    #[test]
    fn cookie_retcodes_are_rejected_credentials() {
        for code in [-100, 10001, 10103, -1071] {
            let error = Error::Client(ClientError::api_error(code, "cookie"));
            assert_eq!(
                error.failure_kind(),
                FailureKind::CredentialsRejected,
                "retcode {code}"
            );
        }
    }

    #[test]
    fn throttles_and_transport_failures_are_temporary() {
        let temporary: [Error; 4] = [
            Error::RateLimited {
                retcode: -1004,
                message: "Too many attempts. Please try again later.".to_string(),
            },
            Error::Client(ClientError::api_error(10101, "30 accounts per day")),
            Error::Client(ClientError::http_status(503, "service unavailable")),
            Error::Client(ClientError::Middleware("connector failed".to_string())),
        ];

        for error in temporary {
            assert_eq!(error.failure_kind(), FailureKind::Temporary, "{error}");
        }
    }

    #[test]
    fn other_failures_are_unexpected() {
        let unexpected: [Error; 5] = [
            Error::Client(ClientError::api_error(-10002, "no game account")),
            Error::Client(ClientError::api_error(-1002, "unrecognized")),
            Error::Client(ClientError::http_status(403, "forbidden")),
            Error::Client(ClientError::from(
                serde_json::from_str::<u8>("x").expect_err("not a number"),
            )),
            Error::ClaimNotRegistered { risk_code: None },
        ];

        for error in unexpected {
            assert_eq!(error.failure_kind(), FailureKind::Unexpected, "{error}");
        }
    }
}
