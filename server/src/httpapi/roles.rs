//! The lowest role of each operation, and the check before the operation runs.

use axum::Router;
use axum::extract::rejection::RawPathParamsRejection;
use axum::extract::{MatchedPath, RawPathParams, Request};
use axum::http::Method;
use axum::middleware::{self, Next};
use axum::response::Response;
use uuid::Uuid;

use super::Error;
use crate::access::actor::{Actor, ProjectRole};
use crate::access::{Access, Session};

pub enum LowestRole {
    /// Each signed-in person may call the operation.
    None,
    /// At least this role in the Project of the address. Everybody else gets the answer for a Project that does not exist.
    InProject(ProjectRole),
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

const VIEWER: LowestRole = LowestRole::InProject(ProjectRole::Viewer);
const MAINTAINER: LowestRole = LowestRole::InProject(ProjectRole::Maintainer);

/// For an operation of one Project that only an Admin may do. Its refusal is the answer for a Project that does not exist.
const ADMIN_OF_THE_PROJECT: LowestRole = LowestRole::Admin {
    below: Error::NotFound,
};

/// Each operation of `api/openapi.yaml` with the same role. A test compares the two.
/// NOTE: an operation without a row here is closed to everybody.
pub static RULES: [Rule; 22] = [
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
    // Its answer has only the visible Projects.
    rule(Method::GET, "/api/v1/projects", LowestRole::None),
    rule(Method::POST, "/api/v1/projects", ADMIN),
    rule(Method::GET, "/api/v1/projects/{project_id}", VIEWER),
    rule(
        Method::PUT,
        "/api/v1/projects/{project_id}/limits",
        MAINTAINER,
    ),
    rule(
        Method::POST,
        "/api/v1/projects/{project_id}/tests",
        MAINTAINER,
    ),
    rule(Method::GET, "/api/v1/projects/{project_id}/people", VIEWER),
    rule(
        Method::PATCH,
        "/api/v1/projects/{project_id}/people/{person_id}",
        ADMIN_OF_THE_PROJECT,
    ),
];

/// Lets a request pass only when `rules` permits it to the person of the session, and adds this person as the `Actor`.
pub fn check_roles(v1: Router<Access>, rules: &'static [Rule]) -> Router<Access> {
    let check = async move |ids: Result<RawPathParams, RawPathParamsRejection>,
                            mut request: Request,
                            next: Next| {
        let actor = check_role(rules, project_of(ids), &request)?;
        request.extensions_mut().insert(actor);
        Ok::<Response, Error>(next.run(request).await)
    };
    v1.route_layer(middleware::from_fn(check))
}

/// The Project of the address. An ID that is no UUID is the ID of no Project.
fn project_of(ids: Result<RawPathParams, RawPathParamsRejection>) -> Option<Uuid> {
    let ids = ids.ok()?;
    let (_, id) = ids.iter().find(|(name, _)| *name == "project_id")?;
    Uuid::parse_str(id).ok()
}

fn check_role(rules: &[Rule], project: Option<Uuid>, request: &Request) -> Result<Actor, Error> {
    // The router answers HEAD with the operation of GET.
    let method = match request.method() {
        &Method::HEAD => &Method::GET,
        method => method,
    };
    let path = request.extensions().get::<MatchedPath>();
    let path = path.map(MatchedPath::as_str).ok_or(Error::NotFound)?;
    let session = request.extensions().get::<Session>();
    let actor = session.ok_or(Error::NotFound)?.actor();
    let rule = rules
        .iter()
        .find(|rule| rule.method == *method && rule.path == path);
    match rule.ok_or(Error::NotFound)?.lowest_role {
        LowestRole::Admin { below } if !actor.is_admin => Err(below),
        LowestRole::InProject(lowest)
            if !project.is_some_and(|project| actor.has_role(project, lowest)) =>
        {
            Err(Error::NotFound)
        }
        LowestRole::None | LowestRole::InProject(_) | LowestRole::Admin { .. } => Ok(actor),
    }
}
