//! Crash-safe synchronized session recorder compatible with `software/cat_ears_eeg/recordings/`.

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::error::{CatEarsError, Result};
use crate::protocol::{adc_volts_to_input_uv, q4_to_adc_volts, RawSample};

/// Serialized status snapshot of the session recorder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecordingStatus {
    pub active: bool,
    pub elapsed_s: f64,
    pub last_seq: u32,
    pub session_dir: Option<PathBuf>,
    pub session_name: Option<String>,
    pub filepath: Option<PathBuf>,
    pub samples: u64,
    pub frames: u64,
    pub events: u64,
    pub video_filename: Option<String>,
    pub video_bytes: u64,
    pub video_chunks: u64,
    pub video_start_elapsed_s: f64,
}

/// Information returned when an event marker is recorded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarkerEvent {
    pub elapsed_s: f64,
    pub iso_time: String,
    pub seq: u32,
    pub marker: String,
}

/// Information returned when a synchronized JPEG frame is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedFrameInfo {
    pub frame_idx: u64,
    pub elapsed_s: f64,
    pub iso_time: String,
    pub seq: u32,
    pub filename: String,
    pub filepath: PathBuf,
}

/// Information returned when a video chunk is appended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoChunkInfo {
    pub filename: String,
    pub filepath: PathBuf,
    pub chunk_bytes: usize,
    pub total_bytes: u64,
    pub chunks: u64,
}

/// Information returned when a complete video file is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedVideoInfo {
    pub filename: String,
    pub filepath: PathBuf,
    pub size_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionMetaFile {
    session_name: String,
    start_iso: String,
    fs: u16,
    duration_s: f64,
    samples: u64,
    frames: u64,
    events: u64,
    video_filename: Option<String>,
    video_bytes: u64,
    video_chunks: u64,
    video_start_elapsed_s: f64,
    active: bool,
}

struct RecorderInner {
    output_dir: PathBuf,
    active: bool,
    session_dir: Option<PathBuf>,
    frames_dir: Option<PathBuf>,
    last_session_dir: Option<PathBuf>,
    stopped_at: Option<Instant>,

    eeg_writer: Option<csv::Writer<BufWriter<File>>>,
    eeg_path: Option<PathBuf>,
    frames_writer: Option<csv::Writer<BufWriter<File>>>,
    events_writer: Option<csv::Writer<BufWriter<File>>>,
    video_file: Option<File>,

    video_filename: Option<String>,
    video_bytes: u64,
    video_chunks: u64,
    video_start_elapsed_s: Option<f64>,

    fs: u16,
    start_at: Option<Instant>,
    start_iso: String,
    last_elapsed_s: f64,
    last_seq: u32,
    pending_marker: String,
    row_count: u64,
    frame_count: u64,
    event_count: u64,
    last_meta_write: Option<Instant>,
}

impl RecorderInner {
    fn new(output_dir: PathBuf) -> Self {
        Self {
            output_dir,
            active: false,
            session_dir: None,
            frames_dir: None,
            last_session_dir: None,
            stopped_at: None,
            eeg_writer: None,
            eeg_path: None,
            frames_writer: None,
            events_writer: None,
            video_file: None,
            video_filename: None,
            video_bytes: 0,
            video_chunks: 0,
            video_start_elapsed_s: None,
            fs: 250,
            start_at: None,
            start_iso: String::new(),
            last_elapsed_s: 0.0,
            last_seq: 0,
            pending_marker: String::new(),
            row_count: 0,
            frame_count: 0,
            event_count: 0,
            last_meta_write: None,
        }
    }

    fn current_elapsed(&self) -> f64 {
        if self.active {
            self.start_at
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(self.last_elapsed_s)
        } else {
            self.last_elapsed_s
        }
    }

    fn status(&self) -> RecordingStatus {
        let session_name = self
            .session_dir
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        RecordingStatus {
            active: self.active,
            elapsed_s: (self.current_elapsed() * 100.0).round() / 100.0,
            last_seq: self.last_seq,
            session_dir: self.session_dir.clone(),
            session_name,
            filepath: self.eeg_path.clone(),
            samples: self.row_count,
            frames: self.frame_count,
            events: self.event_count,
            video_filename: self.video_filename.clone(),
            video_bytes: self.video_bytes,
            video_chunks: self.video_chunks,
            video_start_elapsed_s: self.video_start_elapsed_s.unwrap_or(0.0),
        }
    }

