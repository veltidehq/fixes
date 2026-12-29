//! Reads `api/openapi.yaml`: each operation, the role and the audit actions that it declares, and the refusals that it names.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// The contract of this repository.
pub const FILE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../api/openapi.yaml"));

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];
const RESPONSES: &str = "#/components/responses/";

#[derive(Debug)]
pub struct Operation {
    /// In capital letters, as a request has it.
    pub method: String,
    /// The template of the address, for example `/api/v1/people/{person_id}`.
    pub path: String,
    /// `none`, `viewer`, `maintainer` or `admin`.
    pub lowest_role: String,
    /// The answer to a person below the lowest role. `None`: each signed-in person may call it.
    pub below: Option<(u16, &'static str)>,
    /// The audit actions that the operation writes. Empty for a GET, and for `x-audit: none`.
    pub audit: Vec<String>,
    /// The description of each answer, which names its codes between backticks.
    answers: BTreeMap<u16, String>,
}

impl Operation {
    /// Says whether the contract names this code for this status of the operation.
    pub fn declares(&self, status: u16, code: &str) -> bool {
        let names_it = |text: &String| text.contains(&format!("`{code}`"));
        self.answers.get(&status).is_some_and(names_it)
    }
}

/// Each operation of a contract. Refuses a contract in which one operation declares less than the server needs.
pub fn read(contract: &str) -> Result<Vec<Operation>, String> {
    let contract: Value = serde_yaml::from_str(contract)
        .map_err(|error| format!("the contract is not YAML: {error}"))?;
    let paths = contract["paths"]
        .as_object()
        .ok_or("the contract has no paths")?;
    let actions = audit_actions_of(&contract);
    let mut operations = Vec::new();
    for (path, item) in paths {
        let item = item.as_object().ok_or(format!("{path} is not a map"))?;
        let methods = item
            .iter()
            .filter(|(key, _)| METHODS.contains(&key.as_str()));
        for (method, operation) in methods {
            let method = method.to_ascii_uppercase();
            let in_operation = |problem| format!("{method} {path}: {problem}");
            // NOTE: first, because a test expects exactly "no x-access" for an operation that declares nothing.
            let access = access(path, &operation["x-access"]).map_err(in_operation)?;
            let (lowest_role, below) = access;
            operations.push(Operation {
                lowest_role,
                below,
                audit: audit(&method, &operation["x-audit"], &actions).map_err(in_operation)?,
                answers: answers(&contract, operation).map_err(in_operation)?,
                path: path.clone(),
                method,
            });
        }
    }
    if operations.is_empty() {
        return Err("the contract has no operations".to_owned());
    }
    Ok(operations)
}

/// The lowest role, and the answer to a person below it.
type Access = (String, Option<(u16, &'static str)>);

/// Only the values that the server can enforce pass. A later story adds a value here and in the server together.
fn access(path: &str, declared: &Value) -> Result<Access, String> {
    let declared = declared.as_object().ok_or("no x-access")?;
    let known = ["lowest_role", "project_scope", "below"];
    if let Some(unknown) = declared.keys().find(|key| !known.contains(&key.as_str())) {
        return Err(format!("x-access has the unknown field {unknown}"));
    }
    let project_scope = word(declared, "project_scope")?.ok_or("x-access has no project_scope")?;
    let own_scope = if path.contains("{project_id}") {
        "project"
    } else {
        "none"
    };
    if project_scope != own_scope {
        return Err(format!(
            "the server cannot enforce project_scope {project_scope} at this address"
        ));
    }
    let lowest_role = word(declared, "lowest_role")?.ok_or("x-access has no lowest_role")?;
    let is_of_a_project = project_scope == "project";
    let below = match (lowest_role, word(declared, "below")?) {
        ("none", None) => Ok(None),
        ("none", Some(_)) => Err("x-access has below, but no role to be below".to_owned()),
        ("admin", Some("forbidden")) => Ok(Some((403, "forbidden"))),
        ("admin", Some("not_found")) => Ok(Some((404, "not_found"))),
        ("admin", Some(other)) => Err(format!("the server cannot enforce below {other}")),
        ("admin", None) => Err("x-access has no below".to_owned()),
        // A role in a Project needs a Project, and its refusal never says that the Project exists.
        ("viewer" | "maintainer", Some("not_found")) if is_of_a_project => {
            Ok(Some((404, "not_found")))
        }
        (other, _) => Err(format!(
            "the server cannot enforce lowest_role {other} with this scope and answer"
        )),
    };
    Ok((lowest_role.to_owned(), below?))
}

/// Each audit action that the contract knows: the values of the schema `AuditAction`.
pub fn audit_actions(contract: &str) -> Result<Vec<String>, String> {
    let contract: Value = serde_yaml::from_str(contract)
        .map_err(|error| format!("the contract is not YAML: {error}"))?;
    Ok(audit_actions_of(&contract))
}

fn audit_actions_of(contract: &Value) -> Vec<String> {
    let actions = contract["components"]["schemas"]["AuditAction"]["enum"].as_array();
    let actions = actions.into_iter().flatten().filter_map(Value::as_str);
    actions.map(str::to_owned).collect()
}

/// An operation that is not a GET says which entries it writes, so that nobody forgets the audit record.
fn audit(method: &str, declared: &Value, known: &[String]) -> Result<Vec<String>, String> {
    if method == "GET" {
        let is_absent = declared.is_null();
        return is_absent
            .then(Vec::new)
            .ok_or("a GET changes nothing, so it has no x-audit".to_owned());
    }
    if declared.is_null() {
        return Err("no x-audit".to_owned());
    }
    if declared == "none" {
        return Ok(Vec::new());
    }
    let declared = declared
        .as_array()
        .ok_or("x-audit is not a list of actions and not `none`")?;
    if declared.is_empty() {
        return Err("x-audit is empty: write `none`".to_owned());
    }
    let mut actions = Vec::new();
    for action in declared {
        let action = action
            .as_str()
            .ok_or("x-audit has an action that is not a word")?;
        if !known.iter().any(|known| known == action) {
            return Err(format!(
                "AuditAction does not have the action {action} of x-audit"
            ));
        }
        if actions.iter().any(|earlier| earlier == action) {
            return Err(format!("x-audit has {action} two times"));
        }
        actions.push(action.to_owned());
    }
    Ok(actions)
}

fn word<'a>(declared: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>, String> {
    let Some(value) = declared.get(name) else {
        return Ok(None);
    };
    let word = value.as_str().ok_or(format!("{name} is not a word"))?;
    Ok(Some(word))
}

fn answers(contract: &Value, operation: &Value) -> Result<BTreeMap<u16, String>, String> {
    let responses = operation["responses"].as_object().ok_or("no responses")?;
    let mut answers = BTreeMap::new();
    for (status, response) in responses {
        let shared = response["$ref"].as_str().map(|address| {
            let name = address.strip_prefix(RESPONSES).unwrap_or_default();
            &contract["components"]["responses"][name]
        });
        let description = shared.unwrap_or(response)["description"].as_str();
        let description = description.ok_or(format!("the answer {status} has no description"))?;
        let status = status
            .parse()
            .map_err(|_| format!("{status} is no status"))?;
        answers.insert(status, description.to_owned());
    }
    Ok(answers)
}
