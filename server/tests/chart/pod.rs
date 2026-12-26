//! The Deployment and the Service of the chart: one replica, its two containers, their rights, probes and ports.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    CHART, IMAGE, INSTANCE, MAIN_PORT, METRICS_PORT, TestResult, all_values, assert_names,
    needed_values, refusal, render, render_as, setting, with,
};

#[test]
fn one_replica_runs_and_never_two_versions_at_a_time() -> TestResult {
    for values in [needed_values(), all_values()?] {
        let rendered = render(&values)?;
        let deployment = &rendered.deployment()?["spec"];
        assert_eq!(deployment["replicas"], 1);
        // RollingUpdate starts the new version while the old one still writes to the database.
        assert_eq!(deployment["strategy"], json!({ "type": "Recreate" }));
    }
    Ok(())
}

#[test]
fn no_value_changes_the_replicas_or_the_strategy() -> TestResult {
    for (set, name) in [
        ("replicas=2", "replicas"),
        ("replicaCount=2", "replicaCount"),
        ("strategy=RollingUpdate", "strategy"),
        ("strategy.type=RollingUpdate", "strategy"),
        ("updateStrategy.type=RollingUpdate", "updateStrategy"),
        ("autoscaling.enabled=true", "autoscaling"),
        ("autoscaling.maxReplicas=3", "autoscaling"),
    ] {
        assert_names(&refusal(&needed_values(), &[set])?, name);
    }
    Ok(())
}

/// A setting of the container wins over the one of the pod, as Kubernetes reads them.
fn security<'a>(pod: &'a Value, container: &'a Value, name: &str) -> &'a Value {
    let own = &container["securityContext"][name];
    if own.is_null() {
        &pod["securityContext"][name]
    } else {
        own
    }
}

#[test]
fn both_containers_run_without_root_and_without_a_right_of_the_node() -> TestResult {
    for values in [needed_values(), all_values()?] {
        let rendered = render(&values)?;
        let pod = rendered.pod()?;
        for container in rendered.both()? {
            let name = &container["name"];
            let own = |setting| security(pod, container, setting);
            assert_eq!(own("runAsNonRoot"), true, "{name}");
            assert_ne!(own("runAsUser"), 0, "{name}");
            assert_eq!(own("readOnlyRootFilesystem"), true, "{name}");
            assert_eq!(own("allowPrivilegeEscalation"), false, "{name}");
            assert_ne!(own("privileged"), true, "{name}");
            assert_eq!(own("capabilities"), &json!({ "drop": ["ALL"] }), "{name}");
            assert_eq!(
                own("seccompProfile"),
                &json!({ "type": "RuntimeDefault" }),
                "{name}"
            );
        }
        for shared in ["hostNetwork", "hostPID", "hostIPC"] {
            assert_ne!(pod[shared], true, "{shared}");
        }
    }
    Ok(())
}

#[test]
fn the_pod_gets_no_token_of_the_kubernetes_api() -> TestResult {
    let rendered = render(&all_values()?)?;
    assert_eq!(rendered.pod()?["automountServiceAccountToken"], false);
    Ok(())
}

/// For a Service with the name `fixes`, Kubernetes would add settings that start with `FIXES_`.
#[test]
fn the_pod_gets_no_settings_from_the_services_of_the_namespace() -> TestResult {
    let rendered = render(&all_values()?)?;
    assert_eq!(rendered.pod()?["enableServiceLinks"], false);
    Ok(())
}

#[test]
fn migrate_ends_before_the_server_starts() -> TestResult {
    let rendered = render(&all_values()?)?;
    let (migrate, server) = (rendered.migrate()?, rendered.server()?);
    assert_eq!(migrate["args"], json!(["migrate"]));
    assert_eq!(server["args"], json!(["serve"]));
    // The image names the program. A `command` here would be a copy of that path.
    assert!(migrate["command"].is_null() && server["command"].is_null());
    // With `restartPolicy: Always`, an init container is a sidecar, and the server does not wait for its end.
    assert!(migrate["restartPolicy"].is_null(), "{migrate}");
    Ok(())
}

#[test]
fn both_containers_use_the_image_of_the_value() -> TestResult {
    let by_digest = format!("registry.example/fixes@sha256:{}", "ab".repeat(32));
    for image in [IMAGE, by_digest.as_str()] {
        let rendered = render(&with(needed_values(), "image", json!(image))?)?;
        for container in rendered.both()? {
            assert_eq!(container["image"], image, "{}", container["name"]);
        }
    }
    Ok(())
}

/// A port of a probe or of the Service is a number, or the name of a port of the container.
fn port_number(container: &Value, port: &Value) -> Option<u64> {
    let named = || {
        let ports = container["ports"].as_array()?.iter();
        let mut found = ports.filter(|one| port.is_string() && one["name"] == *port);
        found.next()?["containerPort"].as_u64()
    };
    port.as_u64().or_else(named)
}

#[test]
fn readiness_asks_readyz_and_liveness_asks_healthz_on_the_main_port() -> TestResult {
    let rendered = render(&needed_values())?;
    let server = rendered.server()?;
    for (probe, path) in [("readinessProbe", "/readyz"), ("livenessProbe", "/healthz")] {
        let asked = &server[probe]["httpGet"];
        // `/readyz` as the liveness probe would restart the server each time the database is away.
        assert_eq!(asked["path"], path, "{probe}");
        assert_eq!(
            port_number(server, &asked["port"]),
            Some(MAIN_PORT),
            "{probe}"
        );
        assert_ne!(asked["scheme"], "HTTPS", "{probe}");
    }
    let migrate = rendered.migrate()?;
    for probe in ["readinessProbe", "livenessProbe", "startupProbe"] {
        assert!(migrate[probe].is_null(), "migrate has a {probe}");
    }
    Ok(())
}

