//! The encryption key of the install, and AES-256-GCM with it.

use std::sync::Arc;

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{Credential, Error};

pub const KEY: &str = "FIXES_ENCRYPTION_KEY";
pub const KEY_FILE: &str = "FIXES_ENCRYPTION_KEY_FILE";
const KEY_LEN: usize = 32;

#[derive(Clone)]
pub struct EncryptionKey(Arc<RandomizedNonceKey>);

impl EncryptionKey {
    /// A message names the setting and never its value.
    pub fn read(setting: impl Fn(&str) -> Option<String>) -> Result<Self, Error> {
        let value = |name| {
            let value = setting(name)?.trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
        let problem = |name, problem| Error::Setting { name, problem };
        let (name, text) = match (value(KEY), value(KEY_FILE)) {
            (Some(key), None) => (KEY, key),
            (None, Some(file)) => {
                let text = std::fs::read_to_string(file)
                    .map_err(|_| problem(KEY_FILE, "names a file that Fixes cannot read"))?;
                (KEY_FILE, text)
            }
            (None, None) => {
                return Err(problem(
                    KEY,
                    "is missing; it needs 32 random bytes in base64, or FIXES_ENCRYPTION_KEY_FILE a file with them",
                ));
            }
            (Some(_), Some(_)) => {
                return Err(problem(
                    KEY,
                    "and FIXES_ENCRYPTION_KEY_FILE are both set; Fixes needs only one of them",
                ));
            }
        };
        STANDARD
            .decode(text.trim())
            .ok()
            .filter(|bytes| bytes.len() == KEY_LEN)
            .and_then(|bytes| RandomizedNonceKey::new(&AES_256_GCM, &bytes).ok())
            .map(|key| Self(Arc::new(key)))
            .ok_or(problem(name, "does not have 32 bytes in base64"))
    }

    /// Gives the nonce, which is new each time, and then the encrypted value.
    pub fn seal(
        &self,
        credential: Credential,
        address: &str,
        value: &str,
    ) -> Result<Vec<u8>, Error> {
        let mut encrypted = value.as_bytes().to_vec();
        let nonce = self
            .0
            .seal_in_place_append_tag(place(credential, address), &mut encrypted)
            .map_err(|_| Error::Encryption)?;
        Ok([nonce.as_ref().as_slice(), &encrypted].concat())
    }

    /// `None` when the value was sealed for another credential or address, or with another encryption key.
    pub fn open(&self, credential: Credential, address: &str, sealed: &[u8]) -> Option<String> {
        let (nonce, encrypted) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut value = encrypted.to_vec();
        let value = self
            .0
            .open_in_place(nonce, place(credential, address), &mut value)
            .ok()?;
        String::from_utf8(value.to_vec()).ok()
    }
}

/// What the encryption binds to a value. No name has a line break, so two places never give the same bytes.
fn place(credential: Credential, address: &str) -> Aad<Vec<u8>> {
    Aad::from(format!("{}\n{address}", credential.name()).into_bytes())
}
