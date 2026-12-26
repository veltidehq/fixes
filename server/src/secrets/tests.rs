//! Tests of the encryption and of its key, without a database.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::encryption::KEY;
use super::*;

const ADDRESS: &str = "https://models.example/v1";
const VALUE: &str = "do-not-show-this-model-key";

fn key(byte: u8) -> EncryptionKey {
    let text = STANDARD.encode([byte; 32]);
    EncryptionKey::read(|name| (name == KEY).then(|| text.clone())).unwrap()
}

fn seal(key: &EncryptionKey) -> Vec<u8> {
    key.seal(Credential::ModelKey, ADDRESS, VALUE).unwrap()
}

fn open(key: &EncryptionKey, address: &str, sealed: &[u8]) -> Option<String> {
    key.open(Credential::ModelKey, address, sealed)
}

#[test]
fn a_value_opens_only_with_its_key_and_its_address() {
    let sealed = seal(&key(1));
    assert_eq!(open(&key(1), ADDRESS, &sealed).as_deref(), Some(VALUE));
    // A second start with the same setting opens it too, and another key does not.
    assert_eq!(open(&key(2), ADDRESS, &sealed), None);
    for other in [
        "https://models.example/v2",
        "https://models.example/v1/",
        "https://models.example",
        "https://MODELS.example/v1",
        "",
    ] {
        assert_eq!(open(&key(1), other, &sealed), None, "{other}");
    }
}

/// This story has one credential, so the test plants a value with the bytes of another name.
#[test]
fn a_value_of_another_credential_does_not_open() {
    use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};

    let planted = |name: &str| {
        let key = RandomizedNonceKey::new(&AES_256_GCM, &[1; 32]).unwrap();
        let place = Aad::from(format!("{name}\n{ADDRESS}").into_bytes());
        let mut value = VALUE.as_bytes().to_vec();
        let nonce = key.seal_in_place_append_tag(place, &mut value).unwrap();
        [nonce.as_ref().as_slice(), &value].concat()
    };
    let of_the_model = open(&key(1), ADDRESS, &planted("model_key"));
    assert_eq!(of_the_model.as_deref(), Some(VALUE));
    assert_eq!(open(&key(1), ADDRESS, &planted("github_key")), None);
}

#[test]
fn a_changed_or_cut_value_does_not_open() {
    let sealed = seal(&key(1));
    for position in 0..sealed.len() {
        let mut changed = sealed.clone();
        changed[position] ^= 1;
        assert_eq!(open(&key(1), ADDRESS, &changed), None, "{position}");
        assert_eq!(open(&key(1), ADDRESS, &sealed[..position]), None);
    }
}

/// With the same nonce, AES-GCM gives the same bytes for the same value.
#[test]
fn two_saves_of_one_value_are_different_and_have_no_part_of_it() {
    let (one, other) = (seal(&key(1)), seal(&key(1)));
    assert_ne!(one[..12], other[..12], "the nonce");
    assert_ne!(one[12..], other[12..]);
    for sealed in [one, other] {
        // The nonce has 12 bytes and the tag has 16.
        assert_eq!(sealed.len(), 12 + VALUE.len() + 16);
        let mut parts = VALUE.as_bytes().windows(4);
        let has_a_part = parts.any(|part| sealed.windows(4).any(|own| own == part));
        assert!(!has_a_part);
    }
}

#[test]
fn a_setting_that_is_not_usable_is_named_without_its_value() {
    let good = STANDARD.encode([7; 32]);
    let short = STANDARD.encode([7; 31]);
    // The whole start of each message, because the name of one setting is the start of the other name.
    for (value, file, expected) in [
        (None, None, "FIXES_ENCRYPTION_KEY is missing"),
        (Some(" \n"), Some(""), "FIXES_ENCRYPTION_KEY is missing"),
        (
            Some(&*short),
            None,
            "FIXES_ENCRYPTION_KEY does not have 32 bytes",
        ),
        (
            None,
            Some("/no/such/file"),
            "FIXES_ENCRYPTION_KEY_FILE names a file that Fixes cannot read",
        ),
        (
            Some(&*good),
            Some("/no/such/file"),
            "FIXES_ENCRYPTION_KEY and FIXES_ENCRYPTION_KEY_FILE are both set",
        ),
    ] {
        let read = EncryptionKey::read(|name| {
            let value = if name == KEY { value } else { file };
            value.map(str::to_owned)
        });
        let message = read.err().unwrap().to_string();
        assert!(message.starts_with(expected), "{message}");
        for hidden in [&good, &short, "/no/such/file"] {
            assert!(!message.contains(hidden), "{message}");
        }
    }
    let around = format!(" {good}\r\n");
    assert!(EncryptionKey::read(|name| (name == KEY).then(|| around.clone())).is_ok());
}
