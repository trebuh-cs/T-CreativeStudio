pub mod dsp;
pub mod playback;

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub use dsp::{
    apply_audio_effect, capture_noise_profile, compute_spectrogram_rgba, generate_audio,
    resample_speed, AudioEffect, AudioGeneratorKind, EqPreset, FadeCurve, NoiseProfile,
    EQ_BAND_FREQS,
};
pub use playback::LiveAudioEngine;

const PEAK_BLOCK_SIZE: usize = 256;

/// One non-destructive audio clip placed on a track (`Arc`-shared PCM & peaks -> 0 extra RAM on Undo/Redo!).
#[derive(Clone)]
pub struct AudioClip {
    pub id: u64,
    pub name: String,
    pub start_secs: f64,
    pub samples: Arc<Vec<(f32, f32)>>,
    pub gain_db: f32,
    pub fade_in_secs: f32,
    pub fade_out_secs: f32,
    pub color_rgb: [u8; 3],
    /// Precomputed min/max peaks per `PEAK_BLOCK_SIZE` samples so waveform rendering runs at 144 FPS!
    pub peaks: Arc<Vec<(f32, f32)>>,
}

impl AudioClip {
    pub fn new(id: u64, name: impl Into<String>, start_secs: f64, samples: Vec<(f32, f32)>) -> Self {
        let peaks = Arc::new(Self::build_peaks(&samples));
        Self {
            id,
            name: name.into(),
            start_secs: start_secs.max(0.0),
            samples: Arc::new(samples),
            gain_db: 0.0,
            fade_in_secs: 0.0,
            fade_out_secs: 0.0,
            color_rgb: [30, 238, 118],
            peaks,
        }
    }

    pub fn build_peaks(samples: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let blocks = (samples.len() + PEAK_BLOCK_SIZE - 1) / PEAK_BLOCK_SIZE;
        let mut peaks = Vec::with_capacity(blocks);
        for chunk in samples.chunks(PEAK_BLOCK_SIZE) {
            let mut mn = 0.0f32;
            let mut mx = 0.0f32;
            for &(l, r) in chunk {
                let m = 0.5 * (l + r);
                if m < mn {
                    mn = m;
                }
                if m > mx {
                    mx = m;
                }
            }
            peaks.push((mn, mx));
        }
        peaks
    }

    pub fn rebuild_peaks(&mut self) {
        self.peaks = Arc::new(Self::build_peaks(&self.samples));
    }

    pub fn duration_secs(&self, sample_rate: u32) -> f64 {
        self.samples.len() as f64 / sample_rate.max(1) as f64
    }

    pub fn end_secs(&self, sample_rate: u32) -> f64 {
        self.start_secs + self.duration_secs(sample_rate)
    }
}

#[derive(Clone)]
pub struct AudioTrack {
    #[allow(dead_code)]
    pub id: u64,
    pub name: String,
    pub clips: Vec<AudioClip>,
    pub mute: bool,
    pub solo: bool,
    pub gain_db: f32,
    pub pan: f32, // -1.0 Left .. 0.0 Center .. +1.0 Right
    pub color_rgb: [u8; 3],
}

impl AudioTrack {
    pub fn new(id: u64, name: impl Into<String>, color_rgb: [u8; 3]) -> Self {
        Self {
            id,
            name: name.into(),
            clips: Vec::new(),
            mute: false,
            solo: false,
            gain_db: 0.0,
            pan: 0.0,
            color_rgb,
        }
    }
}

const TRACK_COLORS: [[u8; 3]; 6] = [
    [30, 238, 118],  // TPX Emerald
    [73, 236, 193],  // TPX Mint
    [95, 175, 255],  // Sky Blue
    [255, 185, 65],  // Warm Amber
    [205, 120, 255], // Violet
    [255, 105, 130], // Coral
];

/// Full Audacity-grade multi-track Audio Studio Project!
pub struct AudioProject {
    pub sample_rate: u32,
    pub tracks: Vec<AudioTrack>,
    pub selected_track: usize,
    pub selected_clip_id: Option<u64>,
    pub playhead_secs: f64,
    pub selection_secs: Option<(f64, f64)>,
    pub zoom_px_per_sec: f32,
    pub scroll_secs: f64,
    pub show_spectrogram: bool,
    pub noise_profile: Option<NoiseProfile>,
    pub clipboard: Option<Vec<(f32, f32)>>,
    pub next_id: u64,
    undo_stack: Vec<Vec<AudioTrack>>,
    redo_stack: Vec<Vec<AudioTrack>>,
    pub revision: u64,
}

