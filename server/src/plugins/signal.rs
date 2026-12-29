//! Reads one Signal: checks a text against the size limit and the public schema.

use std::fmt;

use jsonschema::error::ValidationErrorKind;
use jsonschema::{ValidationError, Validator};
use serde_json::{Value, json};

const SCHEMA: &str = include_str!("../../../schemas/signal/v1/signal.schema.json");
/// 1 MiB.
const MAX_BYTES: usize = 1_048_576;

/// A report that matches the schema.
/// NOTE: without `Debug`, so that nobody writes its text to a log by mistake.
pub struct Signal(Value);

impl Signal {
    /// The fields of the schema.
    pub fn content(&self) -> &Value {
        &self.0
    }
}

/// Why a text is not a Signal. It never has text of the Signal, also not the name of an unknown field.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    TooLarge {
        size: usize,
        limit: usize,
    },
    NotJson {
        line: usize,
        column: usize,
    },
    DoesNotMatch {
        /// A JSON pointer, for example `/errors/0/frames/3/line`. It is empty for the whole Signal.
        place: String,
        /// The keyword of the schema, for example `maxLength`.
        rule: String,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { size, limit } => {
                write!(formatter, "{size} bytes, but the limit is {limit}")
            }
            Self::NotJson { line, column } => {
                write!(formatter, "no JSON at line {line}, column {column}")
            }
            Self::DoesNotMatch { place, rule } => {
                write!(formatter, "\"{place}\" does not match the rule {rule}")
            }
        }
    }
}

impl std::error::Error for Refusal {}

impl From<serde_json::Error> for Refusal {
    fn from(error: serde_json::Error) -> Self {
        Self::NotJson {
            line: error.line(),
            column: error.column(),
        }
    }
}

impl From<ValidationError<'_>> for Refusal {
    /// NOTE: the text of the error repeats values and unknown names, so only these parts are safe.
    fn from(error: ValidationError<'_>) -> Self {
        let mut place = error.instance_path().to_string();
        if let ValidationErrorKind::Required { property } = error.kind()
            && let Some(name) = property.as_str()
        {
            place = format!("{place}/{name}");
        }
        Self::DoesNotMatch {
            place,
            rule: error.kind().keyword().to_owned(),
        }
    }
}

/// The checks of the Signal format. Build them one time, because this reads the whole schema.
pub struct SignalFormat {
    version: Validator,
    whole: Validator,
}

impl SignalFormat {
    /// Fails only when the schema in the program is broken.
    pub fn new() -> Result<Self, ValidationError<'static>> {
        let schema: Value = serde_json::from_str(SCHEMA)
            .map_err(|error| ValidationError::schema(error.to_string()))?;
        let version = &schema["properties"]["format_version"];
        // Formats are only notes in this draft, so without this option each time and address passes.
        let options = jsonschema::draft202012::options().should_validate_formats(true);
        Ok(Self {
            version: options.build(&json!({"properties": {"format_version": version}}))?,
            whole: options.build(&schema)?,
        })
    }

    /// Gives the Signal, or the reason why it is none. The reason is also in the log.
    pub fn read(&self, text: &[u8]) -> Result<Signal, Refusal> {
        let result = self.check(text);
        if let Err(refusal) = &result {
            tracing::warn!(reason = %refusal, "a Signal was refused");
        }
        result
    }

    fn check(&self, text: &[u8]) -> Result<Signal, Refusal> {
        if text.len() > MAX_BYTES {
            return Err(Refusal::TooLarge {
                size: text.len(),
                limit: MAX_BYTES,
            });
        }
        let content = serde_json::from_slice(text)?;
        // First, so that a later version is refused by its number and not by its new field.
        self.version.validate(&content)?;
        self.whole.validate(&content)?;
        Ok(Signal(content))
    }
}
