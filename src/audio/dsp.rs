use rayon::prelude::*;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const NR_FFT_SIZE: usize = 2048;
pub const NR_HOP_SIZE: usize = 512; // 75% overlap-add (Hann COLA exact)

/// Audacity-style spectral noise fingerprint captured from a noisy/silent selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoiseProfile {
    pub sample_rate: u32,
    pub fft_size: usize,
    /// Per-bin noise floor power spectrum (length = fft_size / 2 + 1).
    pub bin_power: Vec<f32>,
    pub captured_frames: usize,
    pub source_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FadeCurve {
    Linear,
    SCurve,
    Exponential,
}

impl FadeCurve {
    pub const ALL: [FadeCurve; 3] = [FadeCurve::Linear, FadeCurve::SCurve, FadeCurve::Exponential];
    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::SCurve => "Smooth S-Curve",
            Self::Exponential => "Exponential",
        }
    }
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::SCurve => t * t * (3.0 - 2.0 * t),
            Self::Exponential => t * t,
        }
    }
}

pub const EQ_BAND_FREQS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqPreset {
    Flat,
    VoiceClarity,
    PodcastWarm,
    BassBoost,
    Radio,
    DeEss,
    CrispTreble,
}

impl EqPreset {
    pub const ALL: [EqPreset; 7] = [
        Self::Flat,
        Self::VoiceClarity,
        Self::PodcastWarm,
        Self::BassBoost,
        Self::Radio,
        Self::DeEss,
        Self::CrispTreble,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::VoiceClarity => "Voice Clarity",
            Self::PodcastWarm => "Podcast Warm",
            Self::BassBoost => "Bass Boost",
            Self::Radio => "AM Radio",
            Self::DeEss => "De-Ess",
            Self::CrispTreble => "Crisp Treble",
        }
    }
    pub fn bands(self) -> [f32; 10] {
        match self {
            Self::Flat => [0.0; 10],
            Self::VoiceClarity => [-6.0, -3.0, -1.0, 0.0, 1.5, 2.5, 4.0, 3.5, 1.5, 0.0],
            Self::PodcastWarm => [-4.0, 1.5, 3.0, 1.5, -1.0, 0.5, 2.5, 3.0, 1.0, -1.0],
            Self::BassBoost => [7.0, 6.0, 4.0, 1.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0],
            Self::Radio => [-18.0, -18.0, -12.0, -4.0, 4.0, 6.0, 5.0, -6.0, -16.0, -18.0],
            Self::DeEss => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5, -6.5, -5.5, -1.0],
            Self::CrispTreble => [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.5, 5.5, 4.5],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AudioEffect {
    NoiseReduction {
        reduction_db: f32,
        sensitivity: f32,
        freq_smoothing: usize,
    },
    Amplify {
        gain_db: f32,
        soft_clip: bool,
    },
    Normalize {
        peak_db: f32,
        remove_dc: bool,
    },
    Compressor {
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
    },
    NoiseGate {
        threshold_db: f32,
        attack_ms: f32,
        release_ms: f32,
    },
    GraphicEq {
        bands_db: [f32; 10],
    },
    HighPass {
        cutoff_hz: f32,
        q: f32,
    },
    LowPass {
        cutoff_hz: f32,
        q: f32,
    },
    Notch {
        freq_hz: f32,
        q: f32,
    },
    FadeIn {
        curve: FadeCurve,
    },
    FadeOut {
        curve: FadeCurve,
    },
    Reverb {
        room_size: f32,
        damping: f32,
        wet: f32,
    },
    Echo {
        delay_ms: f32,
        feedback: f32,
        wet: f32,
    },
    ChangeSpeed {
        factor: f32,
    },
    ChangeTempo {
        factor: f32,
    },
    ChangePitch {
        semitones: f32,
    },
    Reverse,
    InvertPhase,
    Silence,
}

impl AudioEffect {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NoiseReduction { .. } => "Dynamic Noise Reduction",
            Self::Amplify { .. } => "Amplify",
            Self::Normalize { .. } => "Normalize",
            Self::Compressor { .. } => "Compressor / Limiter",
            Self::NoiseGate { .. } => "Noise Gate",
            Self::GraphicEq { .. } => "10-Band Graphic EQ",
            Self::HighPass { .. } => "High-Pass Filter",
            Self::LowPass { .. } => "Low-Pass Filter",
            Self::Notch { .. } => "Notch Filter (Hum Removal)",
            Self::FadeIn { .. } => "Fade In",
            Self::FadeOut { .. } => "Fade Out",
            Self::Reverb { .. } => "Studio Reverb",
            Self::Echo { .. } => "Echo / Delay",
            Self::ChangeSpeed { .. } => "Change Speed",
            Self::ChangeTempo { .. } => "Change Tempo (Keep Pitch)",
            Self::ChangePitch { .. } => "Change Pitch (Keep Length)",
            Self::Reverse => "Reverse Audio",
            Self::InvertPhase => "Invert Phase",
            Self::Silence => "Silence Selection",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioGeneratorKind {
    Sine,
    Square,
    Sawtooth,
    Triangle,
    WhiteNoise,
    PinkNoise,
    Chirp,
    ClickTrack,
    Silence,
}

impl AudioGeneratorKind {
    pub const ALL: [Self; 9] = [
        Self::Sine,
        Self::Square,
        Self::Sawtooth,
        Self::Triangle,
        Self::WhiteNoise,
        Self::PinkNoise,
        Self::Chirp,
        Self::ClickTrack,
        Self::Silence,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Sine => "Sine Tone",
            Self::Square => "Square Tone",
            Self::Sawtooth => "Sawtooth Tone",
            Self::Triangle => "Triangle Tone",
            Self::WhiteNoise => "White Noise",
            Self::PinkNoise => "Pink Noise",
            Self::Chirp => "Frequency Sweep (Chirp)",
            Self::ClickTrack => "Metronome Click Track",
            Self::Silence => "Silence",
        }
    }
}

pub fn generate_audio(
    kind: AudioGeneratorKind,
    sample_rate: u32,
    duration_secs: f32,
    freq_hz: f32,
    freq_end_hz: f32,
    amplitude: f32,
    bpm: f32,
) -> Vec<(f32, f32)> {
    let n = ((duration_secs.max(0.05) * sample_rate as f32) as usize).max(1);
    let sr = sample_rate as f32;
    let amp = amplitude.clamp(0.0, 1.0);
    let mut out = vec![(0.0f32, 0.0f32); n];

    match kind {
        AudioGeneratorKind::Silence => {}
        AudioGeneratorKind::Sine => {
            for (i, s) in out.iter_mut().enumerate() {
                let v = (2.0 * PI * freq_hz * (i as f32 / sr)).sin() * amp;
                *s = (v, v);
            }
        }
        AudioGeneratorKind::Square => {
            for (i, s) in out.iter_mut().enumerate() {
                let v = if (2.0 * PI * freq_hz * (i as f32 / sr)).sin() >= 0.0 {
                    amp
                } else {
                    -amp
                };
                *s = (v, v);
            }
        }
        AudioGeneratorKind::Sawtooth => {
            for (i, s) in out.iter_mut().enumerate() {
                let phase = (freq_hz * (i as f32 / sr)).fract();
                let v = (2.0 * phase - 1.0) * amp;
                *s = (v, v);
            }
        }
        AudioGeneratorKind::Triangle => {
            for (i, s) in out.iter_mut().enumerate() {
                let phase = (freq_hz * (i as f32 / sr)).fract();
                let v = (4.0 * (phase - 0.5).abs() - 1.0) * amp;
                *s = (v, v);
            }
        }
        AudioGeneratorKind::WhiteNoise => {
            let mut rng: u64 = 0x517c_c1b7_2722_0a95;
            for s in &mut out {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let l = (((rng >> 33) as f32 / (u32::MAX as f32 * 0.5)) - 1.0) * amp;
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let r = (((rng >> 33) as f32 / (u32::MAX as f32 * 0.5)) - 1.0) * amp;
                *s = (l, r);
            }
        }
        AudioGeneratorKind::PinkNoise => {
            // Paul Kellet's refined pink-noise filter
            let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
            let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) =
                (0.0f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            for s in &mut out {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let w = ((rng >> 33) as f32 / (u32::MAX as f32 * 0.5)) - 1.0;
                b0 = 0.99886 * b0 + w * 0.0555179;
                b1 = 0.99332 * b1 + w * 0.0750759;
                b2 = 0.96900 * b2 + w * 0.1538520;
                b3 = 0.86650 * b3 + w * 0.3104856;
                b4 = 0.55000 * b4 + w * 0.5329522;
                b5 = -0.7616 * b5 - w * 0.0168980;
                let pink = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362) * 0.11 * amp;
                b6 = w * 0.115926;
                *s = (pink.clamp(-1.0, 1.0), pink.clamp(-1.0, 1.0));
            }
        }
        AudioGeneratorKind::Chirp => {
            let dur = duration_secs.max(0.05);
            let k = (freq_end_hz - freq_hz) / dur;
            for (i, s) in out.iter_mut().enumerate() {
                let t = i as f32 / sr;
                let phase = 2.0 * PI * (freq_hz * t + 0.5 * k * t * t);
                let v = phase.sin() * amp;
                *s = (v, v);
            }
        }
        AudioGeneratorKind::ClickTrack => {
            let beat_samples = ((60.0 / bpm.clamp(30.0, 300.0)) * sr) as usize;
            let beat_samples = beat_samples.max(1);
            let click_len = (0.025 * sr) as usize;
            for (i, s) in out.iter_mut().enumerate() {
                let beat_idx = i / beat_samples;
                let pos = i % beat_samples;
                if pos < click_len {
                    let env = 1.0 - (pos as f32 / click_len as f32);
                    let f = if beat_idx % 4 == 0 { 1320.0 } else { 880.0 };
                    let v = (2.0 * PI * f * (pos as f32 / sr)).sin() * env * env * amp;
                    *s = (v, v);
                }
            }
        }
    }
    out
}

