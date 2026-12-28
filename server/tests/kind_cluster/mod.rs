//! A Kubernetes cluster of `kind` with the image of Fixes, and a PostgreSQL outside it. Everything goes away with the test.

use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use sqlx::{Connection, PgConnection};
use tokio::time::sleep;
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
/// NOTE: from the release notes of kind 0.33.0; change it together with the version of `kind` in `mise.toml`.
const NODE_IMAGE: &str =
    "kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5";
const NAMESPACE: &str = "default";
const RELEASE: &str = "fixes";
const CHART: &str = "deploy/helm";
const START_LIMIT: Duration = Duration::from_secs(120);
/// Kubernetes adds a ready pod to its Service a moment after `helm --wait` ends.
const SERVICE_LIMIT: Duration = Duration::from_secs(20);

/// Runs a program in the root of the repository. `input` is its standard input.
fn run(program: &str, arguments: &[&str], input: &str) -> TestResult<String> {
    let mut child = Command::new(program)
        .args(arguments)
        .current_dir(REPOSITORY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    let mut stdin = child.stdin.take().ok_or("no input")?;
    stdin.write_all(input.as_bytes())?;
    drop(stdin);
    let output = child.wait_with_output()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        // Not each argument, because one can be the address of a database with its password.
        let first = arguments.first().copied().unwrap_or_default();
        return Err(format!("{program} {first} failed:\n{text}{errors}").into());
    }
    Ok(text)
}

/// The PostgreSQL image of the installation, so that both kinds of install are tested with one version.
fn database_image() -> TestResult<String> {
    let compose = std::fs::read_to_string(format!("{REPOSITORY}/deploy/compose.yaml"))?;
    let mut images = compose
        .lines()
        .filter_map(|line| line.trim().strip_prefix("image: "));
    let image = images.find(|image| image.starts_with("postgres:"));
    Ok(image
        .ok_or("deploy/compose.yaml names no PostgreSQL image")?
        .to_owned())
}

pub struct Cluster {
    /// The name of the cluster, and the start of each other name, so that two runs share nothing.
    name: String,
    /// NOTE: each command names this file, because the current context of a workstation can be a real system.
    kubeconfig: PathBuf,
    pub image: String,
    /// The password of each user of the database, also of the superuser.
    pub password: String,
}

impl Cluster {
    pub fn start() -> TestResult<Self> {
        let name = format!("fixes-helm-{}", std::process::id());
        let cluster = Self {
            kubeconfig: PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.yaml")),
            image: format!("fixes-of-the-test:{name}"),
            password: Uuid::now_v7().to_string(),
            name,
        };
        run(
            "docker",
            &[
                "build",
                "--file",
                "deploy/Dockerfile",
                "--tag",
                &cluster.image,
                ".",
            ],
            "",
        )?;
        cluster.kind(&["create", "cluster", "--image", NODE_IMAGE, "--wait", "3m"])?;
        run(
            "kind",
            &[
                "load",
                "docker-image",
                &cluster.image,
                "--name",
                &cluster.name,
            ],
            "",
        )?;
        let database = format!("{}-db", cluster.name);
        // The network of the nodes, which a pod can reach. The test itself uses the published port.
        let place = ["--network", "kind", "--publish", "127.0.0.1::5432"];
        let named = ["run", "--detach", "--name", &database];
        let image = database_image()?;
        let setting = format!("POSTGRES_PASSWORD={}", cluster.password);
        let what = ["--env", &setting, &image];
        run("docker", &[&named[..], &place, &what].concat(), "")?;
        Ok(cluster)
    }

    fn kind(&self, arguments: &[&str]) -> TestResult<String> {
        let file = self.kubeconfig.to_string_lossy();
        let of_this_cluster = ["--name", &self.name, "--kubeconfig", &file];
        run("kind", &[arguments, &of_this_cluster].concat(), "")
    }

    pub fn kubectl(&self, arguments: &[&str]) -> TestResult<String> {
        let file = self.kubeconfig.to_string_lossy();
        let of_this_cluster = ["--kubeconfig", &file, "--namespace", NAMESPACE];
        run("kubectl", &[&of_this_cluster, arguments].concat(), "")
    }