impl Default for AudioProject {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioProject {
    pub fn new() -> Self {
        let t1 = AudioTrack::new(1, "Track 1 (Voice / Main)", TRACK_COLORS[0]);
        Self {
            sample_rate: 44100,
            tracks: vec![t1],
            selected_track: 0,
            selected_clip_id: None,
            playhead_secs: 0.0,
            selection_secs: None,
            zoom_px_per_sec: 120.0,
            scroll_secs: 0.0,
            show_spectrogram: false,
            noise_profile: None,
            clipboard: None,
            next_id: 2,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            revision: 1,
        }
    }

    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.tracks.clone());
        if self.undo_stack.len() > 24 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(std::mem::replace(&mut self.tracks, prev));
            if self.redo_stack.len() > 24 {
                self.redo_stack.remove(0);
            }
            self.selected_track = self.selected_track.min(self.tracks.len().saturating_sub(1));
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(std::mem::replace(&mut self.tracks, next));
            self.selected_track = self.selected_track.min(self.tracks.len().saturating_sub(1));
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn total_duration_secs(&self) -> f64 {
        let mut max_end = 0.0f64;
        for t in &self.tracks {
            for c in &t.clips {
                max_end = max_end.max(c.end_secs(self.sample_rate));
            }
        }
        max_end
    }

    pub fn add_track(&mut self, name: Option<String>) -> usize {
        self.push_undo();
        let id = self.next_id;
        self.next_id += 1;
        let idx = self.tracks.len();
        let col = TRACK_COLORS[idx % TRACK_COLORS.len()];
        let label = name.unwrap_or_else(|| format!("Track {}", idx + 1));
        self.tracks.push(AudioTrack::new(id, label, col));
        self.selected_track = idx;
        idx
    }

    pub fn delete_track(&mut self, idx: usize) {
        if self.tracks.len() <= 1 || idx >= self.tracks.len() {
            return;
        }
        self.push_undo();
        self.tracks.remove(idx);
        self.selected_track = self.selected_track.min(self.tracks.len() - 1);
    }

    pub fn add_clip_to_track(
        &mut self,
        track_idx: usize,
        name: impl Into<String>,
        start_secs: f64,
        samples: Vec<(f32, f32)>,
    ) -> u64 {
        self.push_undo();
        if track_idx >= self.tracks.len() {
            self.add_track(None);
        }
        let t_idx = track_idx.min(self.tracks.len() - 1);
        let id = self.next_id;
        self.next_id += 1;
        let mut clip = AudioClip::new(id, name, start_secs, samples);
        clip.color_rgb = self.tracks[t_idx].color_rgb;
        self.tracks[t_idx].clips.push(clip);
        self.selected_track = t_idx;
        self.selected_clip_id = Some(id);
        id
    }

    /// Render the selected track (or mixdown) inside `[start, end]` seconds into a stereo buffer.
    pub fn render_track_range(
        &self,
        track_idx: usize,
        start_secs: f64,
        end_secs: f64,
    ) -> Vec<(f32, f32)> {
        let Some(track) = self.tracks.get(track_idx) else {
            return Vec::new();
        };
        let sr = self.sample_rate as f64;
        let start_s = (start_secs.max(0.0) * sr).round() as usize;
        let end_s = (end_secs.max(start_secs) * sr).round() as usize;
        let len = end_s.saturating_sub(start_s);
        if len == 0 {
            return Vec::new();
        }
        let mut out = vec![(0.0f32, 0.0f32); len];
        for clip in &track.clips {
            let c_start = (clip.start_secs * sr).round() as usize;
            let c_end = c_start + clip.samples.len();
            let lo = start_s.max(c_start);
            let hi = end_s.min(c_end);
            if lo >= hi {
                continue;
            }
            let c_gain = 10.0f32.powf(clip.gain_db / 20.0);
            let fi_s = (clip.fade_in_secs as f64 * sr) as usize;
            let fo_s = (clip.fade_out_secs as f64 * sr) as usize;
            let clen = clip.samples.len();
            for s_idx in lo..hi {
                let local = s_idx - c_start;
                let mut g = c_gain;
                if fi_s > 0 && local < fi_s {
                    g *= local as f32 / fi_s as f32;
                }
                if fo_s > 0 && local + fo_s > clen {
                    g *= (clen - local) as f32 / fo_s as f32;
                }
                let src = clip.samples[local];
                out[s_idx - start_s].0 += src.0 * g;
                out[s_idx - start_s].1 += src.1 * g;
            }
        }
        out
    }