fn hann_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / n as f32).cos()))
        .collect()
}

/// Step 1 of Audacity-Style Dynamic Spectral Noise Reduction:
/// Captures the per-bin spectral noise floor (mean + statistical spread) from the selected noisy region.
pub fn capture_noise_profile(
    samples: &[(f32, f32)],
    sample_rate: u32,
    source_label: impl Into<String>,
) -> NoiseProfile {
    let n = NR_FFT_SIZE;
    let hop = NR_HOP_SIZE;
    let bins = n / 2 + 1;
    let win = hann_window(n);

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);

    let mono: Vec<f32> = samples.iter().map(|&(l, r)| 0.5 * (l + r)).collect();
    let mut sum_pow = vec![0.0f64; bins];
    let mut max_pow = vec![0.0f64; bins];
    let mut frames = 0usize;

    let mut buf = vec![Complex::new(0.0f32, 0.0f32); n];
    if mono.len() < n {
        // Short selection: zero-pad one frame
        for i in 0..mono.len() {
            buf[i] = Complex::new(mono[i] * win[i], 0.0);
        }
        fft.process(&mut buf);
        for k in 0..bins {
            let p = (buf[k].re * buf[k].re + buf[k].im * buf[k].im) as f64;
            sum_pow[k] += p;
            max_pow[k] = max_pow[k].max(p);
        }
        frames = 1;
    } else {
        let mut pos = 0usize;
        while pos + n <= mono.len() {
            for i in 0..n {
                buf[i] = Complex::new(mono[pos + i] * win[i], 0.0);
            }
            fft.process(&mut buf);
            for k in 0..bins {
                let p = (buf[k].re * buf[k].re + buf[k].im * buf[k].im) as f64;
                sum_pow[k] += p;
                if p > max_pow[k] {
                    max_pow[k] = p;
                }
            }
            frames += 1;
            pos += hop;
        }
    }

    let inv_frames = 1.0 / (frames.max(1) as f64);
    // Blend mean power with 25% of peak envelope (just like Audacity's statistical noise floor)
    // so fluctuating room hiss/fan noise is captured cleanly!
    let bin_power: Vec<f32> = (0..bins)
        .map(|k| {
            let mean = sum_pow[k] * inv_frames;
            let robust = mean * 0.75 + max_pow[k] * 0.25;
            (robust as f32).max(1e-12)
        })
        .collect();

    NoiseProfile {
        sample_rate,
        fft_size: n,
        bin_power,
        captured_frames: frames,
        source_label: source_label.into(),
    }
}

