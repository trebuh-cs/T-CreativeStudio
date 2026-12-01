use std::fs::File;
use std::io::{BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::jpeg::JpegEncoder;
use image::{AnimationDecoder, Delay, Frame, ImageReader, RgbaImage};

use crate::engine::Surface;

/// Locate `ffmpeg` on PATH or common Windows install locations (WinGet, Scoop, Choco, C:\ffmpeg).
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(out) = Command::new("ffmpeg").arg("-version").output() {
        if out.status.success() {
            return Some(PathBuf::from("ffmpeg"));
        }
    }
    let mut candidates = vec![
        PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"),
        PathBuf::from(r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"),
        PathBuf::from(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join(r"Microsoft\WinGet\Links\ffmpeg.exe"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(PathBuf::from(&profile).join(r"scoop\shims\ffmpeg.exe"));
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Encode a single RGBA `Surface` into compact JPEG bytes (used for low-RAM streaming MJPEG-AVI!).
pub fn encode_surface_jpeg(s: &Surface, jpeg_quality: u8) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((s.width * s.height * 3) as usize);
    for px in s.data.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    let mut buf = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, jpeg_quality.clamp(50, 98));
    let _ = enc.encode(&rgb, s.width, s.height, image::ExtendedColorType::Rgb8);
    buf
}

/// Pure-Rust MJPEG-AVI Video + 16-bit Stereo PCM Audio Writer!
/// Works 100% natively on EVERY Windows PC with ZERO external binaries required!
pub fn export_mjpeg_avi(
    path: &Path,
    frames: &[Surface],
    fps: f32,
    audio_stereo: &[(f32, f32)],
    audio_sr: u32,
    jpeg_quality: u8,
) -> Result<usize, String> {
    if frames.is_empty() {
        return Err("No frames to export".into());
    }
    let w = frames[0].width;
    let h = frames[0].height;
    use rayon::prelude::*;
    let jpeg_frames: Vec<Vec<u8>> = frames
        .par_iter()
        .map(|s| encode_surface_jpeg(s, jpeg_quality))
        .collect();
    export_mjpeg_avi_from_jpegs(path, w, h, &jpeg_frames, fps, audio_stereo, audio_sr)
}

/// Write an MJPEG-AVI container directly from pre-encoded compact JPEG frames (30-50× less RAM than raw RGBA!).
pub fn export_mjpeg_avi_from_jpegs(
    path: &Path,
    w: u32,
    h: u32,
    jpeg_frames: &[Vec<u8>],
    fps: f32,
    audio_stereo: &[(f32, f32)],
    audio_sr: u32,
) -> Result<usize, String> {
    if jpeg_frames.is_empty() {
        return Err("No frames to export".into());
    }
    let fps_i = fps.round().clamp(1.0, 120.0) as u32;
    let has_audio = !audio_stereo.is_empty() && audio_sr > 0;
    let num_frames = jpeg_frames.len() as u32;

    let max_frame_bytes = jpeg_frames.iter().map(|b| b.len() as u32).max().unwrap_or(0);
    let mut pcm_bytes: Vec<u8> = Vec::new();
    if has_audio {
        pcm_bytes.reserve(audio_stereo.len() * 4);
        for &(l, r) in audio_stereo {
            let li = (l.clamp(-1.0, 1.0) * 32767.0) as i16;
            let ri = (r.clamp(-1.0, 1.0) * 32767.0) as i16;
            pcm_bytes.extend_from_slice(&li.to_le_bytes());
            pcm_bytes.extend_from_slice(&ri.to_le_bytes());
        }
    }

    let file = File::create(path).map_err(|e| format!("AVI create failed: {e}"))?;
    let mut wtr = BufWriter::new(file);

    // Helper closures for RIFF chunks
    let write_fourcc = |w: &mut BufWriter<File>, s: &[u8; 4]| -> std::io::Result<()> {
        w.write_all(s)
    };
    let write_u32 = |w: &mut BufWriter<File>, v: u32| -> std::io::Result<()> {
        w.write_all(&v.to_le_bytes())
    };
    let write_u16 = |w: &mut BufWriter<File>, v: u16| -> std::io::Result<()> {
        w.write_all(&v.to_le_bytes())
    };

    let map_io = |e: std::io::Error| format!("AVI write error: {e}");

    // RIFF header placeholder
    write_fourcc(&mut wtr, b"RIFF").map_err(map_io)?;
    let riff_size_pos = wtr.stream_position().map_err(map_io)?;
    write_u32(&mut wtr, 0).map_err(map_io)?;
    write_fourcc(&mut wtr, b"AVI ").map_err(map_io)?;

    // LIST hdrl
    write_fourcc(&mut wtr, b"LIST").map_err(map_io)?;
    let hdrl_size_pos = wtr.stream_position().map_err(map_io)?;
    write_u32(&mut wtr, 0).map_err(map_io)?;
    let hdrl_start = wtr.stream_position().map_err(map_io)?;
    write_fourcc(&mut wtr, b"hdrl").map_err(map_io)?;

    // avih (56 bytes)
    write_fourcc(&mut wtr, b"avih").map_err(map_io)?;
    write_u32(&mut wtr, 56).map_err(map_io)?;
    let us_per_frame = 1_000_000u32 / fps_i;
    write_u32(&mut wtr, us_per_frame).map_err(map_io)?; // dwMicroSecPerFrame
    write_u32(&mut wtr, max_frame_bytes * fps_i).map_err(map_io)?; // dwMaxBytesPerSec
    write_u32(&mut wtr, 0).map_err(map_io)?; // dwPaddingGranularity
    write_u32(&mut wtr, 0x10).map_err(map_io)?; // AVIF_HASINDEX
    write_u32(&mut wtr, num_frames).map_err(map_io)?; // dwTotalFrames
    write_u32(&mut wtr, 0).map_err(map_io)?; // dwInitialFrames
    write_u32(&mut wtr, if has_audio { 2 } else { 1 }).map_err(map_io)?; // dwStreams
    write_u32(&mut wtr, max_frame_bytes).map_err(map_io)?; // dwSuggestedBufferSize
    write_u32(&mut wtr, w).map_err(map_io)?;
    write_u32(&mut wtr, h).map_err(map_io)?;
    for _ in 0..4 {
        write_u32(&mut wtr, 0).map_err(map_io)?;
    }

    // Video stream LIST strl
    write_fourcc(&mut wtr, b"LIST").map_err(map_io)?;
    let v_strl_size_pos = wtr.stream_position().map_err(map_io)?;
    write_u32(&mut wtr, 0).map_err(map_io)?;
    let v_strl_start = wtr.stream_position().map_err(map_io)?;
    write_fourcc(&mut wtr, b"strl").map_err(map_io)?;

    // strh (56 bytes)
    write_fourcc(&mut wtr, b"strh").map_err(map_io)?;
    write_u32(&mut wtr, 56).map_err(map_io)?;
    write_fourcc(&mut wtr, b"vids").map_err(map_io)?;
    write_fourcc(&mut wtr, b"MJPG").map_err(map_io)?;
    write_u32(&mut wtr, 0).map_err(map_io)?; // flags
    write_u16(&mut wtr, 0).map_err(map_io)?; // priority
    write_u16(&mut wtr, 0).map_err(map_io)?; // language
    write_u32(&mut wtr, 0).map_err(map_io)?; // initial frames
    write_u32(&mut wtr, 1).map_err(map_io)?; // scale
    write_u32(&mut wtr, fps_i).map_err(map_io)?; // rate
    write_u32(&mut wtr, 0).map_err(map_io)?; // start
    write_u32(&mut wtr, num_frames).map_err(map_io)?; // length
    write_u32(&mut wtr, max_frame_bytes).map_err(map_io)?;
    write_u32(&mut wtr, 10000).map_err(map_io)?; // quality
    write_u32(&mut wtr, 0).map_err(map_io)?; // sample size
    write_u16(&mut wtr, 0).map_err(map_io)?;
    write_u16(&mut wtr, 0).map_err(map_io)?;
    write_u16(&mut wtr, w as u16).map_err(map_io)?;
    write_u16(&mut wtr, h as u16).map_err(map_io)?;

    // strf BITMAPINFOHEADER (40 bytes)
    write_fourcc(&mut wtr, b"strf").map_err(map_io)?;
    write_u32(&mut wtr, 40).map_err(map_io)?;
    write_u32(&mut wtr, 40).map_err(map_io)?;
    write_u32(&mut wtr, w).map_err(map_io)?;
    write_u32(&mut wtr, h).map_err(map_io)?;
    write_u16(&mut wtr, 1).map_err(map_io)?; // planes
    write_u16(&mut wtr, 24).map_err(map_io)?; // bitcount
    write_fourcc(&mut wtr, b"MJPG").map_err(map_io)?;
    write_u32(&mut wtr, w * h * 3).map_err(map_io)?;
    for _ in 0..4 {
        write_u32(&mut wtr, 0).map_err(map_io)?;
    }

    let v_strl_end = wtr.stream_position().map_err(map_io)?;
    wtr.seek(SeekFrom::Start(v_strl_size_pos)).map_err(map_io)?;
    write_u32(&mut wtr, (v_strl_end - v_strl_start) as u32).map_err(map_io)?;
    wtr.seek(SeekFrom::Start(v_strl_end)).map_err(map_io)?;

    // Optional Audio stream LIST strl (16-bit PCM stereo)
    if has_audio {
        let block_align = 4u16;
        let avg_bps = audio_sr * block_align as u32;
        let total_audio_samples = (pcm_bytes.len() / 4) as u32;

        write_fourcc(&mut wtr, b"LIST").map_err(map_io)?;
        let a_strl_size_pos = wtr.stream_position().map_err(map_io)?;
        write_u32(&mut wtr, 0).map_err(map_io)?;
        let a_strl_start = wtr.stream_position().map_err(map_io)?;
        write_fourcc(&mut wtr, b"strl").map_err(map_io)?;

        write_fourcc(&mut wtr, b"strh").map_err(map_io)?;
        write_u32(&mut wtr, 56).map_err(map_io)?;
        write_fourcc(&mut wtr, b"auds").map_err(map_io)?;
        write_u32(&mut wtr, 0).map_err(map_io)?;
        write_u32(&mut wtr, 0).map_err(map_io)?;
        write_u16(&mut wtr, 0).map_err(map_io)?;
        write_u16(&mut wtr, 0).map_err(map_io)?;
        write_u32(&mut wtr, 0).map_err(map_io)?;
        write_u32(&mut wtr, 1).map_err(map_io)?; // scale
        write_u32(&mut wtr, audio_sr).map_err(map_io)?; // rate
        write_u32(&mut wtr, 0).map_err(map_io)?;
        write_u32(&mut wtr, total_audio_samples).map_err(map_io)?;
        write_u32(&mut wtr, avg_bps / fps_i.max(1)).map_err(map_io)?;
        write_u32(&mut wtr, 0xFFFF_FFFF).map_err(map_io)?;
        write_u32(&mut wtr, block_align as u32).map_err(map_io)?;
        for _ in 0..4 {
            write_u16(&mut wtr, 0).map_err(map_io)?;
        }

        // WAVEFORMATEX (18 bytes)
        write_fourcc(&mut wtr, b"strf").map_err(map_io)?;
        write_u32(&mut wtr, 18).map_err(map_io)?;
        write_u16(&mut wtr, 1).map_err(map_io)?; // WAVE_FORMAT_PCM
        write_u16(&mut wtr, 2).map_err(map_io)?; // stereo
        write_u32(&mut wtr, audio_sr).map_err(map_io)?;
        write_u32(&mut wtr, avg_bps).map_err(map_io)?;
        write_u16(&mut wtr, block_align).map_err(map_io)?;
        write_u16(&mut wtr, 16).map_err(map_io)?;
        write_u16(&mut wtr, 0).map_err(map_io)?;

        let a_strl_end = wtr.stream_position().map_err(map_io)?;
        wtr.seek(SeekFrom::Start(a_strl_size_pos)).map_err(map_io)?;
        write_u32(&mut wtr, (a_strl_end - a_strl_start) as u32).map_err(map_io)?;
        wtr.seek(SeekFrom::Start(a_strl_end)).map_err(map_io)?;
    }

    let hdrl_end = wtr.stream_position().map_err(map_io)?;
    wtr.seek(SeekFrom::Start(hdrl_size_pos)).map_err(map_io)?;
    write_u32(&mut wtr, (hdrl_end - hdrl_start) as u32).map_err(map_io)?;
    wtr.seek(SeekFrom::Start(hdrl_end)).map_err(map_io)?;

    // LIST movi
    write_fourcc(&mut wtr, b"LIST").map_err(map_io)?;
    let movi_size_pos = wtr.stream_position().map_err(map_io)?;
    write_u32(&mut wtr, 0).map_err(map_io)?;
    let movi_start = wtr.stream_position().map_err(map_io)?;
    write_fourcc(&mut wtr, b"movi").map_err(map_io)?;

    let mut idx_entries: Vec<([u8; 4], u32, u32, u32)> = Vec::new();
    let samples_per_frame = if has_audio {
        (audio_sr as f64 / fps_i as f64).round() as usize
    } else {
        0
    };
    let mut audio_cursor = 0usize;

    for (fi, jpg) in jpeg_frames.iter().enumerate() {
        let rel_off = (wtr.stream_position().map_err(map_io)? - movi_start) as u32;
        write_fourcc(&mut wtr, b"00dc").map_err(map_io)?;
        write_u32(&mut wtr, jpg.len() as u32).map_err(map_io)?;
        wtr.write_all(jpg).map_err(map_io)?;
        if jpg.len() % 2 == 1 {
            wtr.write_all(&[0u8]).map_err(map_io)?;
        }
        idx_entries.push((*b"00dc", 0x10, rel_off, jpg.len() as u32));

        if has_audio && audio_cursor < pcm_bytes.len() {
            let chunk_bytes = if fi + 1 == jpeg_frames.len() {
                pcm_bytes.len() - audio_cursor
            } else {
                (samples_per_frame * 4).min(pcm_bytes.len() - audio_cursor)
            };
            if chunk_bytes > 0 {
                let a_off = (wtr.stream_position().map_err(map_io)? - movi_start) as u32;
                write_fourcc(&mut wtr, b"01wb").map_err(map_io)?;
                write_u32(&mut wtr, chunk_bytes as u32).map_err(map_io)?;
                wtr.write_all(&pcm_bytes[audio_cursor..audio_cursor + chunk_bytes])
                    .map_err(map_io)?;
                if chunk_bytes % 2 == 1 {
                    wtr.write_all(&[0u8]).map_err(map_io)?;
                }
                idx_entries.push((*b"01wb", 0x10, a_off, chunk_bytes as u32));
                audio_cursor += chunk_bytes;
            }
        }
    }

    let movi_end = wtr.stream_position().map_err(map_io)?;
    wtr.seek(SeekFrom::Start(movi_size_pos)).map_err(map_io)?;
    write_u32(&mut wtr, (movi_end - movi_start) as u32).map_err(map_io)?;
    wtr.seek(SeekFrom::Start(movi_end)).map_err(map_io)?;

    // idx1 chunk
    write_fourcc(&mut wtr, b"idx1").map_err(map_io)?;
    write_u32(&mut wtr, (idx_entries.len() * 16) as u32).map_err(map_io)?;
    for (id, flags, off, size) in idx_entries {
        write_fourcc(&mut wtr, &id).map_err(map_io)?;
        write_u32(&mut wtr, flags).map_err(map_io)?;
        write_u32(&mut wtr, off).map_err(map_io)?;
        write_u32(&mut wtr, size).map_err(map_io)?;
    }

    let end_pos = wtr.stream_position().map_err(map_io)?;
    wtr.seek(SeekFrom::Start(riff_size_pos)).map_err(map_io)?;
    write_u32(&mut wtr, (end_pos - 8) as u32).map_err(map_io)?;
    wtr.flush().map_err(map_io)?;

    Ok(end_pos as usize)
}

/// Export frames + optional audio as MP4 (H.264 + AAC) via FFmpeg if installed, or pure-Rust MJPEG-AVI fallback!
pub fn export_video_mp4_or_avi(
    path: &Path,
    frames: &[Surface],
    fps: f32,
    audio_stereo: &[(f32, f32)],
    audio_sr: u32,
) -> Result<(PathBuf, usize, bool), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "mp4" {
        // 1. Native Windows Media Foundation H.264 + AAC MP4 export (ZERO FFmpeg required!)
        #[cfg(windows)]
        {
            if let Ok(bytes) = super::win_mf::encode_mp4_native(path, frames, fps, audio_stereo, audio_sr) {
                if bytes > 1024 {
                    return Ok((path.to_path_buf(), bytes, true));
                }
            }
        }
        // 2. Optional FFmpeg fallback if installed
        if let Some(ffmpeg) = find_ffmpeg() {
            // Write temp MJPEG-AVI with audio then transcode cleanly to H.264 + AAC MP4!
            let tmp_avi = std::env::temp_dir().join("tcs_tmp_export.avi");
            export_mjpeg_avi(&tmp_avi, frames, fps, audio_stereo, audio_sr, 94)?;
            let status = Command::new(&ffmpeg)
                .args([
                    "-y",
                    "-i",
                    &tmp_avi.to_string_lossy(),
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-preset",
                    "fast",
                    "-crf",
                    "19",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "192k",
                    &path.to_string_lossy(),
                ])
                .status()
                .map_err(|e| format!("FFmpeg launch failed: {e}"))?;
            let _ = std::fs::remove_file(&tmp_avi);
            if status.success() {
                let bytes = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
                return Ok((path.to_path_buf(), bytes, true));
            }
        }
        // 3. Seamless pure-Rust fallback: save `.avi` next to requested path so user STILL gets playable video+audio!
        let avi_path = path.with_extension("avi");
        let bytes = export_mjpeg_avi(&avi_path, frames, fps, audio_stereo, audio_sr, 90)?;
        return Ok((avi_path, bytes, false));
    }

    let bytes = export_mjpeg_avi(path, frames, fps, audio_stereo, audio_sr, 90)?;
    Ok((path.to_path_buf(), bytes, false))
}

/// Streaming Animated GIF Writer (encodes each frame directly to disk — ZERO multi-GB RAM buffering!).
pub struct StreamingGifWriter {
    path: PathBuf,
    enc: GifEncoder<BufWriter<File>>,
    delay_ms: u32,
}

impl StreamingGifWriter {
    pub fn new(path: &Path, fps: f32) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("GIF create failed: {e}"))?;
        let mut enc = GifEncoder::new_with_speed(BufWriter::new(file), 10);
        enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        let delay_ms = (1000.0 / fps.clamp(1.0, 50.0)).round() as u32;
        Ok(Self {
            path: path.to_path_buf(),
            enc,
            delay_ms,
        })
    }

    pub fn write_frame(&mut self, surf: Surface) -> Result<(), String> {
        let img = RgbaImage::from_raw(surf.width, surf.height, surf.data)
            .ok_or_else(|| "Invalid RGBA frame buffer".to_string())?;
        let fr = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(self.delay_ms, 1));
        self.enc.encode_frame(fr).map_err(|e| format!("GIF encode error: {e}"))
    }

    pub fn finish(self) -> Result<usize, String> {
        let p = self.path.clone();
        drop(self.enc);
        Ok(std::fs::metadata(&p).map(|m| m.len() as usize).unwrap_or(0))
    }

    pub fn abort(self) {
        let p = self.path.clone();
        drop(self.enc);
        let _ = std::fs::remove_file(p);
    }
}