    /// `helm install` or `helm upgrade` as the documentation writes it.
    pub fn helm(&self, command: &str, values: &Value, timeout: &str) -> TestResult<String> {
        let file = self.kubeconfig.to_string_lossy();
        let of_this_cluster = ["--kubeconfig", &file, "--namespace", NAMESPACE];
        let install = [command, RELEASE, CHART, "--values", "-"];
        let wait = ["--wait", "--timeout", timeout];
        let arguments = [&install[..], &wait, &of_this_cluster].concat();
        run("helm", &arguments, &values.to_string())
    }

    pub fn secret(&self, name: &str, key: &str, value: &str) -> TestResult {
        let literal = format!("--from-literal={key}={value}");
        self.kubectl(&["create", "secret", "generic", name, &literal])?;
        Ok(())
    }

    /// What Kubernetes gets from a port of the Service. An answer other than 2xx is an error after `SERVICE_LIMIT`.
    pub async fn get(&self, port: &str, path: &str) -> TestResult<String> {
        let service = format!("/api/v1/namespaces/{NAMESPACE}/services/{RELEASE}:{port}");
        let address = format!("{service}/proxy{path}");
        let begin = Instant::now();
        loop {
            match self.kubectl(&["get", "--raw", &address]) {
                Err(_) if begin.elapsed() < SERVICE_LIMIT => {
                    sleep(Duration::from_millis(500)).await;
                }
                answer => return answer,
            }
        }
    }

    /// The one pod of the release. Two pods would be two versions at the same time.
    pub fn pod(&self) -> TestResult<Value> {
        let selector = format!("app.kubernetes.io/instance={RELEASE}");
        let pods = self.kubectl(&["get", "pods", "--selector", &selector, "--output", "json"])?;
        let pods: Value = serde_json::from_str(&pods)?;
        let pods = pods["items"].as_array().ok_or("no list of pods")?;
        assert_eq!(pods.len(), 1, "{pods:?}");
        Ok(pods[0].clone())
    }

    fn database(&self) -> String {
        format!("{}-db", self.name)
    }

    /// The address at which a pod reaches the database `name`.
    pub fn address_for_a_pod(&self, user: &str, name: &str) -> TestResult<String> {
        let format = "{{.NetworkSettings.Networks.kind.IPAddress}}";
        let host = run(
            "docker",
            &["inspect", "--format", format, &self.database()],
            "",
        )?;
        let host = host.trim();
        assert!(!host.is_empty(), "the database has no address");
        let password = &self.password;
        Ok(format!("postgres://{user}:{password}@{host}:5432/{name}"))
    }

    /// Connects from the test to the database `name`, and waits for the start of PostgreSQL.
    pub async fn connect(&self, user: &str, name: &str) -> TestResult<PgConnection> {
        let address = run("docker", &["port", &self.database(), "5432/tcp"], "")?;
        let address = address.lines().next().ok_or("the database has no port")?;
        let password = &self.password;
        let url = format!("postgres://{user}:{password}@{address}/{name}");
        let begin = Instant::now();
        loop {
            match PgConnection::connect(&url).await {
                Ok(connection) => return Ok(connection),
                Err(error) if begin.elapsed() > START_LIMIT => return Err(error.into()),
                Err(_) => sleep(Duration::from_millis(200)).await,
            }
        }
    }

    /// Runs a program of PostgreSQL in the container of the database.
    pub fn in_the_database(&self, arguments: &[&str]) -> TestResult<String> {
        let database = self.database();
        run("docker", &[&["exec", &database], arguments].concat(), "")
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let of_the_release = "--selector=app.kubernetes.io/instance=fixes";
        // Without `--tail`, a selector gives only the last 10 lines of each container.
        let logs = [
            "logs",
            of_the_release,
            "--all-containers",
            "--prefix",
            "--tail=-1",
        ];
        // nextest shows this output only when the test fails.
        for shown in [
            self.kubectl(&["describe", "pods"]),
            self.kubectl(&logs),
            run("docker", &["logs", &self.database()], ""),
        ] {
            match shown {
                Ok(text) => println!("{text}"),
                Err(error) => println!("nothing to show: {error}"),
            }
        }
        for removed in [
            self.kind(&["delete", "cluster"]),
            run(
                "docker",
                &["rm", "--force", "--volumes", &self.database()],
                "",
            ),
            run("docker", &["image", "rm", "--force", &self.image], ""),
        ] {
            if let Err(error) = removed {
                println!("a part of the test is still there: {error}");
            }
        }
    }
}
