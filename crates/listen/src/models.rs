//! Fetching a model from Hugging Face, pinned to a revision
//! and to each file's sha256, with `curl`, which every Mac has. A file already there is kept; a download lands under a
//! `.part` name first, so an interrupted one is never taken for whole, and
//! takes its own name only once it matches its pin.

use crate::{engine, silero, smart_turn};
use anyhow::{Context, Result};
use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

/// Where the models are.
const HUB: &str = "https://huggingface.co";

/// A model as pinned: its repository, the revision its files were hashed
/// at, the directory it goes in under the models directory, and each
/// file's path, sha256 and size.
pub struct Pin {
    pub repo: &'static str,
    pub revision: &'static str,
    pub dir: &'static str,
    pub files: &'static [(&'static str, &'static str, u64)],
}

/// Parakeet Ultra, Moondream's post-trained Parakeet TDT v3, as
/// FluidInference converted it for Core ML: v3's preprocessor and
/// vocabulary, Ultra's prediction network, and `JointDecisionv3`, the
/// joint with the top 64 tokens the vocabulary is scored by
/// (`engine::bias`). It hears every language, and a dictation
/// again with the same encoder, whose weights come last.
#[rustfmt::skip]
const ULTRA: Pin = Pin {
    repo: "FluidInference/parakeet-ultra-coreml",
    revision: "95eaa59a39d4394f047a4dc5cce480388a60d1b6",
    dir: engine::ultra::DIR,
    files: &[
        ("Preprocessor.mlmodelc/analytics/coremldata.bin", "c9beeb989c8d66f8be11df59bc6df277ec76cee404f6865b46243835ef562f6d", 243),
        ("Preprocessor.mlmodelc/coremldata.bin", "dbde3f2300842c1fd51ef3ff948a0bcffe65ffd2dca10707f2509f32c1d65b1d", 486),
        ("Preprocessor.mlmodelc/metadata.json", "2a98699e22d279dd37fa1d238aeb1c6db1df0d6fad687775324157689d8f3acf", 2_841),
        ("Preprocessor.mlmodelc/model.mil", "4b8518a956450fec57f06c2a21bdffc26973f7f1fa6842fb38fe917f896b6b93", 28_181),
        ("Preprocessor.mlmodelc/weights/weight.bin", "129b76e3aeafa8afa3ea76d995b964b145fe83700d579f6ff42c4c38fa0968ea", 491_072),
        ("Decoder.mlmodelc/analytics/coremldata.bin", "fe92b6cfaa012abd5248c0bc877832f19807015abffc60d87b8ccc8ccb48b3b5", 243),
        ("Decoder.mlmodelc/coremldata.bin", "3b06e66768f0df7e21795f50e2b29300e33eeb1a2579dc42c695279c2d308497", 560),
        ("Decoder.mlmodelc/model.mil", "956f600207f88396017ca5c96cfa3acd5bfee60835a5b44b762e033a8fb28955", 13_110),
        ("Decoder.mlmodelc/weights/weight.bin", "02a0d219f281b9665bc10c8768649403b2eebbbf4b44c627041d948e0de11bb4", 23_604_992),
        ("JointDecisionv3.mlmodelc/analytics/coremldata.bin", "68d38ca646aebafa7a9329e2efda50f5767c49e89fdb5f77f212072bb66f97c4", 243),
        ("JointDecisionv3.mlmodelc/coremldata.bin", "5e3af5a4ce686f6c237cadbd9284e10d333bc0e1546633cd0e430e6194044bc4", 592),
        ("JointDecisionv3.mlmodelc/model.mil", "791b3c3cf3eb2079c84623fc880f6bba008d1366e5f8b03e9a8ed8bd4d7194a0", 11_777),
        ("JointDecisionv3.mlmodelc/weights/weight.bin", "3f310b85b82341c53ec383025ab094a4e462ee1c592e1ad7c6bfe39cff66ca25", 12_642_764),
        ("parakeet_v3_vocab.json", "7ec60e05f1b24480736ec0eed40900f4626bce1fa9a60fd700ec7e2a59198735", 151_122),
        ("Encoder.mlmodelc/analytics/coremldata.bin", "d87101d824d6723cf95304da33755c3c60e762663b9ef2b0c4bd0aa166a09a0d", 243),
        ("Encoder.mlmodelc/coremldata.bin", "397a84a4062f563cbc5f56077c674f09a61d85be5090f61d2f1932afb92ac0fe", 514),
        ("Encoder.mlmodelc/model.mil", "f5d601568a4171d99a314c0fe3f6bc67715da2623732a3fb566e050ea83e5848", 1_002_653),
        ("Encoder.mlmodelc/weights/weight.bin", "315ba01f33cadbf601d43ac7f5c86208b7aa75fdaa34705c9869d5abe3521c9b", 594_211_328),
    ],
};

