//! Pocket's packs, one per language, as say speaks through them, each
//! pinned file by file (`lineofflight_files` and `kyutai_files`, by
//! `scripts/pin-models.py`), of Kyutai's newer models: lineofflight's
//! Core ML conversion (`lineofflight/pocket-tts-coreml`), made with
//! FluidInference's recipe, under `v2.1/<pack>/` the four models and the
//! constants, and a state file per voice; Mimi's initial state at the
//! root, which every pack shares.
//!
//! A voice is a state of the model its pack is: the pack's own file where
//! it has one, else Kyutai's (`kyutai/pocket-tts-without-voice-cloning`),
//! the same file, kept as `voices/<pack>/<voice>.safetensors` beside the
//! packs. The cache mirrors each repository's paths under its directory.

use super::{kyutai_files, lineofflight_files};
use crate::language::Language;
use crate::models::ModelFile;
use crate::voices;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// A file's pin: `(path, sha256, size)`.
type Pin = (&'static str, &'static str, u64);

/// A repository say fetches files from: at a revision, into a directory
/// of the cache, each file pinned.
struct Source {
    repo: &'static str,
    revision: &'static str,
    dir: &'static str,
    /// Its pins, in a table or more.
    tables: &'static [&'static [Pin]],
}

impl Source {
    /// Every file pinned.
    fn files(&self) -> impl Iterator<Item = &'static Pin> {
        self.tables.iter().flat_map(|table| table.iter())
    }

    /// The pin of the file at `path`, if it is one.
    fn pin(&self, path: &str) -> Option<&'static Pin> {
        self.files().find(|(p, ..)| *p == path)
    }
}

/// lineofflight's Core ML repository as squashed to one commit, tagged
/// `2026-11`: the packs as uploaded.
pub const LINEOFFLIGHT_REVISION: &str = "f056529a59b35950bfb67750b7e6a021e9db8376";
/// lineofflight's Core ML packs' directory in the cache.
pub const LINEOFFLIGHT_DIR: &str = "pocket-tts-coreml-lineofflight";

/// lineofflight's Core ML packs.
static COREML: Source = Source {
    repo: "lineofflight/pocket-tts-coreml",
    revision: LINEOFFLIGHT_REVISION,
    dir: LINEOFFLIGHT_DIR,
    tables: &[lineofflight_files::COREML],
};
/// Kyutai's states of the voices, a set for each model: pinned from its
/// repository, and for the models Task 4b-iii converted from the copy it
/// fetched. Kept beside the pack that reads them, not under a directory
/// of its own.
static KYUTAI: Source = Source {
    repo: "kyutai/pocket-tts-without-voice-cloning",
    revision: "a7056f505a4a8ca72d8b5fb1440071d6f1a35739",
    dir: "",
    tables: &[kyutai_files::VOICES, lineofflight_files::VOICES],
};

/// A language's pack: its repository, and its directory there, which is
/// the model's in Kyutai's.
struct Pack {
    source: &'static Source,
    dir: &'static str,
}

/// Kyutai's model `dir`: lineofflight's pack of it.
const fn lineofflight(dir: &'static str) -> Pack {
    Pack {
        source: &COREML,
        dir,
    }
}

/// The pack each language is spoken from: the one table to change to
/// speak a language from another. Each is Kyutai's newer model of it,
/// English's of 2026-10 and the others' with 6 layers, which hold the
/// round trips at least as well as FluidInference's conversions of its
/// April models did, and Spanish and Portuguese where those broke.
static PACKS: [(Language, Pack); 7] = [
    (Language::English, lineofflight("english_2026-10")),
    (Language::French, lineofflight("french")),
    (Language::German, lineofflight("german")),
    (Language::Spanish, lineofflight("spanish")),
    (Language::Portuguese, lineofflight("portuguese")),
    (Language::Italian, lineofflight("italian")),
    (Language::Dutch, lineofflight("dutch")),
];

