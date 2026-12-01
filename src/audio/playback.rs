use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc, Mutex,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Real-time low-latency WASAPI audio playback & microphone recorder.
/// Zero background threads or audio streams exist while idle!
pub struct LiveAudioEngine {
    out_stream: Option<cpal::Stream>,
    in_stream: Option<cpal::Stream>,
    pub sample_rate: u32,
    pub playing: Arc<AtomicBool>,
    pub recording: Arc<AtomicBool>,
    /// Current playback sample position in `buffer`.
    pub playhead_sample: Arc<AtomicU64>,
    pub start_offset_secs: f64,
    buffer: Arc<Mutex<Vec<(f32, f32)>>>,
    recorded: Arc<Mutex<Vec<(f32, f32)>>>,
    /// Peak VU meters stored as f32 bits (0.0..=1.0).
    pub peak_l: Arc<AtomicU32>,
    pub peak_r: Arc<AtomicU32>,
    pub last_error: Option<String>,
}

impl Default for LiveAudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveAudioEngine {
    pub fn new() -> Self {
        Self {
            out_stream: None,
            in_stream: None,
            sample_rate: 44100,
            playing: Arc::new(AtomicBool::new(false)),
            recording: Arc::new(AtomicBool::new(false)),
            playhead_sample: Arc::new(AtomicU64::new(0)),
            start_offset_secs: 0.0,
            buffer: Arc::new(Mutex::new(Vec::new())),
            recorded: Arc::new(Mutex::new(Vec::new())),
            peak_l: Arc::new(AtomicU32::new(0)),
            peak_r: Arc::new(AtomicU32::new(0)),
            last_error: None,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Relaxed)
    }

    pub fn current_time_secs(&self) -> f64 {
        let s = self.playhead_sample.load(Ordering::Relaxed);
        self.start_offset_secs + (s as f64 / self.sample_rate.max(1) as f64)
    }