/// Smart Turn v3.2, Pipecat's turn model, converted for Core ML by
/// `scripts/smart-turn.sh`: it hears whether a turn has ended. Its weights
/// come last.
#[rustfmt::skip]
const SMART_TURN: Pin = Pin {
    repo: "lineofflight/smart-turn-v3-coreml",
    revision: "24957723f1cb444d9b15e760f27ab291330a4515",
    dir: smart_turn::DIR,
    files: &[
        ("SmartTurn.mlmodelc/analytics/coremldata.bin", "6e307f00e3785a3598db87885ae311fc606139052b87a165cf07b560203fbb2f", 243),
        ("SmartTurn.mlmodelc/coremldata.bin", "5455b38f1ebfe603bb93fd205e8e8c03fe4272da0867ddd8786a16161fcd3219", 457),
        ("SmartTurn.mlmodelc/model.mil", "008fd897a2e05f01af02b18471b5663bfbab5fd5934ad17d73483799a29ca69e", 56_530),
        ("SmartTurn.mlmodelc/weights/weight.bin", "ca6423c1f37306dd36684b83404abee95bc04b8e9c5b8b92434da915c70b247d", 32_008_128),
    ],
};

/// Silero VAD v5, as converted to MLX's safetensors: whether a sound is a
/// voice, before live mode starts a turn.
#[rustfmt::skip]
const SILERO: Pin = Pin {
    repo: "aufklarer/Silero-VAD-v5-MLX",
    revision: "01edc8ef8265d8f0039910ce471d26eed0b804db",
    dir: silero::DIR,
    files: &[
        (silero::MODEL, "704e4211eab4177b88dd7f2f0746f53cc737d49711d34c4a34d00950bb78201b", 1_237_580),
    ],
};

/// The model listen hears with: Parakeet Ultra, which hears every
/// language, and a dictation again too.
pub fn pin() -> &'static Pin {
    &ULTRA
}

/// Smart Turn, which hears from the voice when a turn has ended.
pub fn smart_turn() -> &'static Pin {
    &SMART_TURN
}

/// Silero VAD, which tells a voice from a noise.
pub fn silero() -> &'static Pin {
    &SILERO
}

/// Whether `pin` is whole in `models`: its last file is there.
fn whole(models: &Path, pin: &Pin) -> bool {
    pin.files
        .last()
        .is_some_and(|last| models.join(pin.dir).join(last.0).exists())
}

/// Whether the model is whole in `models`; listen runs without Smart
/// Turn and Silero.
pub fn present(models: &Path) -> bool {
    whole(models, pin())
}

/// Whether Smart Turn is whole in `models`.
pub fn smart_turn_present(models: &Path) -> bool {
    whole(models, smart_turn())
}

/// Whether Silero is whole in `models`.
pub fn silero_present(models: &Path) -> bool {
    whole(models, silero())
}

/// Fetch the model, Smart Turn and Silero unless they are already whole.
/// listen can't run without the model; without the others it can, so
/// failing to fetch those is only warned of.
pub fn ensure(models: &Path) -> Result<()> {
    ensure_from(HUB, models, pin(), &[smart_turn(), silero()])
}

