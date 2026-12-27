//! Whole installs: each field of the smallest one, and the example values of the guide.

use serde_json::{Value, json};

use super::credentials::assert_has_the_certificates;
use super::{
    CHART, IMAGE, Rendered, TestResult, all_values, needed_values, render, render_as, setting, with,
};

/// The rights of both containers. The other ones are for the whole pod.
fn security() -> Value {
    json!({
        "allowPrivilegeEscalation": false,
        "readOnlyRootFilesystem": true,
        "capabilities": { "drop": ["ALL"] },
    })
}

fn from_secret(name: &str, secret: &str, key: &str) -> Value {
    json!({ "name": name, "valueFrom": { "secretKeyRef": { "name": secret, "key": key } } })
}

fn expected_pod() -> Value {
    let resources = json!({ "requests": { "cpu": "100m", "memory": "128Mi" } });
    let asks = |path: &str, seconds: u32| {
        json!({
            "httpGet": { "path": path, "port": "http" },
            "periodSeconds": seconds,
            "timeoutSeconds": 3,
        })
    };
    json!({
        "automountServiceAccountToken": false,
        "enableServiceLinks": false,
        "securityContext": {
            "runAsNonRoot": true,
            "seccompProfile": { "type": "RuntimeDefault" },
        },
        "initContainers": [{
            "name": "migrate",
            "image": IMAGE,
            "args": ["migrate"],
            "env": [
                from_secret("DATABASE_URL", "owner-secret", "owner-url"),
                from_secret("FIXES_SERVER_DATABASE_URL", "server-secret", "server-url"),
            ],
            "terminationMessagePolicy": "FallbackToLogsOnError",
            "securityContext": security(),
            "resources": resources,
        }],
        "containers": [{
            "name": "server",
            "image": IMAGE,
            "args": ["serve"],
            "env": [
                from_secret("DATABASE_URL", "server-secret", "server-url"),
                from_secret("FIXES_ENCRYPTION_KEY", "key-secret", "Encryption-Key"),
                { "name": "FIXES_METRICS_LISTEN", "value": "0.0.0.0:9464" },
            ],
            "ports": [
                { "name": "http", "containerPort": 8080 },
                { "name": "metrics", "containerPort": 9464 },
            ],
            "readinessProbe": asks("/readyz", 5),
            "livenessProbe": asks("/healthz", 10),
            "terminationMessagePolicy": "FallbackToLogsOnError",
            "securityContext": security(),
            "resources": resources,
        }],
    })
}

/// Each other test reads the fields that it names. This one also sees a field that nobody expects.
#[test]
fn the_smallest_install_has_these_fields_and_no_other() -> TestResult {
    let of_the_release =
        json!({ "app.kubernetes.io/name": "fixes", "app.kubernetes.io/instance": "fixes" });
    let metadata = json!({
        "name": "fixes",
        "labels": {
            "app.kubernetes.io/name": "fixes",
            "app.kubernetes.io/instance": "fixes",
            "app.kubernetes.io/managed-by": "Helm",
        },
    });
    let rendered = render(&needed_values())?;
    let service = json!({
        "apiVersion": "v1",
        "kind": "Service",
        "metadata": metadata,
        "spec": {
            "selector": of_the_release,
            "ports": [
                { "name": "http", "port": 8080, "targetPort": "http" },
                { "name": "metrics", "port": 9464, "targetPort": "metrics" },
            ],
        },
    });
    assert_eq!(rendered.only("Service")?, &service);
    let deployment = json!({
        "apiVersion": "apps/v1",
        "kind": "Deployment",
        "metadata": metadata,
        "spec": {
            "replicas": 1,
            "strategy": { "type": "Recreate" },
            "selector": { "matchLabels": of_the_release },
            "template": {
                "metadata": { "labels": of_the_release },
                "spec": expected_pod(),
            },
        },
    });
    assert_eq!(rendered.deployment()?, &deployment);
    Ok(())
}

/// The optional values add settings and one volume. Everything else is as in the smallest install, also at an upgrade.
#[test]
fn the_optional_values_and_an_upgrade_change_no_other_field() -> TestResult {
    let (smallest, full) = (render(&needed_values())?, render(&all_values()?)?);
    assert_eq!(full.only("Service")?, smallest.only("Service")?);
    let without_the_values = |rendered: &Rendered| -> TestResult<Value> {
        let mut deployment = rendered.deployment()?.clone();
        let pod = &mut deployment["spec"]["template"]["spec"];
        for name in ["imagePullSecrets", "volumes"] {
            pod.as_object_mut().ok_or("no pod")?.remove(name);
        }
        for list in ["initContainers", "containers"] {
            let container = pod[list][0].as_object_mut().ok_or("no container")?;
            for name in ["env", "resources", "volumeMounts"] {
                container.remove(name);
            }
        }
        Ok(deployment)
    };
    assert_eq!(without_the_values(&full)?, without_the_values(&smallest)?);
    let upgrade = render_as("fixes", &all_values()?, &["--is-upgrade"])?;
    assert_eq!(upgrade.objects, full.objects);
    Ok(())
}

