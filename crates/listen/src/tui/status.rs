//! The read-only half of the screen: what is running and where things are.

use crate::vocabulary::Vocabulary;
use common::paths;
use std::path::Path;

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
/// model, which hears a dictation again too, Smart Turn, which hears when
/// a turn has ended, and Silero, which tells a voice from a noise.
pub fn models() -> Vec<(&'static str, bool)> {
    models_in(&paths::cache_dir())
}

fn models_in(models: &Path) -> Vec<(&'static str, bool)> {
    vec![
        ("Parakeet Ultra", crate::models::present(models)),
        ("Smart Turn", crate::models::smart_turn_present(models)),
        ("Silero VAD", crate::models::silero_present(models)),
    ]
}

/// Where listen's files are, and whether the models are whole. What the
/// daemon reports of listen is the binary's to ask, on its own socket:
/// `daemon` is left `None`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_is_listed_by_whether_it_is_whole() {
        let models = tempfile::tempdir().unwrap();
        assert_eq!(
            models_in(models.path()),
            [
                ("Parakeet Ultra", false),
                ("Smart Turn", false),
                ("Silero VAD", false)
            ]
        );
        let pin = crate::models::smart_turn();
        let marker = models
            .path()
            .join(pin.dir)
            .join(pin.files.last().unwrap().0);
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        std::fs::write(marker, b"whole").unwrap();
        assert_eq!(
            models_in(models.path()),
            [
                ("Parakeet Ultra", false),
                ("Smart Turn", true),
                ("Silero VAD", false)
            ]
        );
    }
}
