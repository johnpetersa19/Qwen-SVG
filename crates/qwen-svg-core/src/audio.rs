//! CodeAudio synthesis (C-DCT / MDCT Eq. 1–3) and PCM 16-bit WAV encoding.
//!
//! Zero external dependencies: implements the sine-windowed MDCT basis, `q9`
//! dequantization, leading-hop trim, peak limiting, and RIFF/WAVE serialization.

use std::f32::consts::PI;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::types::{BandBin, BandWindow, CodeAudio, CosineBin, CosineWindow};

/// Number of fixed background noise bands defined by the Qwen-SVG paper (Section 3.3).
pub const NUM_NOISE_BANDS: usize = 11;

/// Errors produced during CodeAudio synthesis, encoding, or export.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("invalid audio parameters: {0}")]
    InvalidParameters(String),
    #[error("ffmpeg was not found in PATH; install ffmpeg to export MP3 audio")]
    FfmpegMissing,
    #[error("I/O error while piping audio to ffmpeg: {0}")]
    Io(#[from] std::io::Error),
    #[error("ffmpeg exited with status {status:?}: {stderr}")]
    FfmpegFailed { status: Option<i32>, stderr: String },
}

/// Quantizes a linear weight into a signed `q9` integer in `[-9, 9]` (inverse of Eq. 3).
pub fn quantize_q9(weight: f32, gain_db: f32) -> i16 {
    let gain = 10.0_f32.powf(gain_db / 20.0).max(1e-6);
    let normalized = (weight.abs() / gain).sqrt().clamp(0.0, 1.0);
    let mag = (normalized * 9.0).round() as i16;
    if weight < 0.0 {
        -mag
    } else {
        mag
    }
}

/// Encodes mono `f32` samples into a [`CodeAudio`] document using forward MDCT
/// (C-DCT Eq. 2), `q9` quantization (Eq. 3), and 11 fixed background bands.
pub fn encode_samples_to_code_audio(
    samples: &[f32],
    sample_rate: u32,
    window_ms: f32,
    hop_ms: f32,
    max_bins_per_frame: usize,
) -> Result<CodeAudio, AudioError> {
    if sample_rate == 0 {
        return Err(AudioError::InvalidParameters(
            "sample_rate must be greater than zero".to_string(),
        ));
    }
    if !window_ms.is_finite() || window_ms <= 0.0 || !hop_ms.is_finite() || hop_ms <= 0.0 {
        return Err(AudioError::InvalidParameters(
            "window_ms and hop_ms must be finite and greater than zero".to_string(),
        ));
    }
    if max_bins_per_frame == 0 {
        return Err(AudioError::InvalidParameters(
            "max_bins_per_frame must be greater than zero".to_string(),
        ));
    }

    let sr = sample_rate as f32;
    let window_size = ((sr * window_ms / 1000.0).round() as usize).max(2);
    let hop_size = ((sr * hop_ms / 1000.0).round() as usize).max(1);
    let n = hop_size as f32;
    let phase_offset = n * 0.5;
    let num_bins = hop_size;

    let sine_window: Vec<f32> = (0..window_size)
        .map(|r| (PI * (r as f32 + 0.5) / window_size as f32).sin())
        .collect();

    // Pad with one leading hop to match the decoder's leading-hop trim.
    let mut padded = vec![0.0_f32; hop_size + samples.len()];
    padded[hop_size..].copy_from_slice(samples);

    let mut cosines = Vec::new();
    let mut bands = Vec::new();
    let norm_scale = 2.0 / n;

    let mut start = 0usize;
    while start < padded.len() {
        let mut coeffs: Vec<(usize, f32)> = Vec::with_capacity(num_bins);
        for k in 0..num_bins {
            let k_factor = k as f32 + 0.5;
            let mut sum = 0.0_f32;
            for (r, &w) in sine_window.iter().enumerate() {
                let sample = padded.get(start + r).copied().unwrap_or(0.0);
                if sample == 0.0 {
                    continue;
                }
                let angle = (PI / n) * (r as f32 + 0.5 + phase_offset) * k_factor;
                sum += sample * w * angle.cos();
            }
            coeffs.push((k, sum * norm_scale));
        }

        // Select top-K bins by magnitude for the main <cosine> component.
        let mut ranked = coeffs.clone();
        ranked.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let mut main_bins = Vec::new();
        let mut is_main = vec![false; num_bins];
        for (k, weight) in ranked.into_iter().take(max_bins_per_frame) {
            let q = quantize_q9(weight, 0.0);
            if q != 0 {
                is_main[k] = true;
                main_bins.push(CosineBin {
                    index: k as u32,
                    coefficient: q,
                });
            }
        }
        main_bins.sort_by_key(|b| b.index);

        let at_seconds = start as f32 / sr;
        if !main_bins.is_empty() {
            cosines.push(CosineWindow {
                at_seconds,
                gain_offset_db: 0.0,
                bins: main_bins,
            });
        }

        // Aggregate remaining (zero-main) bins into 11 fixed background bands.
        let mut band_energy = [0.0_f32; NUM_NOISE_BANDS];
        let mut band_count = [0usize; NUM_NOISE_BANDS];
        for &(k, weight) in &coeffs {
            if is_main[k] {
                continue;
            }
            let b = (k * NUM_NOISE_BANDS) / num_bins;
            band_energy[b] += weight * weight;
            band_count[b] += 1;
        }
        let mut envelope = Vec::new();
        for b in 0..NUM_NOISE_BANDS {
            if band_count[b] > 0 {
                let rms = (band_energy[b] / band_count[b] as f32).sqrt();
                if rms > 1e-4 {
                    envelope.push(BandBin {
                        index: b as u32,
                        energy: rms,
                    });
                }
            }
        }
        if !envelope.is_empty() {
            bands.push(BandWindow {
                at_seconds,
                gain_db: 0.0,
                envelope,
            });
        }

        start += hop_size;
    }

    Ok(CodeAudio {
        sample_rate,
        window_ms,
        hop_ms,
        cosines,
        bands,
        ..CodeAudio::default()
    })
}

