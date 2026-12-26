//! The values that Helm refuses before it installs something, and the name that its message has.

use serde_json::{Value, json};

use super::{
    CHART, TestResult, all_values, assert_names, helm, needed_values, refusal, render, with,
    without,
};

/// Each value without which Fixes cannot start, also the parts of one.
const NEEDED: [&str; 11] = [
    "image",
    "database",
    "database.owner",
    "database.owner.secret",
    "database.owner.key",
    "database.server",
    "database.server.secret",
    "database.server.key",
    "encryptionKey",
    "encryptionKey.secret",
    "encryptionKey.key",
];
/// The parts of `NEEDED` that are a text, and the two of the client secret, which is needed with the sign-in.
const NEEDED_TEXTS: [&str; 9] = [
    "image",
    "database.owner.secret",
    "database.owner.key",
    "database.server.secret",
    "database.server.key",
    "encryptionKey.secret",
    "encryptionKey.key",
    "signIn.clientSecret.secret",
    "signIn.clientSecret.key",
];
/// 32 zero bytes in base64, as an Admin could put the encryption key into the values by mistake.
const KEY_AS_TEXT: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
const URL_AS_TEXT: &str = "postgres://fixes:do-not-log-me@postgres.example/fixes";

#[test]
fn a_missing_needed_value_is_named() -> TestResult {
    for name in NEEDED {
        let message = refusal(&without(needed_values(), name)?, &[])?;
        assert_names(&message, name);
    }
    for part in ["signIn.clientSecret.secret", "signIn.clientSecret.key"] {
        assert_names(&refusal(&without(all_values()?, part)?, &[])?, part);
    }
    assert_names(&refusal(&json!({}), &[])?, "image");
    Ok(())
}

#[test]
fn an_empty_needed_value_is_named() -> TestResult {
    for name in NEEDED_TEXTS {
        assert_names(&refusal(&with(all_values()?, name, json!(""))?, &[])?, name);
        assert_names(&refusal(&all_values()?, &[&format!("{name}=")])?, name);
    }
    Ok(())
}

/// In a values file and after `--set`, because Helm reads a `null` in two ways.
#[test]
fn a_needed_value_that_is_null_is_named() -> TestResult {
    for name in NEEDED {
        let message = refusal(&with(needed_values(), name, Value::Null)?, &[])?;
        assert_names(&message, name);
        assert_names(
            &refusal(&needed_values(), &[&format!("{name}=null")])?,
            name,
        );
    }
    Ok(())
}

#[test]
fn a_misspelt_value_is_named() -> TestResult {
    for (set, name) in [
        ("imge=x", "imge"),
        ("database.ownr.secret=x", "ownr"),
        ("database.owner.secrt=x", "secrt"),
        ("database.server.name=x", "name"),
        ("encryptionKey.kee=x", "kee"),
        ("encryptionkey.key=x", "encryptionkey"),
        ("signIn.isuer=https://accounts.example", "isuer"),
        ("signIn.clientSecrt.secret=x", "clientSecrt"),
        ("signin.issuer=https://accounts.example", "signin"),
        ("certificateAuthority=x", "certificateAuthority"),
        ("httpProxy=http://proxy.example", "httpProxy"),
        ("imagePullSecrets[0].nme=x", "nme"),
        ("resources.limts.memory=1Gi", "limts"),
    ] {
        assert_names(&refusal(&all_values()?, &[set])?, name);
    }
    // The image is one text, so a tag of its own would be dropped without a word.
    let in_parts = json!({ "repository": "registry.example/fixes", "tag": "1.7.0" });
    assert_names(
        &refusal(&with(needed_values(), "image", in_parts)?, &[])?,
        "image",
    );
    Ok(())
}

