//! Why GitHub gave Fixes no App, no pass or no token.

use serde::Serialize;

/// Why GitHub gave no App or no pass. The results in `api/openapi.yaml` have the same names, and a test compares them.
/// `projects` also saves the name in PostgreSQL.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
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
    /// Not for a new App.
    TokenTooWide,
    /// Only for one repository: GitHub suspended the App for its owner.
    AppSuspended,
    /// Only for one repository: no installation of the App has it.
    RepositoryNotReached,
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