#[test]
fn the_last_log_lines_of_each_container_go_to_the_status_of_the_pod() -> TestResult {
    let rendered = render(&needed_values())?;
    for container in rendered.both()? {
        let policy = &container["terminationMessagePolicy"];
        assert_eq!(policy, "FallbackToLogsOnError", "{}", container["name"]);
    }
    Ok(())
}

#[test]
fn the_server_gives_the_metrics_on_a_port_of_their_own() -> TestResult {
    let rendered = render(&needed_values())?;
    let listen = &setting(rendered.server()?, "FIXES_METRICS_LISTEN")?["value"];
    // Each address, because Prometheus asks from another pod.
    let on_each_address = [
        format!("0.0.0.0:{METRICS_PORT}"),
        format!("[::]:{METRICS_PORT}"),
    ];
    let listen = listen.as_str().unwrap_or_default().to_owned();
    assert!(on_each_address.contains(&listen), "{listen}");
    Ok(())
}

fn labels(object: &Value) -> BTreeSet<(String, String)> {
    let labels = object.as_object().into_iter().flatten();
    labels
        .map(|(name, value)| (name.clone(), value.to_string()))
        .collect()
}

#[test]
fn the_service_has_the_ports_http_and_metrics_of_the_server() -> TestResult {
    let rendered = render(&needed_values())?;
    let (service, server) = (&rendered.only("Service")?["spec"], rendered.server()?);
    let ports = service["ports"].as_array().ok_or("no ports")?;
    assert_eq!(ports.len(), 2, "{ports:?}");
    for (name, number) in [("http", MAIN_PORT), ("metrics", METRICS_PORT)] {
        let port = ports.iter().find(|port| port["name"] == name);
        let port = port.ok_or_else(|| format!("no port {name} in {ports:?}"))?;
        assert_eq!(port["port"], number, "{name}");
        let target = match &port["targetPort"] {
            Value::Null => &port["port"],
            target => target,
        };
        assert_eq!(port_number(server, target), Some(number), "{name}");
        assert_ne!(port["protocol"], "UDP", "{name}");
    }
    // The metrics have no sign-in, so nothing outside the cluster may reach this Service directly.
    assert!([json!(null), json!("ClusterIP")].contains(&service["type"]));
    assert!(service["externalIPs"].is_null());
    Ok(())
}

#[test]
fn the_service_and_the_deployment_select_the_pod_of_their_release() -> TestResult {
    let rendered = render(&needed_values())?;
    let deployment = rendered.deployment()?;
    let pod = labels(&deployment["spec"]["template"]["metadata"]["labels"]);
    let service = &rendered.only("Service")?["spec"]["selector"];
    for selector in [service, &deployment["spec"]["selector"]["matchLabels"]] {
        let selector = labels(selector);
        assert!(
            !selector.is_empty() && selector.is_subset(&pod),
            "{selector:?}"
        );
    }
    assert!(deployment["spec"]["selector"]["matchExpressions"].is_null());
    Ok(())
}

/// The documentation finds the pod with `--selector app.kubernetes.io/instance=<release>`.
#[test]
fn two_releases_in_one_namespace_share_no_name_and_no_pod() -> TestResult {
    let mut names = BTreeSet::new();
    for release in ["first", "second"] {
        let rendered = render_as(release, &needed_values(), &[])?;
        let deployment = rendered.deployment()?;
        let service = rendered.only("Service")?;
        assert_eq!(
            deployment["spec"]["template"]["metadata"]["labels"][INSTANCE],
            release
        );
        assert_eq!(
            deployment["spec"]["selector"]["matchLabels"][INSTANCE],
            release
        );
        assert_eq!(service["spec"]["selector"][INSTANCE], release);
        for object in [deployment, service] {
            assert_eq!(object["metadata"]["labels"][INSTANCE], release);
            let name = object["metadata"]["name"].as_str().ok_or("no name")?;
            assert!(names.insert(format!("{} {name}", object["kind"])), "{name}");
        }
    }
    Ok(())
}

#[test]
fn pull_secrets_and_resources_arrive_in_the_pod() -> TestResult {
    let values = all_values()?;
    let rendered = render(&values)?;
    assert_eq!(
        rendered.pod()?["imagePullSecrets"],
        values["imagePullSecrets"]
    );
    for container in rendered.both()? {
        let name = &container["name"];
        assert_eq!(container["resources"], values["resources"], "{name}");
    }
    let without = render(&needed_values())?;
    let pull_secrets = &without.pod()?["imagePullSecrets"];
    assert!(
        [json!(null), json!([])].contains(pull_secrets),
        "{pull_secrets}"
    );
    Ok(())
}

#[test]
fn the_chart_has_only_the_deployment_and_the_service() -> TestResult {
    // A chart can add an object when the cluster has its API, so the render names these APIs.
    let apis = "monitoring.coreos.com/v1,networking.k8s.io/v1,autoscaling/v2,policy/v1";
    for values in [needed_values(), all_values()?] {
        let rendered = render_as("fixes", &values, &["--api-versions", apis])?;
        let mut kinds = rendered.kinds();
        kinds.sort_unstable();
        // So no Secret, Ingress, ServiceMonitor, NetworkPolicy, HorizontalPodAutoscaler or StatefulSet.
        assert_eq!(kinds, ["Deployment", "Service"]);
        for object in &rendered.objects {
            let annotations = object["metadata"]["annotations"].as_object();
            let mut names = annotations.into_iter().flatten().map(|(name, _)| name);
            // A hook would migrate while the old version still runs.
            assert!(
                !names.any(|name| name.starts_with("helm.sh/hook")),
                "{object}"
            );
        }
        for container in rendered.both()? {
            assert_eq!(container["image"], IMAGE);
        }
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
