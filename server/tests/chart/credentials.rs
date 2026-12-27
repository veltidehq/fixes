//! Which container gets which setting, and that each credential comes from a Secret that the Admin made.

use serde_json::{Value, json};

use super::{TestResult, all_values, needed_values, render, setting, settings, with, without};

const CERTIFICATES: &str = "/etc/fixes/ca.pem";
const SIGN_IN: [&str; 4] = [
    "FIXES_OIDC_ISSUER",
    "FIXES_OIDC_CLIENT_ID",
    "FIXES_OIDC_CLIENT_SECRET",
    "FIXES_FIRST_ADMIN",
];

fn names(container: &Value) -> TestResult<Vec<&str>> {
    Ok(settings(container)?.into_keys().collect())
}

/// The chart has no free list of settings, so each container has exactly the names below, in the order of the letters.
#[test]
fn each_container_gets_exactly_its_settings() -> TestResult {
    let rendered = render(&needed_values())?;
    assert_eq!(
        names(rendered.migrate()?)?,
        ["DATABASE_URL", "FIXES_SERVER_DATABASE_URL"]
    );
    assert_eq!(
        names(rendered.server()?)?,
        [
            "DATABASE_URL",
            "FIXES_ENCRYPTION_KEY",
            "FIXES_METRICS_LISTEN"
        ]
    );

    let rendered = render(&all_values()?)?;
    assert_eq!(
        names(rendered.migrate()?)?,
        ["DATABASE_URL", "FIXES_SERVER_DATABASE_URL", "SSL_CERT_FILE"]
    );
    assert_eq!(
        names(rendered.server()?)?,
        [
            "DATABASE_URL",
            "FIXES_ENCRYPTION_KEY",
            "FIXES_FIRST_ADMIN",
            "FIXES_METRICS_LISTEN",
            "FIXES_OIDC_CLIENT_ID",
            "FIXES_OIDC_CLIENT_SECRET",
            "FIXES_OIDC_ISSUER",
            "FIXES_URL",
            "HTTPS_PROXY",
            "NO_PROXY",
            "SSL_CERT_FILE",
        ]
    );
    for container in rendered.both()? {
        // `envFrom` gives each key of a Secret or ConfigMap, also one that replaces a setting.
        assert!(container["envFrom"].is_null(), "{container}");
    }
    Ok(())
}

/// The whole setting, so it has no `value` and no `optional`, with which a missing Secret would start the pod.
fn from_secret(name: &str, secret: &Value) -> Value {
    json!({
        "name": name,
        "valueFrom": { "secretKeyRef": { "name": secret["secret"], "key": secret["key"] } },
    })
}

#[test]
fn each_credential_is_a_key_of_the_secret_that_its_value_names() -> TestResult {
    let values = all_values()?;
    let rendered = render(&values)?;
    let (migrate, server) = (rendered.migrate()?, rendered.server()?);
    let (owner_user, server_user) = (&values["database"]["owner"], &values["database"]["server"]);
    let client_secret = &values["signIn"]["clientSecret"];
    for (container, name, secret) in [
        (migrate, "DATABASE_URL", owner_user),
        (migrate, "FIXES_SERVER_DATABASE_URL", server_user),
        (server, "DATABASE_URL", server_user),
        (server, "FIXES_ENCRYPTION_KEY", &values["encryptionKey"]),
        (server, "FIXES_OIDC_CLIENT_SECRET", client_secret),
    ] {
        let place = &container["name"];
        assert_eq!(
            setting(container, name)?,
            &from_secret(name, secret),
            "{place}"
        );
    }
    Ok(())
}

/// Searches the whole container, so also a mount, an argument or a setting with another name.
#[test]
fn the_owner_reaches_only_migrate_and_the_keys_reach_only_the_server() -> TestResult {
    let rendered = render(&all_values()?)?;
    let (migrate, server) = (
        rendered.migrate()?.to_string(),
        rendered.server()?.to_string(),
    );
    for of_migrate in ["owner-secret", "owner-url"] {
        assert!(
            migrate.contains(of_migrate),
            "the test follows no {of_migrate}"
        );
        assert!(!server.contains(of_migrate), "the server has {of_migrate}");
    }
    for of_server in ["key-secret", "Encryption-Key", "client-secret"] {
        assert!(
            server.contains(of_server),
            "the test follows no {of_server}"
        );
        assert!(!migrate.contains(of_server), "migrate has {of_server}");
    }
    Ok(())
}

#[test]
fn the_chart_makes_no_secret_and_mounts_none() -> TestResult {
    for values in [needed_values(), all_values()?] {
        let rendered = render(&values)?;
        assert!(
            !rendered.kinds().contains(&"Secret"),
            "{:?}",
            rendered.kinds()
        );
        let no_volumes = Vec::new();
        for volume in rendered.pod()?["volumes"].as_array().unwrap_or(&no_volumes) {
            // A volume is for the whole pod, so a Secret in one would be open to both containers.
            for source in ["secret", "projected", "csi", "hostPath"] {
                assert!(volume[source].is_null(), "{volume}");
            }
        }
    }
    Ok(())
}

#[test]
fn without_sign_in_values_the_server_gets_no_sign_in_setting() -> TestResult {
    let rendered = render(&needed_values())?;
    let server = settings(rendered.server()?)?;
    for name in SIGN_IN.into_iter().chain(["FIXES_URL"]) {
        assert!(!server.contains_key(name), "{name}");
    }
    Ok(())
}