#[test]
fn an_optional_value_of_another_form_is_named() -> TestResult {
    for (name, value, named) in [
        // Kubernetes would drop a pull secret without its name, and the node then cannot pull the image.
        ("imagePullSecrets", json!([{}]), "imagePullSecrets.name"),
        ("noProxy", json!(["postgres.example", ".svc"]), "noProxy"),
        // Helm writes a long number as 1.1e+20, and then no person or client has it.
        ("signIn.clientId", json!(1234567890), "signIn.clientId"),
        ("signIn.firstAdmin", json!(1234567890), "signIn.firstAdmin"),
    ] {
        let message = refusal(&with(needed_values(), name, value)?, &[])?;
        assert_names(&message, named);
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

/// A credential belongs in a Secret. The message must not repeat it, because the log of a pipeline keeps it.
#[test]
fn a_credential_as_text_is_refused_and_not_repeated() -> TestResult {
    for (name, text) in [
        ("encryptionKey", KEY_AS_TEXT),
        ("encryptionKey.value", KEY_AS_TEXT),
        ("database.owner", URL_AS_TEXT),
        ("database.owner.value", URL_AS_TEXT),
        ("database.owner.url", URL_AS_TEXT),
        ("database.server", URL_AS_TEXT),
        ("database.url", URL_AS_TEXT),
        ("signIn.clientSecret", "do-not-log-me"),
        ("signIn.clientSecret.value", "do-not-log-me"),
    ] {
        let in_a_file = refusal(&with(all_values()?, name, json!(text))?, &[])?;
        let typed = refusal(&all_values()?, &[&format!("{name}={text}")])?;
        for message in [in_a_file, typed] {
            assert_names(&message, name);
            assert!(
                !message.contains(text),
                "the message of {name} has the text"
            );
        }
    }
    Ok(())
}

/// The address of the proxy is a plain text in the Deployment, so it must not have a password. A token can be a user name.
#[test]
fn a_proxy_with_a_user_name_or_a_password_is_refused_and_not_repeated() -> TestResult {
    for user in ["fixes:do-not-log-me", "do-not-log-me"] {
        let set = format!("httpsProxy=http://{user}@proxy.example:3128");
        let message = refusal(&needed_values(), &[&set])?;
        assert_names(&message, "httpsProxy");
        assert!(!message.contains("do-not-log-me"), "{message}");
    }
    Ok(())
}

/// With such a list, a value could replace a credential, a right or the command of a container.
#[test]
fn the_chart_has_no_free_list_of_settings_or_parts_of_the_pod() -> TestResult {
    for name in [
        "extraEnv",
        "env",
        "extraEnvVars",
        "envFrom",
        "extraEnvFrom",
        "extraArgs",
        "args",
        "command",
        "extraVolumes",
        "extraVolumeMounts",
        "extraContainers",
        "initContainers",
        "sidecars",
    ] {
        let as_a_list =
            format!("{name}[0].name=FIXES_ENCRYPTION_KEY,{name}[0].value={KEY_AS_TEXT}");
        let as_a_map = format!("{name}.FIXES_ENCRYPTION_KEY={KEY_AS_TEXT}");
        for set in [as_a_list, as_a_map] {
            assert_names(&refusal(&needed_values(), &[&set])?, name);
        }
    }
    Ok(())
}

#[test]
fn no_value_adds_an_object_or_takes_a_protection_away() -> TestResult {
    for (set, name) in [
        ("ingress.enabled=true", "ingress"),
        ("serviceMonitor.enabled=true", "serviceMonitor"),
        ("metrics.serviceMonitor.enabled=true", "metrics"),
        ("networkPolicy.enabled=true", "networkPolicy"),
        ("postgresql.enabled=true", "postgresql"),
        ("serviceAccount.create=true", "serviceAccount"),
        ("service.type=LoadBalancer", "service"),
        ("securityContext.runAsUser=0", "securityContext"),
        (
            "podSecurityContext.runAsNonRoot=false",
            "podSecurityContext",
        ),
        (
            "automountServiceAccountToken=true",
            "automountServiceAccountToken",
        ),
        ("livenessProbe.httpGet.path=/readyz", "livenessProbe"),
        ("migrate.enabled=false", "migrate"),
    ] {
        assert_names(&refusal(&needed_values(), &[set])?, name);
    }
    Ok(())
}

/// Helm gives `global` to each chart that is a part of another chart. No value in it can change the objects.
#[test]
fn the_values_of_a_parent_chart_are_permitted() -> TestResult {
    let global = json!({
        "imageRegistry": "registry.example",
        "extraEnv": [{ "name": "FIXES_ENCRYPTION_KEY", "value": KEY_AS_TEXT }],
        "replicas": 2,
    });
    let values = with(needed_values(), "global", global)?;
    let (with_global, without_global) = (render(&values)?, render(&needed_values())?);
    assert_eq!(with_global.objects, without_global.objects);
    Ok(())
}

/// An Admin switches an optional value off with `null`. That is the same as no value, or a refusal by name.
#[test]
fn an_optional_value_that_is_null_is_none_or_is_named() -> TestResult {
    let optional = [
        "url",
        "signIn",
        "certificateAuthorities",
        "httpsProxy",
        "noProxy",
        "imagePullSecrets",
    ];
    for name in optional {
        let answer = helm(
            &["template", "fixes", CHART],
            &needed_values(),
            &[&format!("{name}=null")],
        )?;
        if answer.is_success {
            let without = helm(&["template", "fixes", CHART], &needed_values(), &[])?;
            assert_eq!(answer.output, without.output, "{name}");
        } else {
            assert_names(&answer.errors, name);
        }
    }
    Ok(())
}

#[test]
fn the_chart_passes_the_strict_lint_of_helm() -> TestResult {
    for values in [needed_values(), all_values()?] {
        let answer = helm(&["lint", "--strict", CHART], &values, &[])?;
        assert!(answer.is_success, "{}{}", answer.output, answer.errors);
    }
    Ok(())
}