/// An Admin can need only one of them, so each optional value works without the others.
#[test]
fn an_optional_value_needs_no_other_one() -> TestResult {
    let only = |name| with(needed_values(), name, all_values()?[name].clone());
    let rendered = render(&only("certificateAuthorities")?)?;
    let volume = &rendered.pod()?["volumes"][0];
    for container in rendered.both()? {
        assert_has_the_certificates(container, volume)?;
    }
    for (value, name) in [
        ("httpsProxy", "HTTPS_PROXY"),
        ("noProxy", "NO_PROXY"),
        ("url", "FIXES_URL"),
    ] {
        setting(render(&only(value)?)?.server()?, name)?;
    }
    Ok(())
}

/// The subject of a person or the name of a Secret can have only digits. Kubernetes refuses a number in these places.
#[test]
fn a_value_of_only_digits_stays_a_text() -> TestResult {
    const DIGITS: &str = "110169484474386276334";
    let mut values = all_values()?;
    for name in [
        "image",
        "database.owner.secret",
        "database.owner.key",
        "database.server.secret",
        "database.server.key",
        "encryptionKey.secret",
        "encryptionKey.key",
        "url",
        "signIn.issuer",
        "signIn.clientId",
        "signIn.clientSecret.secret",
        "signIn.clientSecret.key",
        "signIn.firstAdmin",
        "certificateAuthorities",
        "noProxy",
    ] {
        values = with(values, name, json!(DIGITS))?;
    }
    values["imagePullSecrets"] = json!([{ "name": DIGITS }]);
    let deployment = render(&values)?.deployment()?.to_string();
    let texts = deployment.matches(&format!("\"{DIGITS}\"")).count();
    // The image and the address of the server's user are in both containers.
    assert_eq!(texts, 19, "{deployment}");
    Ok(())
}

/// A mode here could make the file unreadable for the user of the program, which is not root.
#[test]
fn the_volume_of_the_certificates_has_these_fields_and_no_other() -> TestResult {
    let rendered = render(&all_values()?)?;
    let volumes = json!([{
        "name": "certificate-authorities",
        "configMap": {
            "name": "company-authorities",
            "items": [{ "key": "ca.pem", "path": "ca.pem" }],
        },
    }]);
    assert_eq!(rendered.pod()?["volumes"], volumes);
    Ok(())
}

/// The names of the Secrets and of their keys are the ones that the commands of the guide make.
#[test]
fn the_example_of_the_guide_gives_each_container_its_credentials() -> TestResult {
    let guide = std::fs::read_to_string(format!("{CHART}/README.md"))?;
    let (_, values) = guide
        .split_once("### 3. Write the values")
        .and_then(|(_, after)| after.split_once("```yaml\n"))
        .ok_or("the guide has no example of the values")?;
    let (values, _) = values.split_once("```").ok_or("the example has no end")?;
    let rendered = render(&serde_yaml::from_str(values)?)?;
    let (migrate, server) = (rendered.migrate()?, rendered.server()?);
    for (container, name, secret, key) in [
        (migrate, "DATABASE_URL", "fixes-database", "owner-url"),
        (
            migrate,
            "FIXES_SERVER_DATABASE_URL",
            "fixes-database",
            "server-url",
        ),
        (server, "DATABASE_URL", "fixes-database", "server-url"),
        (
            server,
            "FIXES_ENCRYPTION_KEY",
            "fixes-encryption",
            "encryption-key",
        ),
        (
            server,
            "FIXES_OIDC_CLIENT_SECRET",
            "fixes-sign-in",
            "client-secret",
        ),
    ] {
        assert_eq!(setting(container, name)?, &from_secret(name, secret, key));
    }
    Ok(())
}

#[test]
fn the_chart_brings_no_postgresql_and_no_other_chart() -> TestResult {
    // Through `render`, so that a missing chart gives the same message as in each other test.
    render(&needed_values())?;
    let chart = std::fs::read_to_string(format!("{CHART}/Chart.yaml"))?;
    let chart: Value = serde_yaml::from_str(&chart)?;
    assert_eq!(chart["apiVersion"], "v2");
    assert!(chart["dependencies"].is_null(), "{chart}");
    assert!(!std::path::Path::new(CHART).join("charts").exists());
    Ok(())
}
