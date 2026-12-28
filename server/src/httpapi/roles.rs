//! The lowest role of each operation, and the check before the operation runs.

use axum::Router;
use axum::extract::{MatchedPath, Request};
use axum::http::Method;
use axum::middleware::{self, Next};
use axum::response::Response;

use super::Error;
use crate::access::audit::Actor;
use crate::access::{Access, Session};

pub enum LowestRole {
    /// Each signed-in person may call the operation.
    None,
    /// `below` is the answer to everybody else.
    Admin { below: Error },
}

pub struct Rule {
    pub method: Method,
    /// The whole template of the address, as `api/openapi.yaml` has it.
    pub path: &'static str,
    pub lowest_role: LowestRole,
}

const fn rule(method: Method, path: &'static str, lowest_role: LowestRole) -> Rule {
    Rule {
        method,
        path,
        lowest_role,
    }
}

const ADMIN: LowestRole = LowestRole::Admin {
    below: Error::Forbidden,
};

/// For an operation of one Project. Its refusal is the answer for a Project that does not exist.
const ADMIN_OF_THE_PROJECT: LowestRole = LowestRole::Admin {
    below: Error::NotFound,
};

/// Each operation of `api/openapi.yaml` with the same role. A test compares the two.
/// NOTE: an operation without a row here is closed to everybody.
pub static RULES: [Rule; 20] = [
    rule(Method::GET, "/api/v1/people", ADMIN),
    rule(Method::PATCH, "/api/v1/people/{person_id}", ADMIN),
    rule(Method::GET, "/api/v1/people/me", LowestRole::None),
    rule(Method::DELETE, "/api/v1/sessions/current", LowestRole::None),
    rule(Method::GET, "/api/v1/sign-in-settings", ADMIN),
    rule(Method::GET, "/api/v1/audit-entries", ADMIN),
    rule(Method::GET, "/api/v1/audit-entries/export", ADMIN),
    rule(Method::GET, "/api/v1/model-settings", ADMIN),
    rule(Method::PUT, "/api/v1/model-settings", ADMIN),
    rule(Method::POST, "/api/v1/model-tests", ADMIN),
    rule(Method::GET, "/api/v1/github-settings", ADMIN),
    rule(Method::POST, "/api/v1/github-registrations", ADMIN),
    rule(
        Method::GET,
        "/api/v1/github-registrations/{registration_id}/form",
        ADMIN,
    ),
    rule(Method::POST, "/api/v1/github-apps", ADMIN),
    rule(Method::POST, "/api/v1/github-tests", ADMIN),
    rule(Method::GET, "/api/v1/projects", ADMIN),
    rule(Method::POST, "/api/v1/projects", ADMIN),
    rule(
        Method::GET,
        "/api/v1/projects/{project_id}",
        ADMIN_OF_THE_PROJECT,
    ),
    rule(
        Method::PUT,
        "/api/v1/projects/{project_id}/limits",
        ADMIN_OF_THE_PROJECT,
    ),
    rule(
        Method::POST,
        "/api/v1/projects/{project_id}/tests",
        ADMIN_OF_THE_PROJECT,
    ),
];

/// Lets a request pass only when `rules` permits it to the person of the session, and adds this person as the `Actor`.
pub fn check_roles(v1: Router<Access>, rules: &'static [Rule]) -> Router<Access> {
    let check = async move |mut request: Request, next: Next| {
        let actor = check_role(rules, &request)?;
        request.extensions_mut().insert(actor);
        Ok::<Response, Error>(next.run(request).await)
    };
    v1.route_layer(middleware::from_fn(check))
}

fn check_role(rules: &[Rule], request: &Request) -> Result<Actor, Error> {
    // The router answers HEAD with the operation of GET.
    let method = match request.method() {
        &Method::HEAD => &Method::GET,
        method => method,
    };
    let path = request.extensions().get::<MatchedPath>();
    let path = path.map(MatchedPath::as_str).ok_or(Error::NotFound)?;
    let session = request.extensions().get::<Session>();
    let session = session.ok_or(Error::NotFound)?;
    let rule = rules
        .iter()
        .find(|rule| rule.method == *method && rule.path == path);
    match rule.ok_or(Error::NotFound)?.lowest_role {
        LowestRole::Admin { below } if !session.is_admin() => Err(below),
        LowestRole::Admin { .. } | LowestRole::None => Ok(session.actor()),
    }
}
