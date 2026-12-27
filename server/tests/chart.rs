//! Renders the Helm chart of `deploy/helm` with `helm template` and reads the result. It needs no cluster.

#[path = "chart/credentials.rs"]
mod credentials;
#[path = "chart/installs.rs"]
mod installs;
#[path = "chart/pod.rs"]
mod pod;
#[path = "chart/values.rs"]
mod values;

use std::collections::BTreeMap;
use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Deserialize;
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const CHART: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../deploy/helm");
const RELEASE: &str = "fixes";
const IMAGE: &str = "registry.example/fixes:1.7.0";
/// The label that the documentation uses to find the objects of one release.
const INSTANCE: &str = "app.kubernetes.io/instance";
const MAIN_PORT: u64 = 8080;
const METRICS_PORT: u64 = 9464;

/// The values that each install needs. Each Secret has a name of its own, so a test can follow it.
fn needed_values() -> Value {
    json!({
        "image": IMAGE,
        "database": {
            "owner": { "secret": "owner-secret", "key": "owner-url" },
            "server": { "secret": "server-secret", "key": "server-url" },
        },
        "encryptionKey": { "secret": "key-secret", "key": "Encryption-Key" },
    })
}

/// Each value that the chart knows.
fn all_values() -> TestResult<Value> {
    let mut values = needed_values();
    for (name, value) in [
        ("url", json!("https://fixes.example")),
        ("signIn.issuer", json!("https://accounts.example/Company/")),
        // Only digits, which YAML without quotes makes a number.
        ("signIn.clientId", json!("1234567890")),
        ("signIn.firstAdmin", json!("Ada@example.com")),
        (
            "signIn.clientSecret",
            json!({ "secret": "client-secret", "key": "client-secret-key" }),
        ),
        ("certificateAuthorities", json!("company-authorities")),
        ("httpsProxy", json!("http://proxy.example:3128")),
        ("noProxy", json!("postgres.example,.svc")),
        ("imagePullSecrets", json!([{ "name": "registry-sign-in" }])),
        (
            "resources",
            json!({ "requests": { "cpu": "250m", "memory": "64Mi" }, "limits": { "memory": "2Gi" } }),
        ),
    ] {
        values = with(values, name, value)?;
    }
    Ok(values)
}

/// `name` has the form of `helm --set`, for example `database.owner.key`.
fn with(mut values: Value, name: &str, value: Value) -> TestResult<Value> {
    let mut place = &mut values;
    for part in name.split('.') {
        let object = place.as_object_mut().ok_or("a part is not an object")?;
        place = object.entry(part).or_insert(json!({}));
    }
    *place = value;
    Ok(values)
}

fn without(mut values: Value, name: &str) -> TestResult<Value> {
    let (parents, last) = name.rsplit_once('.').unwrap_or(("", name));
    let mut place = &mut values;
    for part in parents.split('.').filter(|part| !part.is_empty()) {
        place = place.get_mut(part).ok_or("the test has no such value")?;
    }
    let removed = place.as_object_mut().and_then(|object| object.remove(last));
    removed.ok_or_else(|| format!("the test has no value {name}"))?;
    Ok(values)
}

struct Answer {
    is_success: bool,
    output: String,
    errors: String,
}