/// Step 2 of Audacity-Style Dynamic Spectral Noise Reduction:
/// Overlap-Add STFT spectral gating with configurable Noise Reduction (dB), Sensitivity,
/// Frequency Smoothing bands, and Time-Domain Attack/Release smoothing (prevents musical noise!).
pub fn apply_noise_reduction(
    samples: &mut [(f32, f32)],
    profile: &NoiseProfile,
    reduction_db: f32,
    sensitivity: f32,
    freq_smoothing_bands: usize,
) {
    if samples.is_empty() || profile.bin_power.is_empty() {
        return;
    }
    let n = profile.fft_size;
    let hop = n / 4;
    let bins = n / 2 + 1;
    let win = hann_window(n);

    // Audacity-like parameters
    let floor_gain = 10.0f32.powf(-reduction_db.clamp(0.0, 48.0) / 20.0);
    // Sensitivity scales threshold power (default 6.0 -> ~3.5x mean noise power)
    let sens_scale = 10.0f32.powf((sensitivity.clamp(0.0, 24.0) - 2.0) / 10.0);
    let smooth_radius = freq_smoothing_bands.min(12);

    let len = samples.len();
    let mut left: Vec<f32> = samples.iter().map(|s| s.0).collect();
    let mut right: Vec<f32> = samples.iter().map(|s| s.1).collect();

    let process_channel = |ch: &mut [f32]| {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let ifft = planner.plan_fft_inverse(n);

        // Pad input by n on both ends so edges reconstruct cleanly without clicks
        let pad = n;
        let total = ch.len() + 2 * pad;
        let mut padded = vec![0.0f32; total];
        padded[pad..pad + ch.len()].copy_from_slice(ch);

        let num_frames = (total.saturating_sub(n)) / hop + 1;
        let mut spectra: Vec<Vec<Complex<f32>>> = Vec::with_capacity(num_frames);
        let mut gains: Vec<Vec<f32>> = Vec::with_capacity(num_frames);

        let mut buf = vec![Complex::new(0.0f32, 0.0f32); n];
        for f in 0..num_frames {
            let pos = f * hop;
            for i in 0..n {
                buf[i] = Complex::new(padded[pos + i] * win[i], 0.0);
            }
            fft.process(&mut buf);

            let mut frame_gains = vec![floor_gain; bins];
            for k in 0..bins {
                let p = buf[k].re * buf[k].re + buf[k].im * buf[k].im;
                let thresh = profile.bin_power[k] * sens_scale;
                if p >= thresh {
                    // Smooth spectral subtraction knee above threshold
                    let ratio = (p / thresh).min(16.0);
                    let t = ((ratio - 1.0) / 1.5).clamp(0.0, 1.0);
                    frame_gains[k] = floor_gain + (1.0 - floor_gain) * t;
                } else {
                    // Below threshold: soft attenuation down to floor_gain
                    let ratio = (p / thresh.max(1e-12)).clamp(0.0, 1.0);
                    frame_gains[k] = floor_gain + (1.0 - floor_gain) * (ratio * ratio * 0.15);
                }
            }
            spectra.push(buf.clone());
            gains.push(frame_gains);
        }

        // Temporal Attack / Release smoothing across frames (eliminates watery "musical noise"!)
        // Forward pass (release) + backward pass (lookahead attack)
        let attack_decay = 0.65f32;
        let release_decay = 0.78f32;
        for f in 1..num_frames {
            for k in 0..bins {
                let prev = gains[f - 1][k];
                if gains[f][k] < prev {
                    gains[f][k] = gains[f][k].max(prev * release_decay);
                }
            }
        }
        for f in (0..num_frames.saturating_sub(1)).rev() {
            for k in 0..bins {
                let next = gains[f + 1][k];
                if gains[f][k] < next {
                    gains[f][k] = gains[f][k].max(next * attack_decay);
                }
            }
        }

        // Frequency-domain smoothing across neighboring bins (logarithmic / geometric mean like Audacity)
        if smooth_radius > 0 {
            let mut tmp = vec![0.0f32; bins];
            for g in &mut gains {
                for k in 0..bins {
                    let lo = k.saturating_sub(smooth_radius);
                    let hi = (k + smooth_radius).min(bins - 1);
                    let mut log_sum = 0.0f32;
                    let mut w_sum = 0.0f32;
                    for j in lo..=hi {
                        let dist = (j as isize - k as isize).unsigned_abs() as f32;
                        let w = 1.0 - dist / (smooth_radius as f32 + 1.0);
                        log_sum += g[j].max(1e-5).ln() * w;
                        w_sum += w;
                    }
                    tmp[k] = (log_sum / w_sum.max(1e-6)).exp().clamp(floor_gain, 1.0);
                }
                g.copy_from_slice(&tmp);
            }
        }

        // Apply smoothed gains + Inverse FFT + Hann Overlap-Add
        let mut out = vec![0.0f32; total];
        let mut norm = vec![0.0f32; total];
        let inv_n = 1.0 / n as f32;

        for f in 0..num_frames {
            let pos = f * hop;
            let spec = &mut spectra[f];
            let g = &gains[f];
            spec[0] *= g[0];
            for k in 1..bins - 1 {
                let gk = g[k];
                spec[k] *= gk;
                spec[n - k] *= gk;
            }
            spec[bins - 1] *= g[bins - 1];

            ifft.process(spec);
            for i in 0..n {
                let w = win[i];
                out[pos + i] += spec[i].re * inv_n * w;
                norm[pos + i] += w * w;
            }
        }

        for i in 0..ch.len() {
            let denom = norm[pad + i].max(1e-6);
            ch[i] = (out[pad + i] / denom).clamp(-1.0, 1.0);
        }
    };

    rayon::join(|| process_channel(&mut left), || process_channel(&mut right));

    for i in 0..len {
        samples[i] = (left[i], right[i]);
    }
}