/// Synthesizes a [`CodeAudio`] document and encodes it as MP3 via system `ffmpeg`.
pub fn export_mp3_with_ffmpeg(audio: &CodeAudio, output: &Path) -> Result<usize, AudioError> {
    let wav = render_wav(audio)?;
    let mut child = Command::new("ffmpeg")
        .arg("-y")
        .arg("-f")
        .arg("wav")
        .arg("-i")
        .arg("-")
        .arg("-c:a")
        .arg("libmp3lame")
        .arg("-q:a")
        .arg("2")
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                AudioError::FfmpegMissing
            } else {
                AudioError::Io(error)
            }
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&wav)?;
    }

    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    let status = child.wait()?;
    if !status.success() {
        return Err(AudioError::FfmpegFailed {
            status: status.code(),
            stderr: stderr.trim().to_string(),
        });
    }

    Ok(wav.len())
}

/// Dequantizes a `q9` signed coefficient according to paper Eq. (3):
/// `sgn(q) * 10^(gain_db / 20) * (|q| / 9)^2`.
pub fn dequantize_q9(coefficient: i16, gain_db: f32) -> f32 {
    let q = coefficient as f32;
    let gain = 10.0_f32.powf(gain_db / 20.0);
    let norm = q.abs() / 9.0;
    q.signum() * gain * norm * norm
}

