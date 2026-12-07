//! Per-game fetch outcomes reported to the frontend.

use jiff::Timestamp;
use serde::Deserialize;
use serde::Serialize;
use storekeeper_core::FailureKind;

/// The latest fetch outcome of one game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GameFetchStatus {
    /// When a fetch last succeeded; absent until the first success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_success: Option<Timestamp>,

    /// The failure of the latest fetch; absent once a fetch succeeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<FetchFailure>,
}

/// A failed fetch, classified by what the user can do about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FetchFailure {
    pub kind: FailureKind,
    /// The error and its sources, as the log records them.
    pub message: String,
    pub at: Timestamp,
}

impl FetchFailure {
    pub(crate) fn from_error(error: &(dyn std::error::Error + 'static), at: Timestamp) -> Self {
        Self {
            kind: classify(error),
            message: crate::logging::error_chain(error),
            at,
        }
    }
}

/// Classifies a fetch error by the first client error in its source chain.
fn classify(error: &(dyn std::error::Error + 'static)) -> FailureKind {
    let mut cause = Some(error);
    while let Some(current) = cause {
        if let Some(hoyolab) = current.downcast_ref::<storekeeper_client_hoyolab::Error>() {
            return hoyolab.failure_kind();
        }
        if let Some(kuro) = current.downcast_ref::<storekeeper_client_kuro::Error>() {
            return kuro.failure_kind();
        }
        cause = current.source();
    }
    FailureKind::Unexpected
}

#[cfg(test)]
mod tests {
    use super::*;
    use storekeeper_client_core::ClientError;

    type BoxError = Box<dyn std::error::Error + Send + Sync>;

    fn kind_of(error: &BoxError) -> FailureKind {
        FetchFailure::from_error(error.as_ref(), Timestamp::UNIX_EPOCH).kind
    }

    #[test]
    fn a_rejected_hoyolab_cookie_is_classified_through_the_box() {
        let error: BoxError = Box::new(storekeeper_client_hoyolab::Error::Client(
            ClientError::api_error(-100, "Cookies are not valid."),
        ));
        assert_eq!(kind_of(&error), FailureKind::CredentialsRejected);
    }

    #[test]
    fn a_kuro_retry_request_is_temporary() {
        let error: BoxError = Box::new(storekeeper_client_kuro::Error::RetryRequested);
        assert_eq!(kind_of(&error), FailureKind::Temporary);
    }

    #[test]
    fn an_error_from_no_client_is_unexpected() {
        let error: BoxError = Box::new(std::io::Error::other("serialization failed"));
        assert_eq!(kind_of(&error), FailureKind::Unexpected);
    }

    #[test]
    fn the_message_records_the_error_text() {
        let error: BoxError = Box::new(storekeeper_client_kuro::Error::RetryRequested);
        let failure = FetchFailure::from_error(error.as_ref(), Timestamp::UNIX_EPOCH);
        assert_eq!(failure.message, "Server requested retry (code 1005)");
    }

    #[test]
    fn a_status_serializes_with_camel_case_keys_and_omits_absent_fields() {
        let status = GameFetchStatus {
            last_success: Some(Timestamp::UNIX_EPOCH),
            last_error: None,
        };
        assert_eq!(
            serde_json::to_value(&status).expect("serialize"),
            serde_json::json!({ "lastSuccess": "1970-01-01T00:00:00Z" })
        );
    }

    #[test]
    fn a_failure_serializes_its_kind_in_screaming_snake_case() {
        let failure = FetchFailure {
            kind: FailureKind::CredentialsRejected,
            message: "rejected".to_string(),
            at: Timestamp::UNIX_EPOCH,
        };
        assert_eq!(
            serde_json::to_value(&failure).expect("serialize"),
            serde_json::json!({
                "kind": "CREDENTIALS_REJECTED",
                "message": "rejected",
                "at": "1970-01-01T00:00:00Z",
            })
        );
    }
}