fn ensure_from(hub: &str, models: &Path, ear: &Pin, extras: &[&Pin]) -> Result<()> {
    let bytes = missing(models, &[&[ear], extras].concat());
    if bytes == 0 {
        return Ok(());
    }
    println!(
        "fetching dictation's models first, once: about {}",
        about(bytes)
    );
    if !whole(models, ear) {
        fetch_pin(hub, models, ear)?;
    }
    fetch_extras(hub, models, extras);
    Ok(())
}

/// How many bytes of `pins` are to be fetched into `models`.
fn missing(models: &Path, pins: &[&Pin]) -> u64 {
    let gone = pins.iter().filter(|pin| !whole(models, pin));
    gone.flat_map(|pin| pin.files).map(|f| f.2).sum()
}

/// `bytes` as a person would round them: to the nearest 10 MB.
fn about(bytes: u64) -> String {
    let tens = (bytes as f64 / 10_000_000.0).round().max(1.0);
    format!("{} MB", tens as u64 * 10)
}

/// Fetch whatever is missing of the model into `models`, and Smart Turn
/// and Silero, warning if those can't be fetched, as `ensure` does.
pub fn fetch(models: &Path) -> Result<()> {
    fetch_from(HUB, models, pin(), &[smart_turn(), silero()])
}

fn fetch_from(hub: &str, models: &Path, ear: &Pin, extras: &[&Pin]) -> Result<()> {
    fetch_pin(hub, models, ear)?;
    fetch_extras(hub, models, extras);
    Ok(())
}

/// Fetch each of `extras` unless it is already whole. Without Smart Turn a
/// pause and the words alone end a turn, and without Silero loudness alone
/// starts one in live mode, so failing is no error.
fn fetch_extras(hub: &str, models: &Path, extras: &[&Pin]) {
    for extra in extras.iter().filter(|extra| !whole(models, extra)) {
        if let Err(e) = fetch_pin(hub, models, extra) {
            let repo = extra.repo;
            tracing::warn!("{repo} not fetched, so dictation goes on without it: {e:#}");
        }
    }
}

/// Fetch whatever is missing of `pin` into `models`, saying where it is
/// if anything was.
fn fetch_pin(hub: &str, models: &Path, pin: &Pin) -> Result<()> {
    let dir = models.join(pin.dir);
    let mut fetched = false;
    for &(file, sha256, bytes) in pin.files {
        let out = dir.join(file);
        if out.metadata().is_ok_and(|m| m.len() > 0) {
            continue;
        }
        println!("fetching {file}");
        let url = format!("{hub}/{}/resolve/{}/{file}", pin.repo, pin.revision);
        download(&url, &out, sha256, bytes)?;
        fetched = true;
    }
    if fetched {
        println!("the model is in {}", dir.display());
    }
    Ok(())
}

