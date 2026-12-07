//! Classification of failed game API requests.

use serde::Deserialize;
use serde::Serialize;

/// What the user can do about a failed game API request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FailureKind {
    /// The provider rejected the configured credentials, so the user must
    /// update them.
    CredentialsRejected,
    /// A network error, rate limit, or server error that a later request can
    /// clear without any change.
    Temporary,
    /// Any other failure, such as a response the client cannot parse.
    Unexpected,
}