    fn write_meta(&mut self, target_dir: Option<&Path>, active_override: Option<bool>) {
        let dir = match target_dir.or(self.session_dir.as_deref()) {
            Some(d) => d,
            None => return,
        };
        let is_active = active_override.unwrap_or(self.active);
        let duration = if is_active {
            self.current_elapsed().max(self.last_elapsed_s)
        } else {
            self.last_elapsed_s
        };
        let session_name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let meta = SessionMetaFile {
            session_name,
            start_iso: self.start_iso.clone(),
            fs: self.fs,
            duration_s: (duration * 1000.0).round() / 1000.0,
            samples: self.row_count,
            frames: self.frame_count,
            events: self.event_count,
            video_filename: self.video_filename.clone(),
            video_bytes: self.video_bytes,
            video_chunks: self.video_chunks,
            video_start_elapsed_s: self.video_start_elapsed_s.unwrap_or(0.0),
            active: is_active,
        };
        if let Ok(json) = serde_json::to_string_pretty(&meta) {
            let _ = fs::write(dir.join("meta.json"), json);
            self.last_meta_write = Some(Instant::now());
        }
    }
}

/// Thread-safe synchronized session recorder (EEG CSV, event markers, JPEG frames, video).
#[derive(Clone)]
pub struct SessionRecorder {
    inner: Arc<Mutex<RecorderInner>>,
}

