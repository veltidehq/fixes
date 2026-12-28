//! Why GitHub gave Fixes no App, no pass or no token.

use serde::Serialize;

/// Why GitHub gave no App or no pass. `GithubAppResult` and `GithubTest` in `api/openapi.yaml` have the same names,
/// and a test compares them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NoAnswerInTime,
    CertificateOrTls,
    NoConnection,
    Redirect,
    KeyRefused,
    NotFound,
    TooManyRequests,
    RequestRefused,
    GithubFailed,
    AnswerNotReadable,
    PermissionsMissing,
    /// Only for a new App.
    NotSaved,
    /// Only for a test.
    TokenTooWide,
}

/// A failure without any text of GitHub, because it can repeat a credential.
#[derive(Debug, PartialEq)]
pub struct Stopped {
    pub reason: Reason,
    /// `None` without a complete answer.
    pub status: Option<u16>,
}

impl Stopped {
    pub fn by(reason: Reason, status: Option<u16>) -> Self {
        Self { reason, status }
    }
}