    pub fn vu_peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak_l.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_r.load(Ordering::Relaxed)),
        )
    }

    /// Start WASAPI stereo playback of `samples` at `source_sr`, beginning at `start_offset_secs`.
    pub fn play(&mut self, samples: Vec<(f32, f32)>, source_sr: u32, start_offset_secs: f64) -> Result<(), String> {
        self.stop();
        if samples.is_empty() {
            return Ok(());
        }

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "No audio output device detected".to_string())?;
        let config = device
            .default_output_config()
            .map_err(|e| format!("Audio output config error: {e}"))?;

        let dev_sr = config.sample_rate().0;
        let channels = config.channels() as usize;

        // Resample buffer to device sample rate if needed
        let ready = if dev_sr != source_sr && source_sr > 0 {
            let ratio = source_sr as f32 / dev_sr as f32;
            super::dsp::resample_speed(&samples, ratio)
        } else {
            samples
        };

        self.sample_rate = dev_sr;
        self.start_offset_secs = start_offset_secs;
        self.playhead_sample.store(0, Ordering::Relaxed);
        *self.buffer.lock().unwrap() = ready;
        self.playing.store(true, Ordering::Relaxed);

        let buf_ref = Arc::clone(&self.buffer);
        let pos_ref = Arc::clone(&self.playhead_sample);
        let playing_ref = Arc::clone(&self.playing);
        let peak_l = Arc::clone(&self.peak_l);
        let peak_r = Arc::clone(&self.peak_r);

        let err_fn = |err| log::warn!("Audio output stream error: {err}");
        let stream_cfg: cpal::StreamConfig = config.clone().into();

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &stream_cfg,
                move |data: &mut [f32], _| {
                    let guard = buf_ref.lock().unwrap();
                    let mut p = pos_ref.load(Ordering::Relaxed) as usize;
                    let mut ml = 0.0f32;
                    let mut mr = 0.0f32;
                    for frame in data.chunks_mut(channels.max(1)) {
                        if p < guard.len() && playing_ref.load(Ordering::Relaxed) {
                            let (l, r) = guard[p];
                            ml = ml.max(l.abs());
                            mr = mr.max(r.abs());
                            if frame.len() >= 2 {
                                frame[0] = l;
                                frame[1] = r;
                                for extra in &mut frame[2..] {
                                    *extra = 0.0;
                                }
                            } else if frame.len() == 1 {
                                frame[0] = 0.5 * (l + r);
                            }
                            p += 1;
                        } else {
                            for s in frame.iter_mut() {
                                *s = 0.0;
                            }
                            playing_ref.store(false, Ordering::Relaxed);
                        }
                    }
                    pos_ref.store(p as u64, Ordering::Relaxed);
                    peak_l.store(ml.to_bits(), Ordering::Relaxed);
                    peak_r.store(mr.to_bits(), Ordering::Relaxed);
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &stream_cfg,
                move |data: &mut [i16], _| {
                    let guard = buf_ref.lock().unwrap();
                    let mut p = pos_ref.load(Ordering::Relaxed) as usize;
                    let mut ml = 0.0f32;
                    let mut mr = 0.0f32;
                    for frame in data.chunks_mut(channels.max(1)) {
                        if p < guard.len() && playing_ref.load(Ordering::Relaxed) {
                            let (l, r) = guard[p];
                            ml = ml.max(l.abs());
                            mr = mr.max(r.abs());
                            if frame.len() >= 2 {
                                frame[0] = (l.clamp(-1.0, 1.0) * 32767.0) as i16;
                                frame[1] = (r.clamp(-1.0, 1.0) * 32767.0) as i16;
                                for s in &mut frame[2..] {
                                    *s = 0;
                                }
                            } else if frame.len() == 1 {
                                frame[0] = ((0.5 * (l + r)).clamp(-1.0, 1.0) * 32767.0) as i16;
                            }
                            p += 1;
                        } else {
                            for s in frame.iter_mut() {
                                *s = 0;
                            }
                            playing_ref.store(false, Ordering::Relaxed);
                        }
                    }
                    pos_ref.store(p as u64, Ordering::Relaxed);
                    peak_l.store(ml.to_bits(), Ordering::Relaxed);
                    peak_r.store(mr.to_bits(), Ordering::Relaxed);
                },
                err_fn,
                None,
            ),
            other => {
                self.playing.store(false, Ordering::Relaxed);
                return Err(format!("Unsupported output sample format: {other:?}"));
            }
        }
        .map_err(|e| format!("Failed to open audio stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Failed to start audio playback: {e}"))?;
        self.out_stream = Some(stream);
        self.last_error = None;
        Ok(())
    }

    /// Returns true if an OS WASAPI output stream is still open (even after natural EOF).
    pub fn has_active_stream(&self) -> bool {
        self.out_stream.is_some()
    }

    /// Stop playback immediately, release the WASAPI audio stream, and free mixdown RAM (0% idle CPU/RAM).
    pub fn stop(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
        self.out_stream = None;
        if let Ok(mut buf) = self.buffer.lock() {
            *buf = Vec::new();
        }
        self.peak_l.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.peak_r.store(0.0f32.to_bits(), Ordering::Relaxed);
    }

    /// Begin live microphone recording via WASAPI input.
    pub fn start_recording(&mut self) -> Result<u32, String> {
        self.stop_recording();
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "No microphone / audio input device detected".to_string())?;
        let config = device
            .default_input_config()
            .map_err(|e| format!("Microphone config error: {e}"))?;
        let sr = config.sample_rate().0;
        let channels = config.channels() as usize;

        self.recorded.lock().unwrap().clear();
        self.recording.store(true, Ordering::Relaxed);

        let rec_ref = Arc::clone(&self.recorded);
        let flag_ref = Arc::clone(&self.recording);
        let peak_l = Arc::clone(&self.peak_l);
        let peak_r = Arc::clone(&self.peak_r);
        let err_fn = |err| log::warn!("Audio input stream error: {err}");
        let stream_cfg: cpal::StreamConfig = config.clone().into();

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                &stream_cfg,
                move |data: &[f32], _| {
                    if !flag_ref.load(Ordering::Relaxed) {
                        return;
                    }
                    let mut guard = rec_ref.lock().unwrap();
                    let mut ml = 0.0f32;
                    let mut mr = 0.0f32;
                    for frame in data.chunks(channels.max(1)) {
                        let l = frame[0];
                        let r = if frame.len() >= 2 { frame[1] } else { l };
                        ml = ml.max(l.abs());
                        mr = mr.max(r.abs());
                        guard.push((l, r));
                    }
                    peak_l.store(ml.to_bits(), Ordering::Relaxed);
                    peak_r.store(mr.to_bits(), Ordering::Relaxed);
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                &stream_cfg,
                move |data: &[i16], _| {
                    if !flag_ref.load(Ordering::Relaxed) {
                        return;
                    }
                    let mut guard = rec_ref.lock().unwrap();
                    let mut ml = 0.0f32;
                    let mut mr = 0.0f32;
                    for frame in data.chunks(channels.max(1)) {
                        let l = frame[0] as f32 / 32768.0;
                        let r = if frame.len() >= 2 {
                            frame[1] as f32 / 32768.0
                        } else {
                            l
                        };
                        ml = ml.max(l.abs());
                        mr = mr.max(r.abs());
                        guard.push((l, r));
                    }
                    peak_l.store(ml.to_bits(), Ordering::Relaxed);
                    peak_r.store(mr.to_bits(), Ordering::Relaxed);
                },
                err_fn,
                None,
            ),
            other => {
                self.recording.store(false, Ordering::Relaxed);
                return Err(format!("Unsupported mic sample format: {other:?}"));
            }
        }
        .map_err(|e| format!("Failed to open microphone: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Failed to start recording: {e}"))?;
        self.in_stream = Some(stream);
        self.sample_rate = sr;
        Ok(sr)
    }

    /// Stop microphone recording and return captured stereo samples + their sample rate.
    pub fn stop_recording(&mut self) -> (Vec<(f32, f32)>, u32) {
        self.recording.store(false, Ordering::Relaxed);
        self.in_stream = None;
        let data = std::mem::take(&mut *self.recorded.lock().unwrap());
        (data, self.sample_rate)
    }
}