    /// Mix down all audible tracks (respecting Mute / Solo / Track Gain / Pan) over `[start_secs, end_secs]`.
    pub fn mixdown(&self, start_secs: f64, end_secs: f64) -> Vec<(f32, f32)> {
        let sr = self.sample_rate as f64;
        let start_s = (start_secs.max(0.0) * sr).round() as usize;
        let end_s = (end_secs.max(start_secs) * sr).round() as usize;
        let len = end_s.saturating_sub(start_s);
        if len == 0 {
            return Vec::new();
        }
        let any_solo = self.tracks.iter().any(|t| t.solo);
        let mut out = vec![(0.0f32, 0.0f32); len];

        for (ti, track) in self.tracks.iter().enumerate() {
            if track.mute || (any_solo && !track.solo) {
                continue;
            }
            let t_buf = self.render_track_range(ti, start_secs, end_secs);
            let t_gain = 10.0f32.powf(track.gain_db / 20.0);
            let pan = track.pan.clamp(-1.0, 1.0);
            let pan_l = t_gain * ((1.0 - pan).min(1.0));
            let pan_r = t_gain * ((1.0 + pan).min(1.0));
            for (dst, src) in out.iter_mut().zip(t_buf.iter()) {
                dst.0 += src.0 * pan_l;
                dst.1 += src.1 * pan_r;
            }
        }

        for s in &mut out {
            s.0 = s.0.clamp(-1.0, 1.0);
            s.1 = s.1.clamp(-1.0, 1.0);
        }
        out
    }

    /// Capture Audacity-style Noise Profile from the current time selection on the selected track!
    pub fn capture_noise_profile_from_selection(&mut self) -> Result<String, String> {
        let (a, b) = self
            .selection_secs
            .ok_or_else(|| "Drag on the waveform to select a noisy/quiet region first!".to_string())?;
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        if hi - lo < 0.05 {
            return Err("Selection too short — select at least 0.05s of background noise.".into());
        }
        let samples = self.render_track_range(self.selected_track, lo, hi);
        if samples.is_empty() {
            return Err("No audio in selected region.".into());
        }
        let label = format!("{:.2}s – {:.2}s ({} frames)", lo, hi, samples.len() / dsp::NR_HOP_SIZE);
        let prof = capture_noise_profile(&samples, self.sample_rate, label.clone());
        self.noise_profile = Some(prof);
        Ok(format!("Captured Noise Profile ({label})"))
    }

    /// Apply any `AudioEffect` to the selected range (or entire selected track if no selection is active).
    pub fn apply_effect(&mut self, effect: &AudioEffect) -> Result<String, String> {
        if matches!(effect, AudioEffect::NoiseReduction { .. }) && self.noise_profile.is_none() {
            return Err("Capture a Noise Profile first! Select quiet noise and click 'Get Noise Profile'.".into());
        }
        let t_idx = self.selected_track;
        if t_idx >= self.tracks.len() || self.tracks[t_idx].clips.is_empty() {
            return Err("Selected track has no audio clips.".into());
        }

        self.push_undo();
        let sr = self.sample_rate as f64;
        let sel = self.selection_secs.map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
        let prof_clone = self.noise_profile.clone();

        for clip in &mut self.tracks[t_idx].clips {
            let c_start = clip.start_secs;
            let c_end = clip.end_secs(self.sample_rate);
            if let Some((s0, s1)) = sel {
                let o0 = s0.max(c_start);
                let o1 = s1.min(c_end);
                if o1 <= o0 {
                    continue;
                }
                let i0 = ((o0 - c_start) * sr).round() as usize;
                let i1 = (((o1 - c_start) * sr).round() as usize).min(clip.samples.len());
                if i1 <= i0 {
                    continue;
                }
                let processed = apply_audio_effect(
                    &clip.samples[i0..i1],
                    self.sample_rate,
                    effect,
                    prof_clone.as_ref(),
                );
                let mut rebuilt = Vec::with_capacity(clip.samples.len() - (i1 - i0) + processed.len());
                rebuilt.extend_from_slice(&clip.samples[..i0]);
                rebuilt.extend_from_slice(&processed);
                rebuilt.extend_from_slice(&clip.samples[i1..]);
                clip.samples = Arc::new(rebuilt);
                clip.rebuild_peaks();
            } else {
                clip.samples = Arc::new(apply_audio_effect(
                    &clip.samples,
                    self.sample_rate,
                    effect,
                    prof_clone.as_ref(),
                ));
                clip.rebuild_peaks();
            }
        }
        Ok(format!("Applied {}", effect.label()))
    }