/// Export video frames as an Animated GIF (pure Rust).
pub fn export_video_gif(path: &Path, frames: &[Surface], fps: f32) -> Result<usize, String> {
    if frames.is_empty() {
        return Err("No frames to export".into());
    }
    let file = File::create(path).map_err(|e| format!("GIF create failed: {e}"))?;
    let mut enc = GifEncoder::new_with_speed(file, 10);
    enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
    let delay_ms = (1000.0 / fps.clamp(1.0, 50.0)).round() as u32;
    for s in frames {
        let img = RgbaImage::from_raw(s.width, s.height, s.data.clone())
            .ok_or_else(|| "Invalid RGBA frame buffer".to_string())?;
        let fr = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
        enc.encode_frame(fr).map_err(|e| format!("GIF encode error: {e}"))?;
    }
    drop(enc);
    let bytes = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
    Ok(bytes)
}

/// Pure-Rust decoder for MJPEG-AVI, Animated GIF, and FFmpeg-bridged MP4/MOV/MKV/WebM!
pub fn import_video_file(
    path: &Path,
    max_frames: usize,
) -> Result<(Vec<Surface>, f32, Option<(Vec<(f32, f32)>, u32)>), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // 1. Animated GIF (pure Rust)
    if ext == "gif" {
        let file = File::open(path).map_err(|e| format!("Cannot open GIF: {e}"))?;
        let dec = GifDecoder::new(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        let mut avg_ms = 100.0f32;
        for (i, fr) in dec.into_frames().enumerate() {
            if i >= max_frames {
                break;
            }
            if let Ok(f) = fr {
                let (num, den) = f.delay().numer_denom_ms();
                if den > 0 && num > 0 {
                    avg_ms = num as f32 / den as f32;
                }
                let rgba = f.into_buffer();
                out.push(Surface::from_rgba_vec(rgba.width(), rgba.height(), rgba.into_raw()));
            }
        }
        if out.is_empty() {
            return Err("GIF contained 0 frames".into());
        }
        let fps = (1000.0 / avg_ms.max(16.0)).clamp(1.0, 60.0);
        return Ok((out, fps, None));
    }

    // 2. Pure-Rust MJPEG-AVI reader (reads `00dc` JPEG frames + `01wb` 16-bit PCM audio!)
    if ext == "avi" {
        if let Ok(res) = read_mjpeg_avi(path, max_frames) {
            return Ok(res);
        }
    }

    // 3. Native Windows Media Foundation Decoder — imports .mp4, .mkv, .mov, .m4v, .webm, .wmv, .avi
    //    directly using Windows built-in codecs with ZERO external FFmpeg installation!
    let mut mf_err: Option<String> = None;
    #[cfg(windows)]
    {
        if matches!(
            ext.as_str(),
            "mp4" | "mkv" | "mov" | "m4v" | "webm" | "wmv" | "avi" | "asf" | "ts" | "mts"
        ) {
            match super::win_mf::decode_video_native(path, max_frames) {
                Ok(res) => return Ok(res),
                Err(e) => {
                    mf_err = Some(e);
                }
            }
        }
    }

    // 4. Optional FFmpeg bridge fallback (only if Media Foundation couldn't decode an exotic codec and FFmpeg is installed)
    if let Some(ffmpeg) = find_ffmpeg() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "tcs_vid_imp_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let pattern = tmp_dir.join("f_%05d.png");
        let wav_path = tmp_dir.join("audio.wav");
        let fps = 24.0f32;

        let st = Command::new(&ffmpeg)
            .args([
                "-y",
                "-i",
                &path.to_string_lossy(),
                "-vf",
                "fps=24,scale='min(1280,iw)':-2",
                "-vframes",
                &max_frames.to_string(),
                &pattern.to_string_lossy(),
            ])
            .status();

        if let Ok(s) = st {
            if s.success() {
                let _ = Command::new(&ffmpeg)
                    .args([
                        "-y",
                        "-i",
                        &path.to_string_lossy(),
                        "-vn",
                        "-ac",
                        "2",
                        "-ar",
                        "44100",
                        &wav_path.to_string_lossy(),
                    ])
                    .status();

                let mut frames = Vec::new();
                for i in 1..=max_frames {
                    let p = tmp_dir.join(format!("f_{i:05}.png"));
                    if !p.exists() {
                        break;
                    }
                    if let Ok(img) = ImageReader::open(&p).and_then(|r| r.decode().map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))) {
                        let rgba = img.to_rgba8();
                        frames.push(Surface::from_rgba_vec(rgba.width(), rgba.height(), rgba.into_raw()));
                    }
                }
                let audio = if wav_path.exists() {
                    crate::audio::load_audio_file(&wav_path, 44100).ok()
                } else {
                    None
                };
                let _ = std::fs::remove_dir_all(&tmp_dir);
                if !frames.is_empty() {
                    return Ok((frames, fps, audio));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    // 4. Fallback for static image dropped into video import
    if let Ok(img) = ImageReader::open(path).and_then(|r| r.decode().map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))) {
        let rgba = img.to_rgba8();
        return Ok((vec![Surface::from_rgba_vec(rgba.width(), rgba.height(), rgba.into_raw())], 30.0, None));
    }

    if let Some(err) = mf_err {
        return Err(format!(
            "Could not decode .{ext} video natively ({err}). If this uses a rare codec, ensure the codec is supported or convert to H.264 MP4/MKV."
        ));
    }

    Err(format!(
        "Unsupported video format .{ext}. Supported natively: .mp4, .mkv, .mov, .m4v, .webm, .wmv, .avi, .gif, images & audio!"
    ))
}

