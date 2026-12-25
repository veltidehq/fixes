//! The input of a save and of a test: the address, the model name and the key, as Fixes keeps them.

use std::collections::BTreeMap;

use axum::http::HeaderValue;
use url::Url;

use super::Error;
use crate::secrets::{has_only_a_path, is_protected};

const TEXT_LIMIT: usize = 2_000;
const KEY_LIMIT: usize = 8_000;

/// NOTE: a map, because a struct also accepts a list of its values and a `key` of `null`.
pub type Fields = BTreeMap<String, String>;

/// NOTE: without `Debug`, because it has the key.
pub struct ModelChange {
    /// The text that the Admin entered. A saved key belongs to exactly this text.
    pub address: String,
    /// The address of the Chat Completions below `address`.
    pub endpoint: Url,
    pub model: String,
    pub key: Option<String>,
}

impl ModelChange {
    pub fn read(mut fields: Fields) -> Result<Self, Error> {
        let mut take = |name, limit| match fields.remove(name) {
            Some(text) => text_of(&text, limit).map(Some).ok_or(Error::InvalidRequest),
            None => Ok(None),
        };
        let address = take("address", TEXT_LIMIT)?.ok_or(Error::InvalidRequest)?;
        let model = take("model", TEXT_LIMIT)?.ok_or(Error::InvalidRequest)?;
        let key = take("key", KEY_LIMIT)?;
        let is_header = |key: &String| HeaderValue::from_str(key).is_ok();
        if !fields.is_empty() || !key.as_ref().is_none_or(is_header) {
            return Err(Error::InvalidRequest);
        }
        let is_end = |sign: char| sign == '/' || sign.is_whitespace();
        let address = address.trim_end_matches(is_end).to_owned();
        let is_permitted = |url: &Url| is_protected(url) && has_only_a_path(url);
        Url::parse(&address)
            .ok()
            .filter(is_permitted)
            .ok_or(Error::AddressNotPermitted)?;
        let endpoint = Url::parse(&format!("{address}/chat/completions"))
            .map_err(|_| Error::AddressNotPermitted)?;
        Ok(Self {
            address,
            endpoint,
            model,
            key,
        })
    }
}

/// The text without the spaces around it. `None` when it is empty, too long, or has a control sign.
fn text_of(text: &str, limit: usize) -> Option<String> {
    let text = text.trim();
    let is_usable =
        !text.is_empty() && text.chars().count() <= limit && !text.contains(char::is_control);
    is_usable.then(|| text.to_owned())
}