    /// Split any clip on the selected track crossing the current `playhead_secs`.
    pub fn split_at_playhead(&mut self) -> bool {
        let t_idx = self.selected_track;
        if t_idx >= self.tracks.len() {
            return false;
        }
        let ph = self.playhead_secs;
        let sr = self.sample_rate as f64;
        let Some(pos_idx) = self.tracks[t_idx]
            .clips
            .iter()
            .position(|c| ph > c.start_secs + 0.02 && ph < c.end_secs(self.sample_rate) - 0.02)
        else {
            return false;
        };

        self.push_undo();
        let clip = &mut self.tracks[t_idx].clips[pos_idx];
        let split_sample = (((ph - clip.start_secs) * sr).round() as usize).clamp(1, clip.samples.len() - 1);
        let right_samples = Arc::make_mut(&mut clip.samples).split_off(split_sample);
        let right_name = format!("{} (2)", clip.name);
        let right_color = clip.color_rgb;
        let right_gain = clip.gain_db;
        clip.rebuild_peaks();

        let id = self.next_id;
        self.next_id += 1;
        let mut right_clip = AudioClip::new(id, right_name, ph, right_samples);
        right_clip.color_rgb = right_color;
        right_clip.gain_db = right_gain;
        self.tracks[t_idx].clips.insert(pos_idx + 1, right_clip);
        self.selected_clip_id = Some(id);
        true
    }