fn read_mjpeg_avi(
    path: &Path,
    max_frames: usize,
) -> Result<(Vec<Surface>, f32, Option<(Vec<(f32, f32)>, u32)>), String> {
    let mut data = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() < 64 || &data[0..4] != b"RIFF" || &data[8..12] != b"AVI " {
        return Err("Not a RIFF AVI file".into());
    }

    let mut fps = 30.0f32;
    let mut audio_sr = 44100u32;
    let mut frames = Vec::new();
    let mut audio_samples = Vec::new();

    // Parse header fps & audio sr + scan movi chunks cleanly
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]) as usize;
        let payload_start = pos + 8;
        let payload_end = (payload_start + size).min(data.len());
        if tag == b"LIST" && payload_start + 4 <= data.len() {
            let list_type = &data[payload_start..payload_start + 4];
            if list_type == b"hdrl" || list_type == b"strl" || list_type == b"movi" {
                pos = payload_start + 4;
                continue;
            }
        } else if tag == b"avih" && size >= 4 {
            let us = u32::from_le_bytes([data[payload_start], data[payload_start + 1], data[payload_start + 2], data[payload_start + 3]]);
            if us > 0 {
                fps = (1_000_000.0 / us as f32).clamp(1.0, 120.0);
            }
        } else if tag == b"strf" && size == 18 {
            let sr = u32::from_le_bytes([data[payload_start + 4], data[payload_start + 5], data[payload_start + 6], data[payload_start + 7]]);
            if (8000..=192000).contains(&sr) {
                audio_sr = sr;
            }
        } else if (tag == b"00dc" || tag == b"00db") && frames.len() < max_frames {
            if let Ok(img) = ImageReader::new(Cursor::new(&data[payload_start..payload_end]))
                .with_guessed_format()
                .map_err(|e| e.to_string())
                .and_then(|r| r.decode().map_err(|e| e.to_string()))
            {
                let rgba = img.to_rgba8();
                frames.push(Surface::from_rgba_vec(rgba.width(), rgba.height(), rgba.into_raw()));
            }
        } else if tag == b"01wb" {
            for ch in data[payload_start..payload_end].chunks_exact(4) {
                let l = i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32768.0;
                let r = i16::from_le_bytes([ch[2], ch[3]]) as f32 / 32768.0;
                audio_samples.push((l, r));
            }
        }
        pos = payload_end + (size % 2);
    }

    if frames.is_empty() {
        return Err("No MJPEG frames decoded from AVI".into());
    }
    let audio = if audio_samples.is_empty() {
        None
    } else {
        Some((audio_samples, audio_sr))
    };
    Ok((frames, fps, audio))
}