#[test]
fn the_sign_in_values_and_the_address_become_settings_of_the_server() -> TestResult {
    let values = all_values()?;
    let rendered = render(&values)?;
    let server = rendered.server()?;
    for (name, value) in [
        ("FIXES_URL", &values["url"]),
        ("FIXES_OIDC_ISSUER", &values["signIn"]["issuer"]),
        ("FIXES_OIDC_CLIENT_ID", &values["signIn"]["clientId"]),
        ("FIXES_FIRST_ADMIN", &values["signIn"]["firstAdmin"]),
    ] {
        assert_eq!(
            setting(server, name)?,
            &json!({ "name": name, "value": value })
        );
    }
    Ok(())
}

/// The chart does not check that the sign-in is complete: the server names the missing part at its start.
#[test]
fn some_sign_in_values_go_to_the_server_as_they_are() -> TestResult {
    let values = with(
        needed_values(),
        "signIn.issuer",
        json!("https://accounts.example"),
    )?;
    let rendered = render(&values)?;
    let server = settings(rendered.server()?)?;
    let given: Vec<_> = SIGN_IN
        .into_iter()
        .filter(|name| server.contains_key(name))
        .collect();
    assert_eq!(given, ["FIXES_OIDC_ISSUER"]);
    Ok(())
}

/// The file is at `CERTIFICATES` when the key `ca.pem` is mounted there, or the whole ConfigMap in its folder.
pub(super) fn assert_has_the_certificates(container: &Value, volume: &Value) -> TestResult {
    let place = &container["name"];
    let mounts = container["volumeMounts"].as_array().ok_or("no mounts")?;
    let mut of_volume = mounts
        .iter()
        .filter(|mount| mount["name"] == volume["name"]);
    let mount = of_volume
        .next()
        .ok_or_else(|| format!("{place} has no mount"))?;
    assert_eq!(mount["readOnly"], true, "{place}");
    let as_a_file = json!([CERTIFICATES, "ca.pem"]);
    let as_a_folder = json!(["/etc/fixes", null]);
    let mounted = json!([mount["mountPath"], mount["subPath"]]);
    assert!(
        [as_a_file, as_a_folder].contains(&mounted),
        "{place}: {mount}"
    );
    assert_eq!(
        setting(container, "SSL_CERT_FILE")?,
        &json!({ "name": "SSL_CERT_FILE", "value": CERTIFICATES }),
        "{place}"
    );
    Ok(())
}

/// Both, because `sslrootcert` in a database address can name the file, and `migrate` connects to the database too.
#[test]
fn the_company_certificates_are_a_file_in_both_containers() -> TestResult {
    let values = all_values()?;
    let rendered = render(&values)?;
    let volumes = rendered.pod()?["volumes"].as_array().ok_or("no volumes")?;
    let mut found = volumes
        .iter()
        .filter(|volume| !volume["configMap"].is_null());
    let volume = found.next().ok_or("no volume of a ConfigMap")?;
    let source = &volume["configMap"];
    assert_eq!(source["name"], values["certificateAuthorities"]);
    // Without the ConfigMap the pod must not start, because the server would then refuse the provider.
    assert_ne!(source["optional"], true);
    let whole = [json!(null), json!([{ "key": "ca.pem", "path": "ca.pem" }])];
    assert!(whole.contains(&source["items"]), "{source}");
    for container in rendered.both()? {
        assert_has_the_certificates(container, volume)?;
    }
    Ok(())
}

#[test]
fn without_the_certificates_value_no_container_has_the_file_or_the_setting() -> TestResult {
    let rendered = render(&without(all_values()?, "certificateAuthorities")?)?;
    let no_list = Vec::new();
    let volumes = rendered.pod()?["volumes"].as_array().unwrap_or(&no_list);
    assert!(
        volumes.iter().all(|volume| volume["configMap"].is_null()),
        "{volumes:?}"
    );
    for container in rendered.both()? {
        let place = &container["name"];
        assert!(
            !settings(container)?.contains_key("SSL_CERT_FILE"),
            "{place}"
        );
        let mounts = container["volumeMounts"].as_array().unwrap_or(&no_list);
        let paths = mounts
            .iter()
            .map(|mount| mount["mountPath"].as_str().unwrap_or_default());
        assert!(
            paths
                .into_iter()
                .all(|path| !path.starts_with("/etc/fixes")),
            "{place}"
        );
    }
    Ok(())
}

/// `migrate` talks only to the database, which no HTTP proxy can reach.
#[test]
fn the_proxy_values_reach_only_the_server() -> TestResult {
    let values = all_values()?;
    let rendered = render(&values)?;
    let (migrate, server) = (rendered.migrate()?, rendered.server()?);
    for (name, value) in [
        ("HTTPS_PROXY", &values["httpsProxy"]),
        ("NO_PROXY", &values["noProxy"]),
    ] {
        assert_eq!(
            setting(server, name)?,
            &json!({ "name": name, "value": value })
        );
    }
    let of_migrate = names(migrate)?.join(" ").to_lowercase();
    assert!(!of_migrate.contains("proxy"), "{of_migrate}");

    let rendered = render(&needed_values())?;
    let of_server = names(rendered.server()?)?.join(" ").to_lowercase();
    assert!(!of_server.contains("proxy"), "{of_server}");
    Ok(())
}