    pub fn copy_selection(&mut self) -> bool {
        if let Some((a, b)) = self.selection_secs {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            if hi - lo >= 0.005 {
                let buf = self.render_track_range(self.selected_track, lo, hi);
                if !buf.is_empty() {
                    self.clipboard = Some(buf);
                    return true;
                }
            }
        }
        // Fallback: if no time range is highlighted, copy the selected audio clip directly!
        if let Some(cid) = self.selected_clip_id {
            for tr in &self.tracks {
                if let Some(c) = tr.clips.iter().find(|c| c.id == cid) {
                    if !c.samples.is_empty() {
                        self.clipboard = Some((*c.samples).clone());
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn delete_selection(&mut self, ripple: bool) -> bool {
        let Some((a, b)) = self.selection_secs else {
            return false;
        };
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        if hi - lo < 0.005 || self.selected_track >= self.tracks.len() {
            return false;
        }
        self.push_undo();
        let sr = self.sample_rate as f64;
        let mut new_clips = Vec::new();
        for mut clip in std::mem::take(&mut self.tracks[self.selected_track].clips) {
            let cs = clip.start_secs;
            let ce = clip.end_secs(self.sample_rate);
            if ce <= lo {
                new_clips.push(clip);
            } else if cs >= hi {
                if ripple {
                    clip.start_secs = (clip.start_secs - (hi - lo)).max(0.0);
                }
                new_clips.push(clip);
            } else {
                let i0 = (((lo - cs).max(0.0)) * sr).round() as usize;
                let i1 = (((hi - cs).max(0.0)) * sr).round() as usize;
                let i0 = i0.min(clip.samples.len());
                let i1 = i1.min(clip.samples.len());
                if ripple {
                    Arc::make_mut(&mut clip.samples).drain(i0..i1);
                    if !clip.samples.is_empty() {
                        if lo < cs {
                            clip.start_secs = lo;
                        }
                        clip.rebuild_peaks();
                        new_clips.push(clip);
                    }
                } else {
                    // Non-ripple delete splits around the removed gap
                    let tail = if i1 < clip.samples.len() {
                        Some(clip.samples[i1..].to_vec())
                    } else {
                        None
                    };
                    if i0 > 0 {
                        Arc::make_mut(&mut clip.samples).truncate(i0);
                        clip.rebuild_peaks();
                        new_clips.push(clip);
                    }
                    if let Some(ts) = tail {
                        let id = self.next_id;
                        self.next_id += 1;
                        let mut right = AudioClip::new(id, "Clip Split", hi, ts);
                        right.color_rgb = self.tracks[self.selected_track].color_rgb;
                        new_clips.push(right);
                    }
                }
            }
        }
        self.tracks[self.selected_track].clips = new_clips;
        self.playhead_secs = lo;
        self.selection_secs = None;
        true
    }

    pub fn cut_selection(&mut self) -> bool {
        if let Some((a, b)) = self.selection_secs {
            if (b - a).abs() >= 0.005 && self.copy_selection() {
                return self.delete_selection(true);
            }
        }
        // Fallback: cut the selected audio clip if no range is highlighted!
        if let Some(cid) = self.selected_clip_id {
            if self.copy_selection() {
                self.push_undo();
                for tr in &mut self.tracks {
                    tr.clips.retain(|c| c.id != cid);
                }
                self.selected_clip_id = None;
                return true;
            }
        }
        false
    }

    pub fn trim_to_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection_secs else {
            return false;
        };
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        if hi - lo < 0.01 {
            return false;
        }
        let buf = self.render_track_range(self.selected_track, lo, hi);
        if buf.is_empty() {
            return false;
        }
        self.push_undo();
        let id = self.next_id;
        self.next_id += 1;
        let mut clip = AudioClip::new(id, "Trimmed Audio", 0.0, buf);
        clip.color_rgb = self.tracks[self.selected_track].color_rgb;
        self.tracks[self.selected_track].clips = vec![clip];
        self.playhead_secs = 0.0;
        self.selection_secs = None;
        self.selected_clip_id = Some(id);
        true
    }

    pub fn paste_at_playhead(&mut self) -> bool {
        let Some(buf) = self.clipboard.clone() else {
            return false;
        };
        self.add_clip_to_track(self.selected_track, "Pasted Clip", self.playhead_secs, buf);
        true
    }

    /// Auto-Duck: lowers the selected track (e.g. music) whenever another unmuted track (e.g. voice) speaks!
    pub fn auto_duck_selected_track(&mut self, duck_db: f32, threshold_db: f32) -> Result<String, String> {
        if self.tracks.len() < 2 {
            return Err("Add a second track (e.g. Voice on Track 1, Music on Track 2) to Auto-Duck!".into());
        }
        let dur = self.total_duration_secs();
        if dur <= 0.01 {
            return Err("No audio in project.".into());
        }
        // Build sidechain guide from all OTHER non-muted tracks
        let sr = self.sample_rate as f64;
        let total_samps = (dur * sr).ceil() as usize;
        let mut sidechain = vec![0.0f32; total_samps];
        for (ti, tr) in self.tracks.iter().enumerate() {
            if ti == self.selected_track || tr.mute {
                continue;
            }
            let buf = self.render_track_range(ti, 0.0, dur);
            for (dst, s) in sidechain.iter_mut().zip(buf.iter()) {
                *dst = dst.max(s.0.abs().max(s.1.abs()));
            }
        }

        let thresh = 10.0f32.powf(threshold_db / 20.0);
        let duck_gain = 10.0f32.powf(-duck_db.abs() / 20.0);
        let atk = (-1.0 / (0.04 * self.sample_rate as f32)).exp();
        let rel = (-1.0 / (0.35 * self.sample_rate as f32)).exp();

        let mut env = 1.0f32;
        let mut gain_curve = vec![1.0f32; total_samps];
        for i in 0..total_samps {
            let target = if sidechain[i] >= thresh { duck_gain } else { 1.0 };
            let c = if target < env { atk } else { rel };
            env = target + c * (env - target);
            gain_curve[i] = env;
        }

        self.push_undo();
        for clip in &mut self.tracks[self.selected_track].clips {
            let c0 = (clip.start_secs * sr).round() as usize;
            for (i, s) in Arc::make_mut(&mut clip.samples).iter_mut().enumerate() {
                let g = gain_curve.get(c0 + i).copied().unwrap_or(1.0);
                s.0 *= g;
                s.1 *= g;
            }
            clip.rebuild_peaks();
        }
        Ok(format!("Auto-Ducked Track {} by -{:.1} dB", self.selected_track + 1, duck_db.abs()))
    }
}

/// Pure-Rust multi-format Audio Decoder: WAV (`hound`) + MP3 / OGG / FLAC / AAC / M4A / MP4-audio (`symphonia`)!
pub fn load_audio_file(path: &Path, target_sr: u32) -> Result<(Vec<(f32, f32)>, u32), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Fast path for WAV via hound
    if ext == "wav" {
        if let Ok(mut reader) = hound::WavReader::open(path) {
            let spec = reader.spec();
            let ch = spec.channels as usize;
            let raw: Vec<f32> = match spec.sample_format {
                hound::SampleFormat::Float => reader
                    .samples::<f32>()
                    .filter_map(Result::ok)
                    .collect(),
                hound::SampleFormat::Int => {
                    let scale = (1i64 << (spec.bits_per_sample.saturating_sub(1))) as f32;
                    reader
                        .samples::<i32>()
                        .filter_map(Result::ok)
                        .map(|v| (v as f32 / scale).clamp(-1.0, 1.0))
                        .collect()
                }
            };
            let mut stereo = Vec::with_capacity(raw.len() / ch.max(1));
            for frame in raw.chunks(ch.max(1)) {
                let l = frame[0];
                let r = if frame.len() >= 2 { frame[1] } else { l };
                stereo.push((l, r));
            }
            let out = if spec.sample_rate != target_sr && target_sr > 0 {
                resample_speed(&stereo, spec.sample_rate as f32 / target_sr as f32)
            } else {
                stereo
            };
            return Ok((out, if target_sr > 0 { target_sr } else { spec.sample_rate }));
        }
    }

    // Universal pure-Rust Symphonia decoder (MP3, OGG/Vorbis, FLAC, AAC, M4A, MP4 audio track, WAV fallback)
    let file = File::open(path).map_err(|e| format!("Cannot open audio file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if !ext.is_empty() {
        hint.with_extension(&ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Unsupported audio container: {e}"))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .ok_or_else(|| "No decodable audio track found in file".to_string())?;

    let track_id = track.id;
    let src_sr = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Audio codec init failed: {e}"))?;

    let mut stereo: Vec<(f32, f32)> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(_)) | Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let ch = spec.channels.count().max(1);
                let cap = decoded.capacity() as u64;
                if sample_buf.as_ref().map(|b| b.capacity() < cap as usize).unwrap_or(true) {
                    sample_buf = Some(SampleBuffer::<f32>::new(cap, spec));
                }
                if let Some(sb) = &mut sample_buf {
                    sb.copy_interleaved_ref(decoded);
                    for frame in sb.samples().chunks(ch) {
                        let l = frame[0];
                        let r = if frame.len() >= 2 { frame[1] } else { l };
                        stereo.push((l, r));
                    }
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }

    if stereo.is_empty() {
        return Err("Decoded 0 audio samples from file".into());
    }

    let final_sr = if target_sr > 0 { target_sr } else { src_sr };
    let out = if src_sr != final_sr {
        resample_speed(&stereo, src_sr as f32 / final_sr as f32)
    } else {
        stereo
    };
    Ok((out, final_sr))
}

/// Export stereo samples cleanly to uncompressed 16-bit or 32-bit float WAV via `hound`.
pub fn export_wav_file(
    path: &Path,
    samples: &[(f32, f32)],
    sample_rate: u32,
    float32: bool,
) -> Result<usize, String> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate,
        bits_per_sample: if float32 { 32 } else { 16 },
        sample_format: if float32 {
            hound::SampleFormat::Float
        } else {
            hound::SampleFormat::Int
        },
    };
    let mut writer =
        hound::WavWriter::create(path, spec).map_err(|e| format!("WAV create failed: {e}"))?;
    if float32 {
        for &(l, r) in samples {
            writer.write_sample(l.clamp(-1.0, 1.0)).map_err(|e| e.to_string())?;
            writer.write_sample(r.clamp(-1.0, 1.0)).map_err(|e| e.to_string())?;
        }
    } else {
        for &(l, r) in samples {
            writer
                .write_sample((l.clamp(-1.0, 1.0) * 32767.0) as i16)
                .map_err(|e| e.to_string())?;
            writer
                .write_sample((r.clamp(-1.0, 1.0) * 32767.0) as i16)
                .map_err(|e| e.to_string())?;
        }
    }
    writer.finalize().map_err(|e| e.to_string())?;
    let bytes = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
    Ok(bytes)
}