/// Biquad IIR filter (RBJ Audio EQ Cookbook) for Graphic EQ, High-Pass, Low-Pass & Notch.
#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl Biquad {
    fn peaking(sr: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq.clamp(10.0, sr * 0.45) / sr;
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let cos_w0 = w0.cos();
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        Self::norm(b0, b1, b2, a0, a1, a2)
    }

    fn highpass(sr: f32, freq: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * freq.clamp(10.0, sr * 0.45) / sr;
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let cos_w0 = w0.cos();
        let b0 = (1.0 + cos_w0) * 0.5;
        let b1 = -(1.0 + cos_w0);
        let b2 = (1.0 + cos_w0) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        Self::norm(b0, b1, b2, a0, a1, a2)
    }

    fn lowpass(sr: f32, freq: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * freq.clamp(10.0, sr * 0.45) / sr;
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let cos_w0 = w0.cos();
        let b0 = (1.0 - cos_w0) * 0.5;
        let b1 = 1.0 - cos_w0;
        let b2 = (1.0 - cos_w0) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        Self::norm(b0, b1, b2, a0, a1, a2)
    }

    fn notch(sr: f32, freq: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * freq.clamp(10.0, sr * 0.45) / sr;
        let alpha = w0.sin() / (2.0 * q.max(0.2));
        let cos_w0 = w0.cos();
        let b0 = 1.0;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        Self::norm(b0, b1, b2, a0, a1, a2)
    }

    fn norm(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        let inv = 1.0 / a0;
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    #[inline]
    fn process_stereo(&mut self, s: (f32, f32)) -> (f32, f32) {
        let yl = self.b0 * s.0 + self.z1_l;
        self.z1_l = self.b1 * s.0 - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * s.0 - self.a2 * yl;

        let yr = self.b0 * s.1 + self.z1_r;
        self.z1_r = self.b1 * s.1 - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * s.1 - self.a2 * yr;
        (yl, yr)
    }
}

