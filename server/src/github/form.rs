//! The one page that may post to GitHub. It has its own policy, because each other page posts only to Fixes.

use aws_lc_rs::digest;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::response::{Html, IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::manifest::manifest;
use super::registration::Registration;

/// The colours are the ones of `web/src/app.css`. The page has no script, so the theme is the one of the system.
const STYLE: &str = "\
:root{color-scheme:light dark;--canvas:#fff;--text:#121814;--text-2:#56615b;--focus:#1f3b33}\
@media(prefers-color-scheme:dark){:root{--canvas:#131a16;--text:#e2e8e4;--text-2:#a8b3ac;--focus:#c8f169}}\
body{margin:0;background:var(--canvas);color:var(--text);font:15px/1.55 ui-sans-serif,system-ui,sans-serif}\
main{max-width:58ch;padding:36px 32px;overflow-wrap:anywhere}\
h1{margin:0;font-size:30px;line-height:1.12;letter-spacing:-.025em;font-weight:600}\
p{color:var(--text-2)}\
button{min-height:42px;max-width:100%;padding:0 16px;border:0;border-radius:4px;background:#c8f169;color:#0b0f0c;\
font:inherit;font-weight:600;overflow-wrap:anywhere;cursor:pointer}\
button:hover{background:#b8e35a}\
button:focus-visible{outline:2px solid var(--focus);outline-offset:2px}";

pub fn page(registration: &Registration, fixes: &str) -> Response {
    let address = &registration.address;
    let hash = STANDARD.encode(digest::digest(&digest::SHA256, STYLE.as_bytes()));
    let policy = format!(
        "default-src 'none'; style-src 'sha256-{hash}'; form-action {address}; base-uri 'none'; frame-ancestors 'none'"
    );
    let headers = [(CONTENT_SECURITY_POLICY, policy)];
    (headers, Html(html(registration, fixes))).into_response()
}

fn html(registration: &Registration, fixes: &str) -> String {
    let address = &registration.address;
    let host = address.split_once("://").map_or("", |(_, host)| host);
    let host = escaped(host);
    let action = escaped(&action(registration));
    let manifest = escaped(&manifest(registration, fixes).to_string());
    format!(
        "<!doctype html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>Continue to {host} · Fixes</title>
<style>{STYLE}</style>
</head>
<body>
<main>
<h1>Register the GitHub App</h1>
<p>Sign in to {host} first.</p>
<p>GitHub then shows a form for a new App, which Fixes filled in. You confirm it there.</p>
<form method=\"post\" action=\"{action}\">
<input type=\"hidden\" name=\"manifest\" value=\"{manifest}\">
<button type=\"submit\">Continue to {host}</button>
</form>
</main>
</body>
</html>
"
    )
}

/// The page of GitHub that makes an App from a manifest. `state` and the organisation have only signs that need no escape.
fn action(registration: &Registration) -> String {
    let Registration { address, state, .. } = registration;
    match &registration.organisation {
        Some(name) => format!("{address}/organizations/{name}/settings/apps/new?state={state}"),
        None => format!("{address}/settings/apps/new?state={state}"),
    }
}

/// `text` as the text of an element or as the value of an attribute.
pub fn escaped(text: &str) -> String {
    // `&` is the first one, so that no sign is escaped two times.
    let signs = [
        ("&", "&amp;"),
        ("<", "&lt;"),
        (">", "&gt;"),
        ("\"", "&quot;"),
        ("'", "&#39;"),
    ];
    signs.iter().fold(text.to_owned(), |text, (sign, escape)| {
        text.replace(sign, escape)
    })
}
