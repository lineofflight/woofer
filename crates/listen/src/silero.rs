//! Silero VAD v5 (MIT, <https://github.com/snakers4/silero-vad>), which
//! tells a voice from any other sound: 309K parameters, run here in plain
//! Rust from its safetensors, as `aufklarer/Silero-VAD-v5-MLX` converted
//! them. Live mode asks it, once something is loud enough to be speech,
//! whether it is, so it costs nothing while the room is quiet.
//!
//! It hears 32 ms at a time, with the 4 ms before: a learned STFT's
//! magnitudes, 4 convolutions and an LSTM, whose state carries from one
//! chunk to the next.

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::Path;

/// The directory, under the models directory, of the weights, and the
/// file they are in.
pub const DIR: &str = "silero-vad";
pub const MODEL: &str = "model.safetensors";

/// The audio heard at once, 32 ms, and what is heard again before it.
const CHUNK: usize = 512;
const BEFORE: usize = 64;
/// What the STFT reflects past the end.
const PAD: usize = 64;
const WINDOW: usize = 256;
const HOP: usize = 128;
const BINS: usize = WINDOW / 2 + 1;
/// Time steps each convolution hears, and the LSTM's size.
const KERNEL: usize = 3;
const HIDDEN: usize = 128;
/// Each convolution's channels in and out, and its stride.
const ENCODER: [(usize, usize, usize); 4] =
    [(BINS, 128, 1), (128, 64, 2), (64, 64, 2), (64, HIDDEN, 1)];

/// A chunk at least this likely a voice is one: Silero's own threshold.
pub const VOICE: f32 = 0.5;

/// Silero VAD, loaded.
pub struct Silero {
    stft: Vec<f32>,
    encoder: Vec<Conv>,
    /// The LSTM's weights for the input and for its last output, and its
    /// biases: 4 gates of `HIDDEN` rows, in PyTorch's order: input, forget,
    /// cell, output.
    input: Vec<f32>,
    recurrent: Vec<f32>,
    bias: Vec<f32>,
    decoder: Vec<f32>,
    decoder_bias: f32,
}

/// What carries from one chunk to the next.
struct State {
    before: [f32; BEFORE],
    output: [f32; HIDDEN],
    cell: [f32; HIDDEN],
}