/// Resample stereo buffer by `factor` (>1.0 = faster/shorter, <1.0 = slower/longer) with cubic interpolation.
pub fn resample_speed(samples: &[(f32, f32)], factor: f32) -> Vec<(f32, f32)> {
    if samples.len() < 2 {
        return samples.to_vec();
    }
    let factor = factor.clamp(0.15, 8.0);
    let new_len = ((samples.len() as f64 / factor as f64).round() as usize).max(1);
    let mut out = Vec::with_capacity(new_len);
    let max_idx = (samples.len() - 1) as f64;
    for i in 0..new_len {
        let pos = (i as f64 * factor as f64).min(max_idx);
        let i0 = pos.floor() as usize;
        let i1 = (i0 + 1).min(samples.len() - 1);
        let t = (pos - i0 as f64) as f32;
        let l = samples[i0].0 * (1.0 - t) + samples[i1].0 * t;
        let r = samples[i0].1 * (1.0 - t) + samples[i1].1 * t;
        out.push((l, r));
    }
    out
}

/// WSOLA time-stretch (`factor > 1.0` = faster tempo, `< 1.0` = slower tempo) preserving original pitch!
pub fn time_stretch_wsola(samples: &[(f32, f32)], sample_rate: u32, factor: f32) -> Vec<(f32, f32)> {
    let factor = factor.clamp(0.25, 4.0);
    if (factor - 1.0).abs() < 0.005 || samples.len() < 2048 {
        return samples.to_vec();
    }
    let win_len = ((sample_rate as f32 * 0.04) as usize).clamp(512, 4096) & !1;
    let syn_hop = win_len / 2;
    let ana_hop = ((syn_hop as f32 * factor).round() as usize).max(1);
    let search = (syn_hop / 2).max(64);
    let win = hann_window(win_len);

    let out_len = ((samples.len() as f64 / factor as f64).round() as usize).max(win_len);
    let mut out = vec![(0.0f32, 0.0f32); out_len + win_len];
    let mut norm = vec![0.0f32; out_len + win_len];

    let mut out_pos = 0usize;
    let mut in_pos = 0usize;
    let mut prev_tail_pos = 0usize;

    while out_pos < out_len && in_pos + win_len <= samples.len() {
        // Find best phase-aligned offset near `in_pos` that correlates with `prev_tail_pos`
        let best_in = if out_pos == 0 {
            in_pos
        } else {
            let lo = in_pos.saturating_sub(search);
            let hi = (in_pos + search).min(samples.len().saturating_sub(win_len));
            let mut best = in_pos.min(hi);
            let mut best_corr = f32::NEG_INFINITY;
            let cmp_len = (syn_hop / 2).min(256);
            // Step by 4 for speed
            let mut cand = lo;
            while cand <= hi {
                let mut corr = 0.0f32;
                for j in (0..cmp_len).step_by(2) {
                    let a = samples[(prev_tail_pos + j).min(samples.len() - 1)];
                    let b = samples[cand + j];
                    corr += a.0 * b.0 + a.1 * b.1;
                }
                if corr > best_corr {
                    best_corr = corr;
                    best = cand;
                }
                cand += 4;
            }
            best
        };

        for i in 0..win_len {
            let w = win[i];
            let s = samples[best_in + i];
            out[out_pos + i].0 += s.0 * w;
            out[out_pos + i].1 += s.1 * w;
            norm[out_pos + i] += w;
        }
        prev_tail_pos = (best_in + syn_hop).min(samples.len().saturating_sub(1));
        in_pos += ana_hop;
        out_pos += syn_hop;
    }

    let mut final_out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let d = norm[i].max(1e-5);
        final_out.push(((out[i].0 / d).clamp(-1.0, 1.0), (out[i].1 / d).clamp(-1.0, 1.0)));
    }
    final_out
}

