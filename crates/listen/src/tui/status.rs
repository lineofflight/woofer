//! The read-only half of the screen: what is running and where things are.

use crate::{engine, vocabulary::Vocabulary};
use common::paths;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// What the daemon reports of listen: its state, then a line each
    /// under it; `None` when nothing answers.
    pub daemon: Option<Vec<String>>,
    pub config_file: String,
    pub vocabulary_file: String,
    pub terms: usize,
    pub models: Vec<(&'static str, bool)>,
}

/// What listen hears with, by name, and whether it is whole: the one
/// model, which hears a dictation again too.
pub fn models() -> Vec<(&'static str, bool)> {
    let (sub, marker) = engine::model();
    let whole = paths::cache_dir().join(sub).join(marker).exists();
    vec![("Parakeet Ultra", whole)]
}

/// Where listen's files are, and whether the model is whole. What the daemon reports of listen is the binary's to ask, on
/// its own socket: `daemon` is left `None`.
pub fn gather() -> Status {
    let daemon = None;
    let vocabulary_file = paths::vocabulary_file();
    let vocabulary = Vocabulary::load(&vocabulary_file);
    let mut terms: Vec<&str> = vocabulary.rules().iter().map(|r| r.term.as_str()).collect();
    terms.sort_unstable();
    terms.dedup();
    Status {
        daemon,
        config_file: paths::config_file().display().to_string(),
        vocabulary_file: vocabulary_file.display().to_string(),
        terms: terms.len(),
        models: models(),
    }
}