/// Synthesizes a mono `f32` waveform in `[-1.0, 1.0]` from a [`CodeAudio`] document.
pub fn synthesize_audio(audio: &CodeAudio) -> Result<Vec<f32>, AudioError> {
    if audio.sample_rate == 0 {
        return Err(AudioError::InvalidParameters(
            "sample_rate must be greater than zero".to_string(),
        ));
    }
    if !audio.window_ms.is_finite() || audio.window_ms <= 0.0 {
        return Err(AudioError::InvalidParameters(
            "window_ms must be finite and greater than zero".to_string(),
        ));
    }
    if !audio.hop_ms.is_finite() || audio.hop_ms <= 0.0 {
        return Err(AudioError::InvalidParameters(
            "hop_ms must be finite and greater than zero".to_string(),
        ));
    }

    let sample_rate = audio.sample_rate as f32;
    let window_size = ((sample_rate * audio.window_ms / 1000.0).round() as usize).max(2);
    let hop_size = ((sample_rate * audio.hop_ms / 1000.0).round() as usize).max(1);
    let frame_duration = audio.window_ms / 1000.0;

    let mut max_time = 0.0_f32;
    for cos in &audio.cosines {
        max_time = max_time.max(cos.at_seconds + frame_duration);
    }
    for band in &audio.bands {
        max_time = max_time.max(band.at_seconds + frame_duration);
    }

    let raw_samples = ((max_time * sample_rate).ceil() as usize).max(hop_size + 1);
    let mut output = vec![0.0_f32; raw_samples];

    let sine_window: Vec<f32> = (0..window_size)
        .map(|r| (PI * (r as f32 + 0.5) / window_size as f32).sin())
        .collect();

    let n = hop_size as f32;
    let phase_offset = n * 0.5;

    for cos in &audio.cosines {
        let start = (cos.at_seconds * sample_rate).round() as isize;
        for bin in &cos.bins {
            let weight = dequantize_q9(bin.coefficient, cos.gain_offset_db);
            let k_factor = bin.index as f32 + 0.5;
            for (r, &w) in sine_window.iter().enumerate() {
                let idx = start + r as isize;
                if idx < 0 || idx as usize >= output.len() {
                    continue;
                }
                let angle = (PI / n) * (r as f32 + 0.5 + phase_offset) * k_factor;
                output[idx as usize] += w * weight * angle.cos();
            }
        }
    }

    // Deterministic xorshift64 noise generator for reproducible band synthesis.
    let mut rng_state: u64 = 0x9E37_79B9_7F4A_7C15;
    for band in &audio.bands {
        let start = (band.at_seconds * sample_rate).round() as isize;
        let gain = 10.0_f32.powf(band.gain_db / 20.0);
        for bin in &band.envelope {
            let freq = (bin.index as f32 + 0.5) * sample_rate / window_size as f32;
            rng_state ^= rng_state << 13;
            rng_state ^= rng_state >> 7;
            rng_state ^= rng_state << 17;
            let phase = ((rng_state as f64 / u64::MAX as f64) as f32) * 2.0 * PI;
            for (r, &w) in sine_window.iter().enumerate() {
                let idx = start + r as isize;
                if idx < 0 || idx as usize >= output.len() {
                    continue;
                }
                let t = idx as f32 / sample_rate;
                output[idx as usize] += w * bin.energy * gain * (2.0 * PI * freq * t + phase).sin();
            }
        }
    }

    // Discard one leading hop per Eq. (2) and apply peak limiting.
    let trimmed = &output[hop_size..];
    let peak = trimmed.iter().fold(0.0_f32, |acc, s| acc.max(s.abs()));
    let scale = if peak > 1.0 { 1.0 / peak } else { 1.0 };

    Ok(trimmed.iter().map(|s| s * scale).collect())
}

/// Encodes mono `f32` samples in `[-1.0, 1.0]` as a standard 16-bit PCM RIFF/WAVE file.
pub fn encode_wav_pcm16(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36 + data_bytes;
    let byte_rate = sample_rate * 2;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample

    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let pcm = (clamped * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

/// Synthesizes a [`CodeAudio`] document and encodes it as a 16-bit PCM WAV byte buffer.
pub fn render_wav(audio: &CodeAudio) -> Result<Vec<u8>, AudioError> {
    let samples = synthesize_audio(audio)?;
    Ok(encode_wav_pcm16(&samples, audio.sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CosineBin, CosineWindow};

    #[test]
    fn q9_dequantization_quadruples_when_coeff_doubles() {
        let a = dequantize_q9(-3, 0.0);
        let b = dequantize_q9(-6, 0.0);
        assert!(a < 0.0 && b < 0.0);
        assert!(((b / a) - 4.0).abs() < 1e-5);
    }

    #[test]
    fn synthesizes_non_silent_audio_with_leading_hop_trim() {
        let audio = CodeAudio {
            sample_rate: 16_000,
            window_ms: 64.0,
            hop_ms: 32.0,
            cosines: vec![CosineWindow {
                at_seconds: 0.032,
                gain_offset_db: 0.0,
                bins: vec![CosineBin {
                    index: 27,
                    coefficient: -6,
                }],
            }],
            ..CodeAudio::default()
        };

        let samples = synthesize_audio(&audio).expect("synthesis should succeed");
        assert!(!samples.is_empty());
        assert!(samples.iter().any(|s| s.abs() > 1e-3));
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }

    #[test]
    fn encodes_valid_wav_header_and_payload_length() {
        let samples = vec![0.0_f32, 0.5, -0.5, 1.0];
        let wav = encode_wav_pcm16(&samples, 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + samples.len() * 2);
    }

    #[test]
    fn round_trips_sine_wave_through_code_audio_encoder() {
        let sr = 8_000u32;
        let len = 512usize;
        let samples: Vec<f32> = (0..len)
            .map(|i| 0.8 * (2.0 * PI * 440.0 * i as f32 / sr as f32).sin())
            .collect();

        let encoded = encode_samples_to_code_audio(&samples, sr, 64.0, 32.0, 8)
            .expect("encoding should succeed");
        assert!(!encoded.cosines.is_empty());
        assert!(encoded
            .bands
            .iter()
            .all(|b| b.envelope.len() <= NUM_NOISE_BANDS));

        let decoded = synthesize_audio(&encoded).expect("decoding should succeed");
        assert!(decoded.iter().any(|s| s.abs() > 0.05));
    }
}