/// Apply any `AudioEffect` to a stereo buffer (returns a possibly length-changed Vec for Speed/Tempo).
pub fn apply_audio_effect(
    input: &[(f32, f32)],
    sample_rate: u32,
    effect: &AudioEffect,
    noise_profile: Option<&NoiseProfile>,
) -> Vec<(f32, f32)> {
    if input.is_empty() {
        return Vec::new();
    }
    let sr = sample_rate as f32;
    match effect {
        AudioEffect::ChangeSpeed { factor } => resample_speed(input, *factor),
        AudioEffect::ChangeTempo { factor } => time_stretch_wsola(input, sample_rate, *factor),
        AudioEffect::ChangePitch { semitones } => {
            let ratio = 2.0f32.powf(semitones.clamp(-24.0, 24.0) / 12.0);
            let resampled = resample_speed(input, ratio);
            time_stretch_wsola(&resampled, sample_rate, 1.0 / ratio)
        }
        _ => {
            let mut buf = input.to_vec();
            match effect {
                AudioEffect::NoiseReduction {
                    reduction_db,
                    sensitivity,
                    freq_smoothing,
                } => {
                    if let Some(prof) = noise_profile {
                        apply_noise_reduction(&mut buf, prof, *reduction_db, *sensitivity, *freq_smoothing);
                    }
                }
                AudioEffect::Amplify { gain_db, soft_clip } => {
                    let g = 10.0f32.powf(*gain_db / 20.0);
                    buf.par_iter_mut().for_each(|s| {
                        let mut l = s.0 * g;
                        let mut r = s.1 * g;
                        if *soft_clip {
                            l = l.tanh();
                            r = r.tanh();
                        } else {
                            l = l.clamp(-1.0, 1.0);
                            r = r.clamp(-1.0, 1.0);
                        }
                        *s = (l, r);
                    });
                }
                AudioEffect::Normalize { peak_db, remove_dc } => {
                    if *remove_dc {
                        let (sum_l, sum_r) = buf
                            .iter()
                            .fold((0.0f64, 0.0f64), |acc, s| (acc.0 + s.0 as f64, acc.1 + s.1 as f64));
                        let dc_l = (sum_l / buf.len() as f64) as f32;
                        let dc_r = (sum_r / buf.len() as f64) as f32;
                        for s in &mut buf {
                            s.0 -= dc_l;
                            s.1 -= dc_r;
                        }
                    }
                    let peak = buf
                        .iter()
                        .fold(0.0f32, |m, s| m.max(s.0.abs()).max(s.1.abs()));
                    if peak > 1e-6 {
                        let target = 10.0f32.powf(peak_db.clamp(-36.0, 0.0) / 20.0);
                        let g = target / peak;
                        buf.par_iter_mut().for_each(|s| {
                            *s = ((s.0 * g).clamp(-1.0, 1.0), (s.1 * g).clamp(-1.0, 1.0));
                        });
                    }
                }
                AudioEffect::Compressor {
                    threshold_db,
                    ratio,
                    attack_ms,
                    release_ms,
                    makeup_db,
                } => {
                    let thresh = 10.0f32.powf(*threshold_db / 20.0);
                    let ratio = ratio.max(1.0);
                    let atk = (-1.0 / (attack_ms.max(0.5) * 0.001 * sr)).exp();
                    let rel = (-1.0 / (release_ms.max(5.0) * 0.001 * sr)).exp();
                    let makeup = 10.0f32.powf(*makeup_db / 20.0);
                    let mut env = 0.0f32;
                    for s in &mut buf {
                        let lvl = s.0.abs().max(s.1.abs());
                        let coeff = if lvl > env { atk } else { rel };
                        env = lvl + coeff * (env - lvl);
                        let gain = if env > thresh {
                            let over_db = 20.0 * (env / thresh).log10();
                            let reduced_db = over_db * (1.0 - 1.0 / ratio);
                            10.0f32.powf(-reduced_db / 20.0)
                        } else {
                            1.0
                        };
                        let g = gain * makeup;
                        s.0 = (s.0 * g).clamp(-1.0, 1.0);
                        s.1 = (s.1 * g).clamp(-1.0, 1.0);
                    }
                }
                AudioEffect::NoiseGate {
                    threshold_db,
                    attack_ms,
                    release_ms,
                } => {
                    let thresh = 10.0f32.powf(*threshold_db / 20.0);
                    let atk = (-1.0 / (attack_ms.max(0.5) * 0.001 * sr)).exp();
                    let rel = (-1.0 / (release_ms.max(5.0) * 0.001 * sr)).exp();
                    let mut env = 0.0f32;
                    let mut gate = 0.0f32;
                    for s in &mut buf {
                        let lvl = s.0.abs().max(s.1.abs());
                        env = env * 0.995 + lvl * 0.005;
                        let target = if lvl.max(env) >= thresh { 1.0 } else { 0.0 };
                        let c = if target > gate { atk } else { rel };
                        gate = target + c * (gate - target);
                        s.0 *= gate;
                        s.1 *= gate;
                    }
                }
                AudioEffect::GraphicEq { bands_db } => {
                    let mut filters: Vec<Biquad> = EQ_BAND_FREQS
                        .iter()
                        .zip(bands_db.iter())
                        .filter(|(_, &db)| db.abs() > 0.05)
                        .map(|(&freq, &db)| Biquad::peaking(sr, freq, 1.41, db))
                        .collect();
                    for s in &mut buf {
                        let mut cur = *s;
                        for f in &mut filters {
                            cur = f.process_stereo(cur);
                        }
                        *s = (cur.0.clamp(-1.0, 1.0), cur.1.clamp(-1.0, 1.0));
                    }
                }
                AudioEffect::HighPass { cutoff_hz, q } => {
                    let mut f1 = Biquad::highpass(sr, *cutoff_hz, *q);
                    let mut f2 = Biquad::highpass(sr, *cutoff_hz, *q);
                    for s in &mut buf {
                        let x = f2.process_stereo(f1.process_stereo(*s));
                        *s = (x.0.clamp(-1.0, 1.0), x.1.clamp(-1.0, 1.0));
                    }
                }
                AudioEffect::LowPass { cutoff_hz, q } => {
                    let mut f1 = Biquad::lowpass(sr, *cutoff_hz, *q);
                    let mut f2 = Biquad::lowpass(sr, *cutoff_hz, *q);
                    for s in &mut buf {
                        let x = f2.process_stereo(f1.process_stereo(*s));
                        *s = (x.0.clamp(-1.0, 1.0), x.1.clamp(-1.0, 1.0));
                    }
                }
                AudioEffect::Notch { freq_hz, q } => {
                    let mut f = Biquad::notch(sr, *freq_hz, *q);
                    for s in &mut buf {
                        let x = f.process_stereo(*s);
                        *s = (x.0.clamp(-1.0, 1.0), x.1.clamp(-1.0, 1.0));
                    }
                }
                AudioEffect::FadeIn { curve } => {
                    let denom = (buf.len().saturating_sub(1)).max(1) as f32;
                    for (i, s) in buf.iter_mut().enumerate() {
                        let g = curve.eval(i as f32 / denom);
                        s.0 *= g;
                        s.1 *= g;
                    }
                }
                AudioEffect::FadeOut { curve } => {
                    let denom = (buf.len().saturating_sub(1)).max(1) as f32;
                    for (i, s) in buf.iter_mut().enumerate() {
                        let g = curve.eval(1.0 - i as f32 / denom);
                        s.0 *= g;
                        s.1 *= g;
                    }
                }
                AudioEffect::Reverb {
                    room_size,
                    damping,
                    wet,
                } => {
                    // Clean Freeverb-inspired 4 parallel damped combs + 2 series allpasses per stereo channel
                    let fb = (0.72 + room_size.clamp(0.0, 1.0) * 0.24).min(0.96);
                    let damp = damping.clamp(0.0, 0.95);
                    let wet = wet.clamp(0.0, 1.0);
                    let dry = 1.0 - wet * 0.5;
                    let scale = sr / 44100.0;
                    let comb_lens_l: [usize; 4] = [
                        (1116.0 * scale) as usize,
                        (1188.0 * scale) as usize,
                        (1277.0 * scale) as usize,
                        (1356.0 * scale) as usize,
                    ];
                    let comb_lens_r: [usize; 4] = [
                        (1139.0 * scale) as usize,
                        (1211.0 * scale) as usize,
                        (1300.0 * scale) as usize,
                        (1379.0 * scale) as usize,
                    ];
                    let ap_lens: [usize; 2] = [(556.0 * scale) as usize, (441.0 * scale) as usize];

                    let run_reverb_ch = |mono: &[f32], clens: [usize; 4]| -> Vec<f32> {
                        let mut combs: Vec<(Vec<f32>, usize, f32)> = clens
                            .iter()
                            .map(|&l| (vec![0.0f32; l.max(16)], 0, 0.0))
                            .collect();
                        let mut aps: Vec<(Vec<f32>, usize)> = ap_lens
                            .iter()
                            .map(|&l| (vec![0.0f32; l.max(16)], 0))
                            .collect();
                        let mut out = vec![0.0f32; mono.len()];
                        for (i, &inp) in mono.iter().enumerate() {
                            let mut sum = 0.0f32;
                            for (c, idx, lp) in &mut combs {
                                let y = c[*idx];
                                *lp = y * (1.0 - damp) + *lp * damp;
                                c[*idx] = inp + *lp * fb;
                                *idx = (*idx + 1) % c.len();
                                sum += y;
                            }
                            let mut x = sum * 0.25;
                            for (ap, idx) in &mut aps {
                                let d = ap[*idx];
                                let y = -x + d;
                                ap[*idx] = x + d * 0.5;
                                *idx = (*idx + 1) % ap.len();
                                x = y;
                            }
                            out[i] = (inp * dry + x * wet).clamp(-1.0, 1.0);
                        }
                        out
                    };

                    let in_l: Vec<f32> = buf.iter().map(|s| s.0).collect();
                    let in_r: Vec<f32> = buf.iter().map(|s| s.1).collect();
                    let (out_l, out_r) = rayon::join(
                        || run_reverb_ch(&in_l, comb_lens_l),
                        || run_reverb_ch(&in_r, comb_lens_r),
                    );
                    for i in 0..buf.len() {
                        buf[i] = (out_l[i], out_r[i]);
                    }
                }
                AudioEffect::Echo {
                    delay_ms,
                    feedback,
                    wet,
                } => {
                    let delay_samps = ((delay_ms.clamp(10.0, 2000.0) * 0.001 * sr) as usize).max(1);
                    let fb = feedback.clamp(0.0, 0.92);
                    let wet = wet.clamp(0.0, 1.0);
                    let mut dl = vec![0.0f32; delay_samps];
                    let mut dr = vec![0.0f32; delay_samps];
                    let mut idx = 0usize;
                    for s in &mut buf {
                        let y_l = dl[idx];
                        let y_r = dr[idx];
                        dl[idx] = s.0 + y_l * fb;
                        dr[idx] = s.1 + y_r * fb;
                        idx = (idx + 1) % delay_samps;
                        s.0 = (s.0 + y_l * wet).clamp(-1.0, 1.0);
                        s.1 = (s.1 + y_r * wet).clamp(-1.0, 1.0);
                    }
                }
                AudioEffect::Reverse => buf.reverse(),
                AudioEffect::InvertPhase => {
                    buf.par_iter_mut().for_each(|s| *s = (-s.0, -s.1));
                }
                AudioEffect::Silence => {
                    buf.fill((0.0, 0.0));
                }
                _ => {}
            }
            buf
        }
    }
}

