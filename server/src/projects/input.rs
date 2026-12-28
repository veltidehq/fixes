//! What a person entered for a Project, as Fixes keeps it.

use std::collections::BTreeMap;

use super::limits::ProjectLimits;
use crate::github::RepositoryName;

const NAME_LIMIT: usize = 100;

/// NOTE: maps, because a struct also accepts a list of its values.
pub type TextFields = BTreeMap<String, String>;
pub type LimitFields = BTreeMap<String, i32>;

#[derive(Debug, PartialEq)]
pub struct NewProject {
    pub name: String,
    pub repository: RepositoryName,
}

impl NewProject {
    pub fn read(mut fields: TextFields) -> Option<Self> {
        let name = fields.remove("name")?;
        let repository = fields.remove("repository")?;
        let name = name.trim();
        let repository = RepositoryName::read(repository.trim())?;
        (is_name(name) && fields.is_empty()).then(|| Self {
            name: name.to_owned(),
            repository,
        })
    }
}

/// Says whether a Project can have this name.
pub fn is_name(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= NAME_LIMIT && !text.contains(char::is_control)
}

impl ProjectLimits {
    /// Both limits, each in its range.
    pub fn read(mut fields: LimitFields) -> Option<Self> {
        let runs_at_one_time = fields.remove("runs_at_one_time")?;
        let run_time_seconds = fields.remove("run_time_seconds")?;
        let is_in_range = (1..=100).contains(&runs_at_one_time)
            && (60..=86_400).contains(&run_time_seconds)
            && run_time_seconds % 60 == 0;
        (is_in_range && fields.is_empty()).then_some(Self {
            runs_at_one_time,
            run_time_seconds,
        })
    }
}