/// Fetch `url` to `out` by way of a `.part` file, which takes `out`'s name
/// only once it has `bytes` and hashes to `sha256`; otherwise it is
/// removed.
fn download(url: &str, out: &Path, sha256: &str, bytes: u64) -> Result<()> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = out.with_extension(format!(
        "{}part",
        out.extension()
            .map(|e| format!("{}.", e.to_string_lossy()))
            .unwrap_or_default()
    ));
    // A progress bar for a person watching; quiet in a log.
    let progress = if std::io::stderr().is_terminal() {
        "--progress-bar"
    } else {
        "-sS"
    };
    let status = Command::new("curl")
        .args(["-fL", "--retry", "3", progress])
        // A network that doesn't answer, or stalls, can't hold dictation up
        // for what it runs without.
        .args(["--connect-timeout", "10", "--speed-time", "30", "-o"])
        .arg(&part)
        .arg(url)
        .status()
        .context("running curl")?;
    if !status.success() {
        let _ = std::fs::remove_file(&part);
        anyhow::bail!("could not fetch {url}");
    }
    if let Err(e) = common::verify::verify(&part, sha256, bytes) {
        let _ = std::fs::remove_file(&part);
        return Err(e.context(format!("{url} is not the file pinned")));
    }
    std::fs::rename(&part, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_pinned_by_its_sha256_and_size() {
        for pin in [pin(), smart_turn(), silero()] {
            assert_eq!(pin.revision.len(), 40, "{}", pin.repo);
            for &(path, sha256, bytes) in pin.files {
                assert_eq!(sha256.len(), 64, "{path}");
                assert!(sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{path}");
                assert!(bytes > 0, "{path}");
            }
        }
    }

    /// `present` looks for one file, so it is the one fetched last.
    #[test]
    fn the_file_that_marks_the_model_whole_comes_last() {
        let (dir, marker) = engine::model();
        assert_eq!(pin().dir, dir);
        assert_eq!(pin().files.last().unwrap().0, marker);
        let models = tempfile::tempdir().unwrap();
        assert!(!present(models.path()));
        let whole = models.path().join(dir).join(marker);
        std::fs::create_dir_all(whole.parent().unwrap()).unwrap();
        std::fs::write(&whole, b"whole").unwrap();
        assert!(present(models.path()));
    }

    /// Smart Turn is the one `smart_turn` loads, its weights last.
    #[test]
    fn smart_turn_is_pinned_with_its_weights_last() {
        let pin = smart_turn();
        assert_eq!(pin.repo, "lineofflight/smart-turn-v3-coreml");
        assert_eq!(pin.dir, crate::smart_turn::DIR);
        let files: Vec<&str> = pin.files.iter().map(|f| f.0).collect();
        let want = [
            "analytics/coremldata.bin",
            "coremldata.bin",
            "model.mil",
            "weights/weight.bin",
        ]
        .map(|file| format!("{}/{file}", crate::smart_turn::MODEL));
        assert_eq!(files, want);
    }

    /// Dictation runs without Smart Turn, so `present` asks only for
    /// Ultra, and Smart Turn is asked for apart.
    #[test]
    fn smart_turn_has_no_say_in_whether_the_model_is_present() {
        let models = tempfile::tempdir().unwrap();
        put(models.path(), smart_turn());
        assert!(smart_turn_present(models.path()));
        assert!(!present(models.path()));

        let models = tempfile::tempdir().unwrap();
        put(models.path(), pin());
        assert!(present(models.path()));
        assert!(!smart_turn_present(models.path()));
    }

    /// sha256("hello")
    const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    /// Two models small enough to fetch from a directory.
    const EAR: Pin = Pin {
        repo: "test/ear",
        revision: "1",
        dir: "ear",
        files: &[("a/model.mil", HELLO, 5), ("a/weight.bin", HELLO, 5)],
    };
    const TURN: Pin = Pin {
        repo: "test/turn",
        revision: "2",
        dir: "turn",
        files: &[("b/model.mil", HELLO, 5), ("b/weight.bin", HELLO, 5)],
    };

    /// `pin`'s files in `models`, each "hello".
    fn put(models: &Path, pin: &Pin) {
        for (file, ..) in pin.files {
            write(&models.join(pin.dir).join(file));
        }
    }

    fn write(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"hello").unwrap();
    }

    /// A directory laid out as Hugging Face is, holding `pins`, and its
    /// URL.
    fn hub(pins: &[&Pin]) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        for pin in pins {
            let files = dir.path().join(pin.repo).join("resolve").join(pin.revision);
            for (file, ..) in pin.files {
                write(&files.join(file));
            }
        }
        let url = format!("file://{}", dir.path().display());
        (dir, url)
    }

    /// `ensure` and `fetch`, which treat what is missing alike.
    type Get = fn(&str, &Path, &Pin, &[&Pin]) -> Result<()>;
    const BOTH: [Get; 2] = [ensure_from, fetch_from];

    #[test]
    fn smart_turn_is_fetched_with_the_model() {
        let (_hub, url) = hub(&[&EAR, &TURN]);
        for get in BOTH {
            let models = tempfile::tempdir().unwrap();
            get(&url, models.path(), &EAR, &[&TURN]).unwrap();
            assert!(whole(models.path(), &EAR));
            assert!(whole(models.path(), &TURN));
        }
    }

    /// The hub here lacks the model, so fetching it again would fail.
    #[test]
    fn smart_turn_alone_is_fetched_where_the_model_is_whole() {
        let (_hub, url) = hub(&[&TURN]);
        for get in BOTH {
            let models = tempfile::tempdir().unwrap();
            put(models.path(), &EAR);
            get(&url, models.path(), &EAR, &[&TURN]).unwrap();
            assert!(whole(models.path(), &TURN));
        }
    }

    #[test]
    fn dictation_goes_on_without_smart_turn_when_it_cannot_be_fetched() {
        let (_hub, url) = hub(&[&EAR]);
        for get in BOTH {
            let models = tempfile::tempdir().unwrap();
            get(&url, models.path(), &EAR, &[&TURN]).unwrap();
            assert!(whole(models.path(), &EAR));
            assert!(!whole(models.path(), &TURN));
        }
    }

    /// One that can't be fetched keeps no other from being.
    #[test]
    fn each_extra_is_fetched_whatever_comes_of_the_others() {
        const VOICE: Pin = Pin {
            repo: "test/voice",
            revision: "3",
            dir: "voice",
            files: &[("model.safetensors", HELLO, 5)],
        };
        let (_hub, url) = hub(&[&EAR, &VOICE]);
        for get in BOTH {
            let models = tempfile::tempdir().unwrap();
            get(&url, models.path(), &EAR, &[&TURN, &VOICE]).unwrap();
            assert!(!whole(models.path(), &TURN));
            assert!(whole(models.path(), &VOICE));
        }
    }

    #[test]
    fn a_model_that_cannot_be_fetched_is_an_error() {
        let (_hub, url) = hub(&[&TURN]);
        for get in BOTH {
            let models = tempfile::tempdir().unwrap();
            assert!(get(&url, models.path(), &EAR, &[&TURN]).is_err());
            assert!(!whole(models.path(), &EAR));
        }
    }

    /// Parakeet Ultra hears every language, fetched whole, its encoder
    /// last: the one model, which hears a dictation again with that same
    /// encoder.
    #[test]
    fn every_language_is_heard_through_parakeet_ultra() {
        assert_eq!(pin().repo, "FluidInference/parakeet-ultra-coreml");
        let encoder: Vec<&str> = ULTRA
            .files
            .iter()
            .map(|f| f.0)
            .filter(|path| path.starts_with("Encoder.mlmodelc/"))
            .collect();
        let whole = ["analytics/coremldata.bin", "coremldata.bin", "model.mil"]
            .map(|file| format!("Encoder.mlmodelc/{file}"));
        assert_eq!(encoder[..3], whole, "{encoder:?}");
        assert_eq!(encoder.len(), 4, "{encoder:?}");
    }

    #[test]
    fn the_size_said_is_of_what_is_missing() {
        let models = tempfile::tempdir().unwrap();
        let said = || about(missing(models.path(), &[pin(), smart_turn()]));
        assert_eq!(said(), "660 MB");
        put(models.path(), pin());
        assert_eq!(said(), "30 MB");
        put(models.path(), smart_turn());
        assert_eq!(missing(models.path(), &[pin(), smart_turn()]), 0);
    }

    #[test]
    fn a_model_s_size_is_said_to_the_nearest_10_mb() {
        assert_eq!(about(608_531_000), "610 MB");
        assert_eq!(about(480_204_000), "480 MB");
        assert_eq!(about(4_000_000), "10 MB");
    }

    #[test]
    fn a_download_unlike_its_pin_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        std::fs::write(&source, b"hello").unwrap();
        let path = source.to_string_lossy().replace('\\', "/");
        let url = format!(
            "file://{}{path}",
            if path.starts_with('/') { "" } else { "/" }
        );
        let out = dir.path().join("model/weights.bin");
        assert!(download(&url, &out, &"0".repeat(64), 5).is_err());
        assert!(!out.exists());
        let left: Vec<_> = std::fs::read_dir(out.parent().unwrap()).unwrap().collect();
        assert!(left.is_empty(), "nothing is left behind: {left:?}");
        download(&url, &out, HELLO, 5).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"hello");
    }
}