/// Runs `helm <arguments>` with `values` as the values file of an Admin, plus one `--set` for each of `sets`.
fn helm(arguments: &[&str], values: &Value, sets: &[&str]) -> TestResult<Answer> {
    if !Path::new(CHART).join("Chart.yaml").is_file() {
        return Err(
            "deploy/helm has no Chart.yaml: the Helm chart of Story 1.7 is not there".into(),
        );
    }
    let mut helm = Command::new("helm")
        .args(arguments)
        .args(["--values", "-"])
        .args(sets.iter().flat_map(|set| ["--set", set]))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run helm, which `mise install` gives: {error}"))?;
    let mut input = helm.stdin.take().ok_or("helm has no input")?;
    input.write_all(values.to_string().as_bytes())?;
    drop(input);
    let output = helm.wait_with_output()?;
    Ok(Answer {
        is_success: output.status.success(),
        output: String::from_utf8_lossy(&output.stdout).into_owned(),
        errors: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// The objects that `helm template` gives for an install with the name `release`.
fn render_as(release: &str, values: &Value, more: &[&str]) -> TestResult<Rendered> {
    let arguments = [&["template", release, CHART], more].concat();
    let answer = helm(&arguments, values, &[])?;
    if !answer.is_success {
        return Err(format!("helm refuses values that are good:\n{}", answer.errors).into());
    }
    let mut objects = Vec::new();
    for document in serde_yaml::Deserializer::from_str(&answer.output) {
        let object = Value::deserialize(document)?;
        if !object.is_null() {
            objects.push(object);
        }
    }
    Ok(Rendered { objects })
}

fn render(values: &Value) -> TestResult<Rendered> {
    render_as(RELEASE, values, &[])
}

/// The message of Helm when it refuses the values. A `set` is `name=value`, as an Admin types it after `--set`.
fn refusal(values: &Value, sets: &[&str]) -> TestResult<String> {
    let answer = helm(&["template", RELEASE, CHART], values, sets)?;
    if answer.is_success {
        return Err(format!("helm accepts {sets:?} with the values {values}").into());
    }
    Ok(answer.errors)
}

/// The message has each part of the name, in any wording, because the text belongs to Helm.
fn assert_names(message: &str, name: &str) {
    // This one has the words of the template, so it can have the name by chance.
    let is_a_crash = message.contains("nil pointer evaluating");
    assert!(!is_a_crash, "no check refuses {name}: {message}");
    for part in name.split('.') {
        assert!(message.contains(part), "no {part} of {name} in: {message}");
    }
}

struct Rendered {
    objects: Vec<Value>,
}

impl Rendered {
    fn kinds(&self) -> Vec<&str> {
        let kinds = self.objects.iter().map(|object| &object["kind"]);
        kinds.map(|kind| kind.as_str().unwrap_or("none")).collect()
    }

    fn only(&self, kind: &str) -> TestResult<&Value> {
        let mut found = self.objects.iter().filter(|object| object["kind"] == kind);
        match (found.next(), found.next()) {
            (Some(object), None) => Ok(object),
            _ => Err(format!("not exactly one {kind} in {:?}", self.kinds()).into()),
        }
    }

    fn deployment(&self) -> TestResult<&Value> {
        self.only("Deployment")
    }

    fn pod(&self) -> TestResult<&Value> {
        Ok(&self.deployment()?["spec"]["template"]["spec"])
    }

    /// The one container of `list`, which is `initContainers` or `containers`, with its expected name.
    fn container(&self, list: &str, name: &str) -> TestResult<&Value> {
        let containers = self.pod()?[list].as_array();
        let containers = containers.ok_or_else(|| format!("the pod has no {list}"))?;
        assert_eq!(containers.len(), 1, "{list}: {containers:?}");
        assert_eq!(containers[0]["name"], name, "{list}");
        Ok(&containers[0])
    }

    fn migrate(&self) -> TestResult<&Value> {
        self.container("initContainers", "migrate")
    }

    fn server(&self) -> TestResult<&Value> {
        self.container("containers", "server")
    }

    fn both(&self) -> TestResult<[&Value; 2]> {
        Ok([self.migrate()?, self.server()?])
    }
}

/// The settings of a container by name. A name that is there two times could replace a Secret with a text.
fn settings(container: &Value) -> TestResult<BTreeMap<&str, &Value>> {
    let mut settings = BTreeMap::new();
    for setting in container["env"]
        .as_array()
        .ok_or("a container without env")?
    {
        let name = setting["name"].as_str().ok_or("a setting without a name")?;
        if settings.insert(name, setting).is_some() {
            return Err(format!("{name} is there two times").into());
        }
    }
    Ok(settings)
}

fn setting<'a>(container: &'a Value, name: &str) -> TestResult<&'a Value> {
    let found = settings(container)?.get(name).copied();
    found.ok_or_else(|| format!("{} has no {name}", container["name"]).into())
}