/// Compute a crisp STFT Spectrogram RGBA texture (`width x height`) for visual audio frequency analysis!
pub fn compute_spectrogram_rgba(samples: &[(f32, f32)], width: u32, height: u32) -> Vec<u8> {
    let w = width.max(16) as usize;
    let h = height.max(16) as usize;
    let mut rgba = vec![0u8; w * h * 4];
    if samples.is_empty() {
        return rgba;
    }

    let fft_n = 512usize;
    let bins = fft_n / 2 + 1;
    let win = hann_window(fft_n);
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(fft_n);
    let mut buf = vec![Complex::new(0.0f32, 0.0f32); fft_n];

    let max_start = samples.len().saturating_sub(fft_n);
    for x in 0..w {
        let start = if w > 1 {
            (x as f64 / (w - 1) as f64 * max_start as f64) as usize
        } else {
            0
        };
        for i in 0..fft_n {
            let s = samples.get(start + i).copied().unwrap_or((0.0, 0.0));
            buf[i] = Complex::new(0.5 * (s.0 + s.1) * win[i], 0.0);
        }
        fft.process(&mut buf);

        for y in 0..h {
            // Log-like frequency mapping from bottom (low Hz) to top (Nyquist)
            let frac = 1.0 - (y as f32 / (h - 1).max(1) as f32);
            let bin_f = (frac * frac) * (bins - 1) as f32;
            let k = (bin_f as usize).min(bins - 1);
            let mag = (buf[k].re * buf[k].re + buf[k].im * buf[k].im).sqrt() / (fft_n as f32 * 0.25);
            let db = (20.0 * (mag + 1e-6).log10() + 72.0) / 72.0;
            let v = db.clamp(0.0, 1.0);
            // TPX Midnight -> Emerald -> Bright Mint -> Gold colormap
            let (r, g, b) = if v < 0.33 {
                let t = v / 0.33;
                ((10.0 + t * 8.0) as u8, (14.0 + t * 48.0) as u8, (22.0 + t * 55.0) as u8)
            } else if v < 0.7 {
                let t = (v - 0.33) / 0.37;
                ((18.0 + t * 20.0) as u8, (62.0 + t * 170.0) as u8, (77.0 + t * 55.0) as u8)
            } else {
                let t = (v - 0.7) / 0.3;
                ((38.0 + t * 217.0) as u8, (232.0 + t * 20.0) as u8, (132.0 + t * 80.0) as u8)
            };
            let idx = (y * w + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    rgba
}