/// A pack's models, in the order a frame runs them: the text into the KV
/// cache, the transformer a step, the flow to a latent, Mimi to audio.
pub const MODELS: [&str; 4] = [
    "cond_prefill_ane.mlmodelc",
    "flowlm_step_ane.mlmodelc",
    "flow_decoder_fused.mlmodelc",
    "mimi_decoder.mlmodelc",
];
/// A pack's constants, in its `constants_bin`.
const CONSTANTS: [&str; 3] = ["tokenizer.model", "text_embed_table.bin", "bos_emb.bin"];
/// Mimi's initial state, a file a tensor; one that is missing is zeros.
pub const MIMI_STATE: &str = "constants_bin/mimi_init_state";
/// Where a pack keeps its tokenizer, in its directory.
pub const TOKENIZER: &str = "constants_bin/tokenizer.model";
/// What runs the packs, as the log names it.
pub const ENGINE: &str = "Core ML";

/// `language`'s pack, if Pocket speaks it.
fn pack_of(language: Language) -> Option<&'static Pack> {
    let (_, pack) = PACKS.iter().find(|(l, _)| *l == language)?;
    Some(pack)
}

/// The name of `language`'s pack, its directory's, if Pocket speaks it:
/// `english_2026-10`, `french`... A user's voice keeps its state for each
/// pack in a file of this name.
pub fn pack_name(language: Language) -> Option<&'static str> {
    pack_of(language).map(|pack| pack.dir)
}

/// `pack`'s directory in its repository.
fn path(pack: &Pack) -> String {
    format!("v2.1/{}", pack.dir)
}

/// Where `language`'s pack is under `cache`, if Pocket speaks it.
pub fn dir(cache: &Path, language: Language) -> Option<PathBuf> {
    let pack = pack_of(language)?;
    Some(cache.join(pack.source.dir).join(path(pack)))
}

/// Every file of `language`'s pack but its voices: its models and
/// constants, and Mimi's initial state. None for a language without one.
pub fn pack(language: Language) -> Vec<ModelFile> {
    let Some(pack) = pack_of(language) else {
        return Vec::new();
    };
    let root = format!("{}/", path(pack));
    let source = pack.source;
    source
        .files()
        .filter(|(path, ..)| {
            path.starts_with(&format!("{MIMI_STATE}/"))
                || path.strip_prefix(&root).is_some_and(|rest| {
                    MODELS.iter().any(|m| rest.starts_with(&format!("{m}/")))
                        || CONSTANTS
                            .iter()
                            .any(|c| rest == format!("constants_bin/{c}"))
                })
        })
        .map(|row| {
            file(
                source,
                shown(language),
                row,
                &format!("{}/{}", source.dir, row.0),
            )
        })
        .collect()
}

/// `voice`'s state for `language`'s pack, if one is pinned: the pack's
/// own, in its constants, or Kyutai's for its model.
pub fn voice_file(language: Language, voice: &str) -> Result<ModelFile> {
    let found = pack_of(language).and_then(|pack| {
        let own = format!("v2.1/{}/constants_bin/{voice}.safetensors", pack.dir);
        if let Some(row) = pack.source.pin(&own) {
            let cached = format!("{}/{own}", pack.source.dir);
            return Some(file(pack.source, "voice", row, &cached));
        }
        let path = format!("languages/{}/embeddings/{voice}.safetensors", pack.dir);
        let row = KYUTAI.pin(&path)?;
        let cached = format!(
            "{}/voices/{}/{voice}.safetensors",
            pack.source.dir, pack.dir
        );
        Some(file(&KYUTAI, "voice", row, &cached))
    });
    found.with_context(|| format!("{voice} is not a voice of the {} pack", language.name()))
}

/// Every file say needs to speak `language` in `voice`: for one of the
/// user's own, which comes from its folder, the default voice's state,
/// which speaks a language it has none of.
pub fn required(language: Language, voice: &str) -> Result<Vec<ModelFile>> {
    let voice = match voices::find(voice) {
        Some(own) if voices::is_own(own) => voices::DEFAULT,
        _ => voice,
    };
    let mut files = pack(language);
    files.push(voice_file(language, voice)?);
    Ok(files)
}