impl Silero {
    /// Load the weights from `models`, if they are there.
    pub fn load(models: &Path) -> Result<Silero> {
        let path = models.join(DIR).join(MODEL);
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        Silero::parse(&bytes).with_context(|| format!("loading {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Silero> {
        let tensors = Tensors::parse(bytes)?;
        let encoder = ENCODER
            .iter()
            .enumerate()
            .map(|(i, &(inputs, outputs, stride))| {
                Ok(Conv {
                    weight: tensors
                        .read(&format!("encoder.{i}.weight"), &[outputs, KERNEL, inputs])?,
                    bias: tensors.read(&format!("encoder.{i}.bias"), &[outputs])?,
                    inputs,
                    stride,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Silero {
            stft: tensors.read("stft.weight", &[2 * BINS, WINDOW, 1])?,
            encoder,
            input: tensors.read("lstm.Wx", &[4 * HIDDEN, HIDDEN])?,
            recurrent: tensors.read("lstm.Wh", &[4 * HIDDEN, HIDDEN])?,
            bias: tensors.read("lstm.bias", &[4 * HIDDEN])?,
            decoder: tensors.read("decoder.weight", &[1, 1, HIDDEN])?,
            decoder_bias: tensors.read("decoder.bias", &[1])?[0],
        })
    }

    /// How likely each 32 ms of `audio` is a voice, 0 to 1, heard afresh:
    /// zeros come before it where it is no whole number of chunks, so its
    /// latest sample is always heard.
    pub fn scores(&self, audio: &[f32]) -> Vec<f32> {
        let mut state = State {
            before: [0.0; BEFORE],
            output: [0.0; HIDDEN],
            cell: [0.0; HIDDEN],
        };
        let mut padded = vec![0.0; audio.len().next_multiple_of(CHUNK) - audio.len()];
        padded.extend_from_slice(audio);
        let (chunks, _) = padded.as_chunks::<CHUNK>();
        chunks.iter().map(|c| self.score(c, &mut state)).collect()
    }

    /// How likely `chunk`, the next after `state`, is a voice.
    fn score(&self, chunk: &[f32; CHUNK], state: &mut State) -> f32 {
        let mut heard = [0.0; BEFORE + CHUNK + PAD];
        let end = BEFORE + CHUNK;
        heard[..BEFORE].copy_from_slice(&state.before);
        heard[BEFORE..end].copy_from_slice(chunk);
        for i in 0..PAD {
            heard[end + i] = heard[end - 2 - i];
        }
        state.before.copy_from_slice(&chunk[CHUNK - BEFORE..]);

        let (real, imaginary) = self.stft.split_at(BINS * WINDOW);
        let mut x = Vec::new();
        for window in heard.windows(WINDOW).step_by(HOP) {
            let waves = rows::<WINDOW>(real).zip(rows::<WINDOW>(imaginary));
            x.extend(waves.map(|(re, im)| dot(re, window).hypot(dot(im, window))));
        }
        for conv in &self.encoder {
            x = conv.run(&x);
        }
        self.remember(&x, state);

        let seen = state.output.map(|h| h.max(0.0));
        sigmoid(dot(&self.decoder, &seen) + self.decoder_bias)
    }

    /// A step of the LSTM, hearing `x`.
    fn remember(&self, x: &[f32], state: &mut State) {
        let mut gates = [0.0; 4 * HIDDEN];
        let rows = rows::<HIDDEN>(&self.input)
            .zip(rows::<HIDDEN>(&self.recurrent))
            .zip(&self.bias);
        for (gate, ((input, recurrent), bias)) in gates.iter_mut().zip(rows) {
            *gate = dot(input, x) + dot(recurrent, &state.output) + bias;
        }
        for i in 0..HIDDEN {
            let [input, forget, cell, output] = [0, 1, 2, 3].map(|g| gates[g * HIDDEN + i]);
            state.cell[i] = sigmoid(forget) * state.cell[i] + sigmoid(input) * cell.tanh();
            state.output[i] = sigmoid(output) * state.cell[i].tanh();
        }
    }

    /// Whether there is a voice anywhere in `audio`.
    pub fn voice(&self, audio: &[f32]) -> bool {
        self.scores(audio).iter().any(|&score| score >= VOICE)
    }
}

/// A convolution over time and its ReLU.
struct Conv {
    weight: Vec<f32>,
    bias: Vec<f32>,
    inputs: usize,
    stride: usize,
}

impl Conv {
    /// Over `x`, its time steps one after another, a step of silence on
    /// each side.
    fn run(&self, x: &[f32]) -> Vec<f32> {
        let mut padded = vec![0.0; self.inputs];
        padded.extend_from_slice(x);
        padded.resize(x.len() + 2 * self.inputs, 0.0);
        let span = KERNEL * self.inputs;
        let mut out = Vec::with_capacity(x.len() / self.inputs * self.bias.len());
        for heard in padded.windows(span).step_by(self.stride * self.inputs) {
            let kernels = self.weight.chunks_exact(span).zip(&self.bias);
            out.extend(kernels.map(|(kernel, bias)| (dot(kernel, heard) + bias).max(0.0)));
        }
        out
    }
}

/// The rows, `N` wide, of a weight.
fn rows<const N: usize>(weight: &[f32]) -> impl Iterator<Item = &[f32; N]> {
    weight.as_chunks().0.iter()
}

/// The dot product, in 8 sums the compiler can do at once.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let mut sums = [0.0f32; 8];
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f32>() + rest
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// The tensors of a safetensors file: the length of its header, 8 bytes,
/// little-endian, the header, JSON, then the values it says where.
struct Tensors<'a> {
    header: Value,
    data: &'a [u8],
}

impl<'a> Tensors<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Tensors<'a>> {
        let (length, rest) = bytes.split_first_chunk().context("no header")?;
        let length = usize::try_from(u64::from_le_bytes(*length))?;
        let (header, data) = rest.split_at_checked(length).context("cut short")?;
        let header = serde_json::from_slice(header).context("its header")?;
        Ok(Tensors { header, data })
    }

    /// The tensor `name`, which must be of `shape`.
    fn read(&self, name: &str, shape: &[usize]) -> Result<Vec<f32>> {
        let tensor = self
            .header
            .get(name)
            .with_context(|| format!("no {name}"))?;
        ensure!(
            tensor["dtype"] == "F32" && tensor["shape"] == Value::from(shape),
            "{name} is not F32 {shape:?}"
        );
        let at = |i: usize| tensor["data_offsets"][i].as_u64().map(|at| at as usize);
        let (values, rest) = at(0)
            .zip(at(1))
            .and_then(|(start, end)| self.data.get(start..end))
            .with_context(|| format!("{name} cut short"))?
            .as_chunks();
        ensure!(
            rest.is_empty() && values.len() == shape.iter().product::<usize>(),
            "{name} is not as long as its shape"
        );
        Ok(values.iter().map(|v| f32::from_le_bytes(*v)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Silero's tensors, all zeros: name, shape, values.
    struct Weights(Vec<(&'static str, Vec<usize>, Vec<f32>)>);

    impl Weights {
        fn zeros() -> Weights {
            let shapes: [(&str, &[usize]); 14] = [
                ("stft.weight", &[258, 256, 1]),
                ("encoder.0.weight", &[128, 3, 129]),
                ("encoder.0.bias", &[128]),
                ("encoder.1.weight", &[64, 3, 128]),
                ("encoder.1.bias", &[64]),
                ("encoder.2.weight", &[64, 3, 64]),
                ("encoder.2.bias", &[64]),
                ("encoder.3.weight", &[128, 3, 64]),
                ("encoder.3.bias", &[128]),
                ("lstm.Wx", &[512, 128]),
                ("lstm.Wh", &[512, 128]),
                ("lstm.bias", &[512]),
                ("decoder.weight", &[1, 1, 128]),
                ("decoder.bias", &[1]),
            ];
            Weights(
                shapes
                    .iter()
                    .map(|&(name, shape)| (name, shape.to_vec(), vec![0.0; shape.iter().product()]))
                    .collect(),
            )
        }

        fn set(mut self, name: &str, at: &[usize], value: f32) -> Weights {
            let (_, shape, values) = self.0.iter_mut().find(|t| t.0 == name).unwrap();
            let at = at.iter().zip(&*shape).fold(0, |i, (a, n)| i * n + a);
            values[at] = value;
            self
        }

        fn bytes(&self) -> Vec<u8> {
            let mut data = Vec::new();
            let mut header = serde_json::Map::new();
            header.insert("__metadata__".into(), serde_json::json!({"format": "mlx"}));
            for (name, shape, values) in &self.0 {
                let start = data.len();
                data.extend(values.iter().flat_map(|v| v.to_le_bytes()));
                let tensor = serde_json::json!({
                    "dtype": "F32", "shape": shape, "data_offsets": [start, data.len()],
                });
                header.insert(name.to_string(), tensor);
            }
            file(&Value::Object(header).to_string(), &data)
        }

        fn load(&self) -> Silero {
            Silero::parse(&self.bytes()).unwrap()
        }
    }

    /// A safetensors file of `header` and `data`.
    fn file(header: &str, data: &[u8]) -> Vec<u8> {
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend(header.as_bytes());
        bytes.extend(data);
        bytes
    }

    fn near(got: &[f32], want: &[f32]) {
        let close = |(g, w): (&f32, &f32)| (g - w).abs() < 1e-5;
        assert!(
            got.len() == want.len() && got.iter().zip(want).all(close),
            "{got:?}, not {want:?}"
        );
    }

    #[test]
    fn a_tensor_is_read_by_name_and_shape() {
        let data: Vec<u8> = [1.5f32, -2.0, 0.25]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let header = r#"{"a":{"dtype":"F32","shape":[1],"data_offsets":[0,4]},
            "b":{"dtype":"F32","shape":[2,1],"data_offsets":[4,12]}}"#;
        let bytes = file(header, &data);
        let tensors = Tensors::parse(&bytes).unwrap();
        assert_eq!(tensors.read("a", &[1]).unwrap(), [1.5]);
        assert_eq!(tensors.read("b", &[2, 1]).unwrap(), [-2.0, 0.25]);
        assert!(tensors.read("b", &[1, 2]).is_err(), "another shape");
        assert!(tensors.read("c", &[1]).is_err(), "missing");
    }

    /// A file cut short or made wrong is an error, never a panic.
    #[test]
    fn a_broken_file_is_an_error() {
        assert!(Tensors::parse(b"").is_err());
        assert!(Tensors::parse(&u64::MAX.to_le_bytes()).is_err());
        assert!(Tensors::parse(&100u64.to_le_bytes()).is_err());
        assert!(Tensors::parse(&file("not json", b"")).is_err());
        for tensor in [
            r#"{"dtype":"F16","shape":[2],"data_offsets":[0,4]}"#,
            r#"{"dtype":"F32","shape":[1],"data_offsets":[0,8]}"#,
            r#"{"dtype":"F32","shape":[1],"data_offsets":[4,8]}"#,
            r#"{"dtype":"F32","shape":[1],"data_offsets":[4,0]}"#,
            r#"{"dtype":"F32","shape":[1]}"#,
            "7",
        ] {
            let bytes = file(&format!(r#"{{"a":{tensor}}}"#), &[0; 4]);
            let read = Tensors::parse(&bytes).and_then(|t| t.read("a", &[1]));
            assert!(read.is_err(), "{tensor}");
        }
        let whole = Weights::zeros().bytes();
        assert!(Silero::parse(&whole).is_ok());
        assert!(Silero::parse(&whole[..whole.len() - 4]).is_err());
    }

    #[test]
    fn weights_not_there_are_an_error() {
        let models = tempfile::tempdir().unwrap();
        assert!(Silero::load(models.path()).is_err());
        let path = models.path().join(DIR).join(MODEL);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, Weights::zeros().bytes()).unwrap();
        assert!(Silero::load(models.path()).is_ok());
    }

    /// A score for each 32 ms begun, and the decoder's bias alone where
    /// every weight is zero.
    #[test]
    fn each_chunk_has_a_score() {
        let silero = Weights::zeros().set("decoder.bias", &[0], -2.0).load();
        assert_eq!(silero.scores(&[]), [0.0f32; 0]);
        near(&silero.scores(&[0.1; 1]), &[sigmoid(-2.0)]);
        near(&silero.scores(&[0.1; 1024]), &[sigmoid(-2.0); 2]);
        near(&silero.scores(&[0.1; 1025]), &[sigmoid(-2.0); 3]);
        assert!(!silero.voice(&[0.1; 1024]));
        let sure = Weights::zeros().set("decoder.bias", &[0], 2.0).load();
        assert!(sure.voice(&[0.1; 1024]));
    }

    /// The LSTM's gates are in PyTorch's order: with the input, forget and
    /// output gates open, its cell adds up over the chunks. What comes out
    /// under zero, the decoder never sees.
    #[test]
    fn the_cell_carries_from_chunk_to_chunk() {
        let gates = |cell: f32| {
            Weights::zeros()
                .set("lstm.bias", &[0], 30.0)
                .set("lstm.bias", &[HIDDEN], 30.0)
                .set("lstm.bias", &[2 * HIDDEN], cell)
                .set("lstm.bias", &[3 * HIDDEN], 30.0)
                .set("decoder.weight", &[0, 0, 0], 3.0)
        };
        let step = 0.3f32.tanh();
        let want = [1.0, 2.0, 3.0].map(|n| sigmoid(3.0 * (n * step).tanh()));
        near(&gates(0.3).load().scores(&[0.0; 3 * CHUNK]), &want);
        near(&gates(-0.3).load().scores(&[0.0; 3 * CHUNK]), &[0.5; 3]);
        let forgets = gates(0.3).set("lstm.bias", &[HIDDEN], -30.0).load();
        near(&forgets.scores(&[0.0; 3 * CHUNK]), &[want[0]; 3]);
        let shut = gates(0.3).set("lstm.bias", &[3 * HIDDEN], -30.0).load();
        near(&shut.scores(&[0.0; 3 * CHUNK]), &[0.5; 3]);
    }

    /// One sample followed through: the last of the last STFT window is the
    /// end reflected, its magnitude drops its sign, and the convolutions
    /// take it on by their strides.
    #[test]
    fn a_sample_is_followed_to_the_score() {
        let silero = Weights::zeros()
            .set("stft.weight", &[5, 255, 0], 3.0)
            .set("stft.weight", &[BINS + 5, 255, 0], 4.0)
            .set("encoder.0.weight", &[7, 1, 5], 1.0)
            .set("encoder.1.weight", &[8, 2, 7], 1.0)
            .set("encoder.2.weight", &[9, 2, 8], 1.0)
            .set("encoder.3.weight", &[10, 1, 9], 1.0)
            .set("lstm.Wx", &[2 * HIDDEN + 11, 10], 1.0)
            .set("lstm.bias", &[11], 30.0)
            .set("lstm.bias", &[3 * HIDDEN + 11], 30.0)
            .set("decoder.weight", &[0, 0, 11], 1.0)
            .load();
        // Heard with the 64 before, and 64 reflected after, the last window
        // ends at 639, which is 511 reflected about 575: 447 of the chunk.
        let mut audio = vec![0.0; CHUNK];
        audio[447] = -0.1;
        near(&silero.scores(&audio), &[sigmoid(0.5f32.tanh().tanh())]);
        for other in [446, 448] {
            let mut audio = vec![0.0; CHUNK];
            audio[other] = -0.1;
            near(&silero.scores(&audio), &[0.5]);
        }
    }

    /// The end of each chunk is heard again before the next.
    #[test]
    fn a_chunk_is_heard_with_the_end_of_the_last() {
        // The first STFT window's first sample, which is before the chunk.
        let silero = Weights::zeros()
            .set("stft.weight", &[0, 0, 0], 1.0)
            .set("encoder.0.weight", &[0, 1, 0], 1.0)
            .set("encoder.1.weight", &[0, 1, 0], 1.0)
            .set("encoder.2.weight", &[0, 1, 0], 1.0)
            .set("encoder.3.weight", &[0, 1, 0], 1.0)
            .set("lstm.Wx", &[2 * HIDDEN, 0], 1.0)
            .set("lstm.bias", &[0], 30.0)
            .set("lstm.bias", &[3 * HIDDEN], 30.0)
            .set("decoder.weight", &[0, 0, 0], 1.0)
            .load();
        let mut audio = vec![0.0; 2 * CHUNK];
        audio[CHUNK - BEFORE] = 0.5;
        let want = [0.5, sigmoid(0.5f32.tanh().tanh())];
        near(&silero.scores(&audio), &want);
    }
}
