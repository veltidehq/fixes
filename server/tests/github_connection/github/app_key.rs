//! The private key that the stand-in GitHub makes for an App, and its check of the signature of Fixes.

use std::time::{SystemTime, UNIX_EPOCH};

use aws_lc_rs::encoding::{AsDer, Pkcs8V1Der};
use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};

use crate::TestResult;

/// The bytes before the PKCS#1 key in the PKCS#8 form of an RSA key with 2,048 bits.
const PKCS8_START: usize = 26;
const LINE: usize = 64;
/// GitHub refuses a signature that is good for a longer time.
const LONGEST_LIFE: i64 = 600;

pub(super) struct AppKey {
    key: KeyPair,
    /// As GitHub sends it: PKCS#1.
    pub(super) pem: String,
    /// Two parts of the key, as text in the PEM form and as hex of the bytes.
    pub(super) parts: [String; 2],
}

impl AppKey {
    pub(super) fn make() -> TestResult<Self> {
        let key = KeyPair::generate(KeySize::Rsa2048)?;
        let pkcs8: Pkcs8V1Der<'_> = key.as_der()?;
        let pkcs1 = pkcs8.as_ref().get(PKCS8_START..).ok_or("a short key")?;
        assert_eq!(pkcs1[..2], [0x30, 0x82], "this is no PKCS#1 key");
        let text = STANDARD.encode(pkcs1);
        let lines: Vec<_> = (0..text.len())
            .step_by(LINE)
            .map(|start| &text[start..text.len().min(start + LINE)])
            .collect();
        let pem = format!(
            "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY-----\n",
            lines.join("\n")
        );
        // NOTE: this part starts at a multiple of 3, so the base64 form of the whole PEM has the base64 form of the part.
        let part = lines.get(2).ok_or("a short key")?;
        let place = pem.find(part).ok_or("no third line")?;
        assert_eq!(place % 3, 0, "the part has no base64 form of its own");
        let bytes = STANDARD.decode(part)?;
        let hex = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let parts = [part[..LINE - 1].to_owned(), hex];
        Ok(Self { key, pem, parts })
    }

    /// Says whether GitHub takes this JWT for the App `id`: a good RS256 signature, the issuer and the time.
    pub(super) fn accepts(&self, jwt: &str, id: u64) -> bool {
        let claims = || {
            let (signed, signature) = jwt.rsplit_once('.')?;
            let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
            let public = self.key.public_key();
            UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, public.as_ref())
                .verify(signed.as_bytes(), &signature)
                .ok()?;
            let (_, claims) = signed.split_once('.')?;
            serde_json::from_slice::<Value>(&URL_SAFE_NO_PAD.decode(claims).ok()?).ok()
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |time| time.as_secs().cast_signed());
        claims().is_some_and(|claims| {
            let is_issuer = claims["iss"] == json!(id) || claims["iss"] == json!(id.to_string());
            let started = claims["iat"].as_i64().is_some_and(|start| start <= now);
            let ends = claims["exp"].as_i64().unwrap_or_default();
            is_issuer && started && now < ends && ends <= now + LONGEST_LIFE
        })
    }
}