/// The name `woofer models` and the Status tab show a pack by.
fn shown(language: Language) -> &'static str {
    match language {
        Language::English => "Pocket TTS, English",
        Language::French => "Pocket TTS, French",
        Language::German => "Pocket TTS, German",
        Language::Spanish => "Pocket TTS, Spanish",
        Language::Portuguese => "Pocket TTS, Portuguese",
        Language::Italian => "Pocket TTS, Italian",
        Language::Dutch => "Pocket TTS, Dutch",
    }
}

/// The pinned file `path` of `source`, cached at `cached`.
fn file(
    source: &Source,
    name: &'static str,
    &(path, sha256, size): &Pin,
    cached: &str,
) -> ModelFile {
    ModelFile {
        name,
        file: cached.to_string().into(),
        url: format!(
            "https://huggingface.co/{}/resolve/{}/{path}",
            source.repo, source.revision
        )
        .into(),
        sha256,
        min_bytes: size,
    }
}

/// Whether every one of `files` is in `cache`.
pub fn all_in(cache: &Path, files: &[ModelFile]) -> bool {
    files.iter().all(|f| cache.join(f.file.as_ref()).is_file())
}

/// Whether `language`'s pack and `voice` are in `cache`, not checked
/// against their pins: a download is.
pub fn present(cache: &Path, language: Language, voice: &str) -> bool {
    required(language, voice).is_ok_and(|files| all_in(cache, &files))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the pack table says, language by language.
    #[test]
    fn each_language_is_spoken_from_its_pack() {
        let table: Vec<_> = Language::ALL
            .into_iter()
            .map(|l| (l, pack_of(l).map(|pack| (pack.source.repo, pack.dir))))
            .collect();
        let ours = |dir| Some(("lineofflight/pocket-tts-coreml", dir));
        use Language::*;
        assert_eq!(
            table,
            [
                (English, ours("english_2026-10")),
                (French, ours("french")),
                (German, ours("german")),
                (Spanish, ours("spanish")),
                (Portuguese, ours("portuguese")),
                (Italian, ours("italian")),
                (Dutch, ours("dutch")),
            ]
        );
    }

    #[test]
    fn every_language_say_offers_has_a_pack() {
        for language in Language::ALL {
            assert_eq!(
                pack_of(language).is_some(),
                language.ready(),
                "{language:?}"
            );
        }
    }

    #[test]
    fn dutch_comes_from_lineofflight_s_repository() {
        let coreml = pack(Language::Dutch);
        assert!(coreml.iter().all(|f| {
            f.file.starts_with("pocket-tts-coreml-lineofflight/")
                && f.url.starts_with(&format!(
                    "https://huggingface.co/lineofflight/pocket-tts-coreml/resolve/{LINEOFFLIGHT_REVISION}/"
                ))
        }));
        let model =
            "pocket-tts-coreml-lineofflight/v2.1/dutch/flowlm_step_ane.mlmodelc/weights/weight.bin";
        assert!(coreml.iter().any(|f| f.file == model), "{model}");
        let state = coreml
            .iter()
            .filter(|f| {
                f.file
                    .starts_with(&format!("{LINEOFFLIGHT_DIR}/{MIMI_STATE}/"))
            })
            .count();
        assert_eq!(
            state, 26,
            "its own Mimi state, the same as FluidInference's"
        );
        let daan = voice_file(Language::Dutch, "daan").unwrap();
        assert_eq!(
            daan.file,
            "pocket-tts-coreml-lineofflight/v2.1/dutch/constants_bin/daan.safetensors"
        );
        assert_eq!(
            daan.sha256,
            "be6b053e504c8345a9832c1e3676f539304a2921c416b7140ec5ebb5f95016c4"
        );
        assert!(coreml.iter().all(|f| f.name == "Pocket TTS, Dutch"));
    }

    /// Kyutai's 6-layer Spanish, Portuguese, German and Italian, converted
    /// in Task 4b-iii: each pack from lineofflight's repository, its
    /// measuring voice the pack's own state.
    #[test]
    fn spanish_portuguese_german_and_italian_come_from_lineofflight_s_repository() {
        for (language, dir, voice, state) in [
            (
                Language::Spanish,
                "spanish",
                "lola",
                "967b8f08639345ff5ad1a912a5542fe421518c3f80b87d52078c6726348ab1e7",
            ),
            (
                Language::Portuguese,
                "portuguese",
                "charles",
                "26654297467c0a3541a37c8e64be9cbad7a78d86bc8f8b51e58874e7eecfd800",
            ),
            (
                Language::German,
                "german",
                "juergen",
                "65104a25b2aa797c50b2cee555cb75deb6abba10169168b95857227a054126d1",
            ),
            (
                Language::Italian,
                "italian",
                "giovanni",
                "5cede7852c7076f611750e4a8d3c95d19c6386852abc55940b3279f775fc5f9b",
            ),
        ] {
            let coreml = pack(language);
            assert!(
                coreml.iter().all(|f| {
                    f.file.starts_with("pocket-tts-coreml-lineofflight/")
                        && f.url.starts_with(&format!(
                            "https://huggingface.co/lineofflight/pocket-tts-coreml/resolve/{LINEOFFLIGHT_REVISION}/"
                        ))
                }),
                "{language:?}"
            );
            let model = format!(
                "pocket-tts-coreml-lineofflight/v2.1/{dir}/flowlm_step_ane.mlmodelc/weights/weight.bin"
            );
            assert!(coreml.iter().any(|f| f.file == model), "{model}");
            let own = voice_file(language, voice).unwrap();
            assert_eq!(
                own.file,
                format!(
                    "pocket-tts-coreml-lineofflight/v2.1/{dir}/constants_bin/{voice}.safetensors"
                )
            );
            assert_eq!(own.sha256, state, "{language:?}");
        }
    }

    /// The voices cloned from Kokoro's, offered until November 2026, have
    /// no state in any pack now, by their ids or by Kokoro's names.
    #[test]
    fn no_voice_cloned_from_kokoro_s_is_fetched() {
        for language in Language::offered() {
            for voice in ["emma", "heart", "siwis", "sara", "bf_emma", "af_heart"] {
                assert!(
                    voice_file(language, voice).is_err(),
                    "{voice} in {language:?}"
                );
            }
        }
    }

    /// The single commit lineofflight's repository was squashed to,
    /// tagged `2026-11`.
    #[test]
    fn lineofflight_s_revision_is_its_squashed_commit() {
        assert_eq!(
            LINEOFFLIGHT_REVISION,
            "f056529a59b35950bfb67750b7e6a021e9db8376"
        );
        assert_eq!(LINEOFFLIGHT_DIR, "pocket-tts-coreml-lineofflight");
    }

    #[test]
    fn a_pack_is_its_models_constants_and_mimi_state() {
        for language in Language::ALL {
            let files = pack(language);
            let Some(pack) = pack_of(language) else {
                assert!(files.is_empty(), "{language:?}");
                continue;
            };
            let (dir, name) = (pack.source.dir, pack.dir);
            for model in MODELS {
                for part in ["coremldata.bin", "model.mil", "weights/weight.bin"] {
                    let path = format!("{dir}/v2.1/{name}/{model}/{part}");
                    assert!(files.iter().any(|f| f.file == path), "{path}");
                }
            }
            for constant in CONSTANTS {
                let path = format!("{dir}/v2.1/{name}/constants_bin/{constant}");
                assert!(files.iter().any(|f| f.file == path), "{path}");
            }
            let tokenizer = format!("{dir}/v2.1/{name}/{TOKENIZER}");
            assert!(files.iter().any(|f| f.file == tokenizer), "{tokenizer}");
            let state = files
                .iter()
                .filter(|f| f.file.starts_with(&format!("{dir}/{MIMI_STATE}/")))
                .count();
            assert_eq!(state, 26, "{language:?}");
            assert!(
                !files.iter().any(|f| f.file.ends_with(".safetensors")),
                "voices are fetched on their own"
            );
            assert!(files.iter().all(|f| f.name == shown(language)));
            assert!(files.iter().all(|f| {
                f.url
                    .contains(&format!("/resolve/{}/", pack.source.revision))
            }));
        }
    }

    #[test]
    fn every_voice_is_pinned_in_every_pack() {
        for language in Language::offered() {
            for voice in ["charles", "alba", "juergen", "estelle", "giovanni"] {
                let file = voice_file(language, voice).unwrap();
                assert_eq!(file.sha256.len(), 64);
                assert!(file.min_bytes > 1_000_000, "{voice}: {}", file.min_bytes);
            }
            assert!(voice_file(language, "cosette").is_err(), "not CC BY or CC0");
            assert!(voice_file(language, "../english/x").is_err());
        }
        let charles = voice_file(Language::English, "charles").unwrap();
        assert_eq!(
            charles.file,
            "pocket-tts-coreml-lineofflight/v2.1/english_2026-10/constants_bin/charles.safetensors"
        );
        assert_eq!(charles.name, "voice");
    }

    /// Kyutai made daan's states for its newer models, every pack's: a
    /// pack without his state, English's, takes Kyutai's.
    #[test]
    fn daan_speaks_every_language() {
        let speaks: Vec<_> = Language::offered()
            .filter(|&l| voice_file(l, "daan").is_ok())
            .collect();
        assert_eq!(speaks, Language::ALL);
        let english = voice_file(Language::English, "daan").unwrap();
        assert_eq!(
            english.file,
            "pocket-tts-coreml-lineofflight/voices/english_2026-10/daan.safetensors"
        );
        assert_eq!(
            english.url,
            "https://huggingface.co/kyutai/pocket-tts-without-voice-cloning/resolve/a7056f505a4a8ca72d8b5fb1440071d6f1a35739/languages/english_2026-10/embeddings/daan.safetensors"
        );
        let german = voice_file(Language::German, "daan").unwrap();
        assert_eq!(
            german.file,
            "pocket-tts-coreml-lineofflight/v2.1/german/constants_bin/daan.safetensors"
        );
    }

    #[test]
    fn a_pack_is_present_once_every_file_is() {
        let cache = tempfile::tempdir().unwrap();
        assert!(!present(cache.path(), Language::German, "juergen"));
        for f in required(Language::German, "juergen").unwrap() {
            let path = cache.path().join(f.file.as_ref());
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        assert!(present(cache.path(), Language::German, "juergen"));
        assert!(!present(cache.path(), Language::German, "charles"));
        assert!(!present(cache.path(), Language::English, "juergen"));
        assert_eq!(
            dir(cache.path(), Language::German).unwrap(),
            cache
                .path()
                .join("pocket-tts-coreml-lineofflight/v2.1/german")
        );
        assert_eq!(
            dir(cache.path(), Language::Dutch).unwrap(),
            cache
                .path()
                .join("pocket-tts-coreml-lineofflight/v2.1/dutch")
        );
    }

    /// As a user's voice keeps its state for each, in its folder.
    #[test]
    fn a_pack_is_named_by_its_directory() {
        let names: Vec<_> = Language::ALL
            .into_iter()
            .map(|l| pack_name(l).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "english_2026-10",
                "french",
                "german",
                "spanish",
                "portuguese",
                "italian",
                "dutch"
            ]
        );
    }

    /// A user's voice comes from its folder; the default voice's state is
    /// what speaks a language it has none of.
    #[test]
    fn a_user_voice_needs_its_pack_and_the_default_voice() {
        let voices = tempfile::tempdir().unwrap();
        std::fs::create_dir(voices.path().join("required-me")).unwrap();
        assert_eq!(crate::voices::scan(voices.path()), 1);
        let files = |voice| -> Vec<_> {
            required(Language::German, voice)
                .unwrap()
                .into_iter()
                .map(|f| f.file)
                .collect()
        };
        assert_eq!(files("required-me"), files("charles"));
        assert!(required(Language::German, "cosette").is_err());
    }
}