impl SessionRecorder {
    pub fn new(output_dir: impl Into<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RecorderInner::new(output_dir.into()))),
        }
    }

    pub fn output_dir(&self) -> PathBuf {
        self.inner.lock().unwrap().output_dir.clone()
    }

    /// Update the active recordings directory (rejected while a recording session is active).
    pub fn set_output_dir(&self, dir: impl Into<PathBuf>) -> Result<PathBuf> {
        let mut g = self.inner.lock().unwrap();
        if g.active {
            return Err(CatEarsError::Other(
                "記録中はデータフォルダを変更できません".to_string(),
            ));
        }
        let target = dir.into();
        fs::create_dir_all(&target)?;
        g.output_dir = target.clone();
        Ok(target)
    }

    /// Start a new recording session directory under `output_dir`.
    pub fn start(&self, fs_hz: u16) -> Result<RecordingStatus> {
        let mut g = self.inner.lock().unwrap();
        if g.active {
            return Ok(g.status());
        }

        let now = Local::now();
        let stamp = now.format("%Y%m%d_%H%M%S").to_string();
        let mut session_dir = g.output_dir.join(format!("session_{stamp}"));
        // Avoid accidental collision if restarted within the same second.
        if session_dir.exists() {
            let ms = now.format("%3f").to_string();
            session_dir = g.output_dir.join(format!("session_{stamp}_{ms}"));
        }
        let frames_dir = session_dir.join("frames");
        fs::create_dir_all(&frames_dir)?;

        let eeg_path = session_dir.join("eeg.csv");
        let mut eeg_writer = csv::Writer::from_writer(BufWriter::new(File::create(&eeg_path)?));
        eeg_writer.write_record([
            "elapsed_s",
            "iso_time",
            "seq",
            "ch1_adc_v",
            "ch2_adc_v",
            "ch1_uv",
            "ch2_uv",
            "flags",
            "marker",
        ])?;
        eeg_writer.flush()?;

        let mut frames_writer =
            csv::Writer::from_writer(BufWriter::new(File::create(session_dir.join("frames.csv"))?));
        frames_writer.write_record([
            "frame_idx",
            "elapsed_s",
            "iso_time",
            "seq",
            "filename",
            "marker",
        ])?;
        frames_writer.flush()?;

        let mut events_writer =
            csv::Writer::from_writer(BufWriter::new(File::create(session_dir.join("events.csv"))?));
        events_writer.write_record(["elapsed_s", "iso_time", "seq", "marker"])?;
        events_writer.flush()?;

        g.session_dir = Some(session_dir.clone());
        g.frames_dir = Some(frames_dir);
        g.last_session_dir = Some(session_dir);
        g.stopped_at = None;
        g.eeg_writer = Some(eeg_writer);
        g.eeg_path = Some(eeg_path);
        g.frames_writer = Some(frames_writer);
        g.events_writer = Some(events_writer);
        g.video_file = None;
        g.video_filename = None;
        g.video_bytes = 0;
        g.video_chunks = 0;
        g.video_start_elapsed_s = None;

        g.fs = if fs_hz == 0 { 250 } else { fs_hz };
        g.start_at = Some(Instant::now());
        g.start_iso = now.format("%Y-%m-%dT%H:%M:%S").to_string();
        g.last_elapsed_s = 0.0;
        g.last_seq = 0;
        g.pending_marker.clear();
        g.row_count = 0;
        g.frame_count = 0;
        g.event_count = 0;
        g.active = true;
        g.write_meta(None, None);

        Ok(g.status())
    }

    /// Write a batch of raw telemetry samples to `eeg.csv` (no-op if inactive).
    pub fn write_samples(&self, samples: &[RawSample]) {
        if samples.is_empty() {
            return;
        }
        let mut g = self.inner.lock().unwrap();
        if !g.active || g.eeg_writer.is_none() {
            return;
        }

        let elapsed = g.current_elapsed();
        g.last_elapsed_s = elapsed;
        let elapsed_str = format!("{elapsed:.6}");
        let iso_now = Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string();
        let marker = std::mem::take(&mut g.pending_marker);
        let had_marker = !marker.is_empty();

        let prev_row_count = g.row_count;
        let mut last_seq = g.last_seq;
        let mut wrote = 0u64;
        if let Some(writer) = g.eeg_writer.as_mut() {
            for (idx, s) in samples.iter().enumerate() {
                let v1 = q4_to_adc_volts(s.ch1_q4);
                let v2 = q4_to_adc_volts(s.ch2_q4);
                let uv1 = adc_volts_to_input_uv(v1, true);
                let uv2 = adc_volts_to_input_uv(v2, true);
                let row_marker = if idx == 0 { marker.as_str() } else { "" };
                let _ = writer.write_record([
                    elapsed_str.as_str(),
                    iso_now.as_str(),
                    &s.seq.to_string(),
                    &format!("{v1:.6}"),
                    &format!("{v2:.6}"),
                    &format!("{uv1:.3}"),
                    &format!("{uv2:.3}"),
                    &s.flags.to_string(),
                    row_marker,
                ]);
                last_seq = s.seq;
                wrote += 1;
            }
            if had_marker || (prev_row_count + wrote) % 50 < wrote {
                let _ = writer.flush();
            }
        }
        g.last_seq = last_seq;
        g.row_count += wrote;

        let need_meta = g
            .last_meta_write
            .map(|t| t.elapsed() >= Duration::from_secs(10))
            .unwrap_or(true);
        if need_meta {
            g.write_meta(None, None);
        }
    }

    /// Record an experimental event marker into `events.csv` and tag the next `eeg.csv` row.
    pub fn add_marker(&self, label: &str) -> Result<MarkerEvent> {
        let clean = label.trim();
        if clean.is_empty() {
            return Err(CatEarsError::Other("マーカー文字列が空です".to_string()));
        }

        let mut g = self.inner.lock().unwrap();
        if !g.active || g.events_writer.is_none() {
            return Err(CatEarsError::RecorderInactive);
        }

        let elapsed = g.current_elapsed();
        g.last_elapsed_s = elapsed;
        let iso_now = Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string();
        let seq = g.last_seq;

        if let Some(writer) = g.events_writer.as_mut() {
            writer.write_record([
                &format!("{elapsed:.6}"),
                iso_now.as_str(),
                &seq.to_string(),
                clean,
            ])?;
            writer.flush()?;
        }

        g.event_count += 1;
        if g.pending_marker.is_empty() {
            g.pending_marker = clean.to_string();
        } else {
            g.pending_marker.push_str("; ");
            g.pending_marker.push_str(clean);
        }
        g.write_meta(None, None);

        Ok(MarkerEvent {
            elapsed_s: (elapsed * 1_000_000.0).round() / 1_000_000.0,
            iso_time: iso_now,
            seq,
            marker: clean.to_string(),
        })
    }

    /// Save a synchronized JPEG snapshot frame into `frames/` and log it in `frames.csv`.
    pub fn save_frame(&self, jpeg_bytes: &[u8], marker: &str) -> Result<SavedFrameInfo> {
        if jpeg_bytes.is_empty() {
            return Err(CatEarsError::Other("画像データが空です".to_string()));
        }
        let clean_marker = marker.trim();

        let mut g = self.inner.lock().unwrap();
        if !g.active || g.frames_dir.is_none() || g.frames_writer.is_none() {
            return Err(CatEarsError::RecorderInactive);
        }

        let elapsed = g.current_elapsed();
        g.last_elapsed_s = elapsed;
        let iso_now = Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string();
        g.frame_count += 1;
        let idx = g.frame_count;
        let seq = g.last_seq;
        let filename = format!("frame_{idx:05}_t{elapsed:07.3}s_seq{seq}.jpg");
        let target = g.frames_dir.as_ref().unwrap().join(&filename);
        fs::write(&target, jpeg_bytes)?;

        if let Some(writer) = g.frames_writer.as_mut() {
            writer.write_record([
                &idx.to_string(),
                &format!("{elapsed:.6}"),
                iso_now.as_str(),
                &seq.to_string(),
                &format!("frames/{filename}"),
                clean_marker,
            ])?;
            writer.flush()?;
        }

        Ok(SavedFrameInfo {
            frame_idx: idx,
            elapsed_s: (elapsed * 1_000_000.0).round() / 1_000_000.0,
            iso_time: iso_now,
            seq,
            filename,
            filepath: target,
        })
    }

    /// Append a streaming video chunk to `camera.{ext}` (supports 30s post-stop grace window).
    pub fn append_video_chunk(
        &self,
        chunk_bytes: &[u8],
        ext: &str,
        start_elapsed: Option<f64>,
    ) -> Result<VideoChunkInfo> {
        if chunk_bytes.is_empty() {
            return Err(CatEarsError::Other("動画チャンクが空です".to_string()));
        }
        let clean_ext = sanitize_ext(ext);
        let filename = format!("camera.{clean_ext}");

        let mut g = self.inner.lock().unwrap();
        let target_path = if g.active && g.session_dir.is_some() {
            if g.video_start_elapsed_s.is_none() {
                let s = start_elapsed.unwrap_or_else(|| g.current_elapsed().max(0.0));
                g.video_start_elapsed_s = Some((s * 1000.0).round() / 1000.0);
            }
            let dir = g.session_dir.as_ref().unwrap().clone();
            let path = dir.join(&filename);
            if g.video_file.is_none() {
                let f = OpenOptions::new().create(true).append(true).open(&path)?;
                g.video_file = Some(f);
                g.video_filename = Some(filename.clone());
            }
            if let Some(vf) = g.video_file.as_mut() {
                vf.write_all(chunk_bytes)?;
                vf.flush()?;
            }
            g.video_bytes += chunk_bytes.len() as u64;
            g.video_chunks += 1;
            let need_meta = g
                .last_meta_write
                .map(|t| t.elapsed() >= Duration::from_secs(10))
                .unwrap_or(true);
            if need_meta {
                g.write_meta(None, None);
            }
            path
        } else if let (Some(last_dir), Some(stopped_at)) =
            (g.last_session_dir.clone(), g.stopped_at)
        {
            if stopped_at.elapsed() > Duration::from_secs(30) {
                return Err(CatEarsError::RecorderInactive);
            }
            if g.video_start_elapsed_s.is_none() {
                if let Some(s) = start_elapsed {
                    g.video_start_elapsed_s = Some((s * 1000.0).round() / 1000.0);
                }
            }
            let path = last_dir.join(&filename);
            let mut vf = OpenOptions::new().create(true).append(true).open(&path)?;
            vf.write_all(chunk_bytes)?;
            vf.flush()?;
            g.video_filename = Some(filename.clone());
            g.video_bytes += chunk_bytes.len() as u64;
            g.video_chunks += 1;
            g.write_meta(Some(&last_dir), Some(false));
            path
        } else {
            return Err(CatEarsError::RecorderInactive);
        };

        Ok(VideoChunkInfo {
            filename,
            filepath: target_path,
            chunk_bytes: chunk_bytes.len(),
            total_bytes: g.video_bytes,
            chunks: g.video_chunks,
        })
    }

    /// Save a complete video file `camera.{ext}` into the current or recently stopped session.
    pub fn save_video(&self, video_bytes: &[u8], ext: &str) -> Result<SavedVideoInfo> {
        if video_bytes.is_empty() {
            return Err(CatEarsError::Other("動画データが空です".to_string()));
        }
        let clean_ext = sanitize_ext(ext);
        let mut g = self.inner.lock().unwrap();
        let target_dir = if g.active {
            g.session_dir.clone()
        } else if let Some(stopped_at) = g.stopped_at {
            if stopped_at.elapsed() <= Duration::from_secs(30) {
                g.last_session_dir.clone()
            } else {
                None
            }
        } else {
            None
        }
        .ok_or(CatEarsError::RecorderInactive)?;

        if let Some(mut vf) = g.video_file.take() {
            let _ = vf.flush();
        }
        let filename = format!("camera.{clean_ext}");
        let target = target_dir.join(&filename);
        fs::write(&target, video_bytes)?;
        g.video_filename = Some(filename.clone());
        g.video_bytes = video_bytes.len() as u64;
        g.video_chunks = 1;
        let is_active = g.active;
        g.write_meta(Some(&target_dir), Some(is_active));

        Ok(SavedVideoInfo {
            filename,
            filepath: target,
            size_bytes: video_bytes.len(),
        })
    }

    /// Register a video file already written directly into the current (or recently stopped) session directory.
    pub fn register_video_file(
        &self,
        filename: &str,
        start_elapsed_s: f64,
    ) -> Result<SavedVideoInfo> {
        let mut g = self.inner.lock().unwrap();
        let target_dir = if g.active {
            g.session_dir.clone()
        } else if let Some(stopped_at) = g.stopped_at {
            if stopped_at.elapsed() <= Duration::from_secs(30) {
                g.last_session_dir.clone()
            } else {
                None
            }
        } else {
            None
        }
        .ok_or(CatEarsError::RecorderInactive)?;

        let clean_name = Path::new(filename)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "camera.mp4".to_string());
        let target = target_dir.join(&clean_name);
        let size_bytes = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        g.video_filename = Some(clean_name.clone());
        g.video_bytes = size_bytes;
        g.video_chunks = if size_bytes > 0 { 1 } else { 0 };
        g.video_start_elapsed_s = Some((start_elapsed_s * 1000.0).round() / 1000.0);
        let is_active = g.active;
        g.write_meta(Some(&target_dir), Some(is_active));

        Ok(SavedVideoInfo {
            filename: clean_name,
            filepath: target,
            size_bytes: size_bytes as usize,
        })
    }

    /// Stop recording, flush and close all file handles, and write final `meta.json`.
    pub fn stop(&self) -> RecordingStatus {
        let mut g = self.inner.lock().unwrap();
        if g.active {
            g.last_elapsed_s = g.current_elapsed();
            g.stopped_at = Some(Instant::now());
        }
        if let Some(mut w) = g.eeg_writer.take() {
            let _ = w.flush();
        }
        if let Some(mut w) = g.frames_writer.take() {
            let _ = w.flush();
        }
        if let Some(mut w) = g.events_writer.take() {
            let _ = w.flush();
        }
        if let Some(mut f) = g.video_file.take() {
            let _ = f.flush();
        }
        g.active = false;
        g.write_meta(None, Some(false));
        g.status()
    }

    pub fn status(&self) -> RecordingStatus {
        self.inner.lock().unwrap().status()
    }
}

fn sanitize_ext(ext: &str) -> String {
    let clean: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    if clean.is_empty() {
        "webm".to_string()
    } else {
        clean
    }
}
