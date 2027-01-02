//! Silero on the test recordings: its scores against the original's, and
//! what it lets start a turn of live mode, heard 80 ms at a time as the
//! microphone gives it. Needs the weights, which `woofer models dictation
//! --fetch` fetches, in the cache or where `SILERO_MODELS` says, so
//! ignored: `cargo test --release -p listen --test silero -- --ignored
//! --nocapture`.

use common::paths;
use listen::engine::{self, SAMPLE_RATE};
use listen::live::{Onset, Ring};
use listen::silero::{Silero, VOICE};
use std::f64::consts::TAU;
use std::path::PathBuf;

/// 80 ms, as the microphone delivers it.
const PIECE: usize = SAMPLE_RATE as usize * 80 / 1000;
/// A word or a few.
const SAID: [&str; 4] = ["yes", "no", "okay", "short"];
const QUIET: f32 = -60.0;

fn load() -> Silero {
    let models = std::env::var_os("SILERO_MODELS").map_or_else(paths::cache_dir, PathBuf::from);
    Silero::load(&models).expect("Silero: run `woofer models dictation --fetch`")
}

fn said(name: &str) -> Vec<f32> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    engine::read_wav(&fixtures.join(format!("{name}.wav"))).unwrap()
}

fn ms(ms: usize) -> usize {
    ms * SAMPLE_RATE as usize / 1000
}

/// Noise at `db` dBFS, the same for the same `seed`.
fn noise(n: usize, db: f32, seed: &mut u32) -> Vec<f32> {
    let amplitude = 10f32.powf(db / 20.0) * 3f32.sqrt();
    (0..n)
        .map(|_| {
            *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            amplitude * ((*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0)
        })
        .collect()
}

/// `sound` after `before` of a room at `db`, and a second of it after.
fn in_room(sound: &[f32], before: usize, db: f32) -> Vec<f32> {
    let mut audio = noise(before + sound.len() + ms(1000), db, &mut 7);
    for (room, s) in audio[before..].iter_mut().zip(sound) {
        *room += s;
    }
    audio
}

fn top(scores: &[f32]) -> f32 {
    scores.iter().copied().fold(0.0, f32::max)
}

/// The take in which loudness alone would start a turn, the one in which
/// a voice does, and the highest score of any asked about.
fn starts(silero: &Silero, audio: &[f32]) -> (Option<usize>, Option<usize>, f32) {
    let (mut onset, mut ring) = (Onset::default(), Ring::default());
    let (mut loud, mut voice, mut highest) = (None, None, 0.0f32);
    for (take, piece) in audio.chunks(PIECE).enumerate() {
        ring.push(piece);
        if onset.push(piece) {
            loud.get_or_insert(take);
            highest = highest.max(top(&silero.scores(ring.heard())));
            if silero.voice(ring.heard()) {
                voice.get_or_insert(take);
            }
        }
    }
    (loud, voice, highest)
}

/// As Silero's own ONNX export (v5.1.2) scores them in ONNX Runtime.
#[test]
#[ignore = "needs Silero's weights"]
fn the_scores_are_silero_s() {
    let silero = load();
    let near = |got: Vec<f32>, want: &[f32]| {
        assert_eq!(got.len(), want.len());
        for (i, (got, want)) in got.iter().zip(want).enumerate() {
            assert!((got - want).abs() < 1e-4, "chunk {i}: {got}, not {want}");
        }
    };
    let chirp: Vec<f32> = (0..1600)
        .map(|i| {
            let t = f64::from(i) / f64::from(SAMPLE_RATE);
            (0.3 * (TAU * (200.0 * t + 1500.0 * t * t)).sin()) as f32
        })
        .collect();
    near(
        silero.scores(&chirp),
        &[0.167410, 0.414749, 0.317529, 0.187399],
    );
    near(
        silero.scores(&said("yes")),
        &[
            0.066180, 0.935944, 0.986759, 0.987677, 0.996659, 0.998101, 0.998170, 0.998323,
            0.999097, 0.999031, 0.999602, 0.992446, 0.996534, 0.996761, 0.995183, 0.943677,
            0.172370, 0.027314, 0.008638, 0.002538, 0.001401,
        ],
    );
}

/// Every word that loudness starts a turn with, a voice does in the same
/// take: in a quiet room, over a fan at -40 dBFS, and after a bang.
#[test]
#[ignore = "needs Silero's weights"]
fn no_word_is_lost() {
    let silero = load();
    for name in SAID {
        let word = said(name);
        println!("{name}: {:.3} alone", top(&silero.scores(&word)));
        for room in [QUIET, -40.0] {
            for late in (0..80).step_by(20) {
                let audio = in_room(&word, ms(2000 + late), room);
                let (loud, voice, score) = starts(&silero, &audio);
                println!("{name}, room {room} dBFS, {late} ms on: {score:.3}");
                assert!(loud.is_some(), "{name} at {room}: too quiet to try");
                assert_eq!(voice, loud, "{name} at {room}, {late} ms on");
            }
        }
        let mut banged = noise(ms(400), -20.0, &mut 3);
        banged.extend(vec![0.0; ms(150)]);
        let bang = banged.len();
        banged.extend(&word);
        let (_, voice, score) = starts(&silero, &in_room(&banged, ms(2000), QUIET));
        println!("{name} after a bang: {score:.3}");
        let begins = (ms(2000) + bang) / PIECE;
        let within = ms(400).div_ceil(PIECE);
        assert!(
            voice.is_some_and(|take| (begins..=begins + within).contains(&take)),
            "{name} after a bang: {voice:?}, said in {begins}"
        );
    }
}

/// Loud enough to start a turn, but no voice: bursts of noise, a thud and
/// fast typing. Silence and slower typing never ask.
#[test]
#[ignore = "needs Silero's weights"]
fn a_noise_is_no_voice() {
    let silero = load();
    let silence = top(&silero.scores(&vec![0.0; ms(1000)]));
    println!("silence: {silence:.3}");
    assert!(silence < VOICE);

    let mut sounds = Vec::new();
    for long in [200, 400, 1000, 3000] {
        for db in [-30.0, -20.0, -10.0] {
            let burst = noise(ms(long), db, &mut 1);
            sounds.push((format!("{long} ms of noise at {db} dBFS"), burst));
        }
    }
    // Low noise, dying away.
    let mut low = 0.0;
    let thud = noise(ms(600), 0.0, &mut 2).into_iter().enumerate();
    let thud = thud.map(|(i, s)| {
        low += 0.1 * (s - low);
        1.5 * low * (-(i as f32) / 3200.0).exp()
    });
    sounds.push(("a thud".into(), thud.collect()));
    for gap in [30, 60] {
        let clicks = noise(ms(3000), -6.0, &mut 3).into_iter().enumerate();
        let clicks = clicks.map(|(i, s)| s * (-((i % ms(gap)) as f32) / 60.0).exp());
        sounds.push((format!("a click every {gap} ms"), clicks.collect()));
    }
    for (name, sound) in sounds {
        let (loud, voice, score) = starts(&silero, &in_room(&sound, ms(2000), QUIET));
        println!("{name}: {score:.3}");
        assert!(loud.is_some(), "{name}: too quiet to try");
        assert_eq!(voice, None, "{name} is a voice");
    }
}
