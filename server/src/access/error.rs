//! Why this module refuses or fails, and the answer of the API for each reason.

use std::fmt;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::audit::limits::Failure;

#[derive(Debug)]
pub enum Error {
    /// A setting that is missing or not usable. It never has the value.
    Setting {
        name: &'static str,
        problem: &'static str,
    },
    /// The HTTP client for the provider did not start, for example without any trusted certificate.
    Client,
    NotSetUp,
    SignedOut,
    /// The role is gone since the check before the operation.
    Forbidden,
    InvalidRequest,
    /// The file would not have all entries that match.
    TooManyEntries,
    NotFound,
    /// There is no such Project, or the person lost the role that shows it.
    ProjectNotFound,
    /// Afterwards no Admin could sign in.
    LastAdmin,
    /// Only a person with a role in the Project can be an Approver.
    RoleNeeded,
    /// Nobody is named, so a Maintainer approves by the role.
    ApproverByRole,
    Database(String),
    Random,
    /// The other failures of a sign-in, with a fixed word for the log.
    Expired(&'static str),
    Cancelled,
    Provider(&'static str),
    Refused(&'static str),
}

impl Error {
    /// The reason that the failure page explains, and the cause for the log.
    pub(super) fn sign_in_failure(&self) -> (&'static str, &str) {
        match self {
            Self::Expired(cause) => ("expired", cause),
            Self::Cancelled => ("cancelled", "access_denied"),
            Self::Provider(cause) => ("provider", cause),
            Self::Refused(cause) => ("refused", cause),
            Self::Database(cause) => ("server", cause),
            Self::Random => ("server", "no_random_numbers"),
            Self::Setting { .. }
            | Self::Client
            | Self::NotSetUp
            | Self::SignedOut
            | Self::Forbidden
            | Self::InvalidRequest
            | Self::TooManyEntries
            | Self::NotFound
            | Self::ProjectNotFound
            | Self::LastAdmin
            | Self::RoleNeeded
            | Self::ApproverByRole => ("server", "unexpected"),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting { name, problem } => write!(formatter, "{name} {problem}"),
            Self::Client => formatter.write_str("the HTTP client for the identity provider failed"),
            Self::NotSetUp => formatter.write_str("sign-in is not set up"),
            Self::SignedOut => formatter.write_str("no valid session"),
            Self::Forbidden => formatter.write_str("the role does not permit this"),
            Self::InvalidRequest => formatter.write_str("the request is not readable"),
            Self::TooManyEntries => formatter.write_str("too many entries for one file"),
            Self::NotFound => formatter.write_str("no such person"),
            Self::LastAdmin => formatter.write_str("no other Admin can sign in"),
            Self::ProjectNotFound => formatter.write_str("no such Project"),
            Self::RoleNeeded => formatter.write_str("the person has no role in the Project"),
            Self::ApproverByRole => formatter.write_str("the person approves by the role"),
            other => {
                let (reason, cause) = other.sign_in_failure();
                write!(formatter, "{reason}: {cause}")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::Database(failure.0)
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Failure::from(error).into()
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        let (status, code, message) = match self {
            Self::NotSetUp => (
                unavailable,
                "sign_in_not_set_up",
                "Sign-in is not set up in this installation.",
            ),
            Self::SignedOut => (
                StatusCode::UNAUTHORIZED,
                "signed_out",
                "Sign in to use Fixes.",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "Your role does not permit this.",
            ),
            Self::InvalidRequest => (
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Fixes cannot read this request.",
            ),
            Self::TooManyEntries => (
                StatusCode::BAD_REQUEST,
                "too_many_entries",
                "More than 50,000 entries match.",
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "This person does not exist.",
            ),
            Self::LastAdmin => (
                StatusCode::CONFLICT,
                "last_admin",
                "Fixes needs one Admin who can sign in.",
            ),
            // NOTE: the words of `httpapi`, so that nobody without access learns that a Project exists.
            Self::ProjectNotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "This address does not exist.",
            ),
            Self::RoleNeeded => (
                StatusCode::CONFLICT,
                "role_needed",
                "Only a person with a role in this Project can be an Approver.",
            ),
            Self::ApproverByRole => (
                StatusCode::CONFLICT,
                "approver_by_role",
                "While nobody is named, each Maintainer is an Approver.",
            ),
            // No catch-all here, so that a new error cannot answer as a database that is away.
            error @ (Self::Database(_)
            | Self::Random
            | Self::Setting { .. }
            | Self::Client
            | Self::Expired(_)
            | Self::Cancelled
            | Self::Provider(_)
            | Self::Refused(_)) => {
                tracing::warn!(cause = %error, "a request to the API failed");
                (unavailable, "not_ready", "The database does not answer.")
            }
        };
        let body = json!({"error": {"code": code, "message": message, "details": {}}});
        (status, Json(body)).into_response()
    }
}
