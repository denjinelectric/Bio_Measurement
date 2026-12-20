//! Fast multi-hour session indexing, binary-search windowing, and replay controller.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::constants::{FLAG_CH1_HOLD, FLAG_CH1_SAT, FLAG_CH1_SETTLE, FLAG_CH2_HOLD, FLAG_CH2_SAT, FLAG_CH2_SETTLE};
use crate::dsp::{
    build_biquad_chain, compute_eeg_fft, compute_stats, nice_auto_scale, DspConfig, EegFftResult,
};
use crate::error::{CatEarsError, Result};
use crate::render_model::{
    compute_fft_y_max, downsample_minmax, ChannelRenderData, OverviewBin, PlotPoint, ReplayEvent,
    ReplayFrameEntry, ReplayRenderFrame, ViewConfig, YScale,
};

/// Single row parsed from `eeg.csv`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EegCsvRow {
    pub elapsed_s: f64,
    pub seq: u32,
    pub ch1_adc_v: f64,
    pub ch2_adc_v: f64,
    pub ch1_uv: f64,
    pub ch2_uv: f64,
    pub flags: u8,
}

/// Session summary metadata matching `server.py::_read_session_meta`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMeta {
    pub session_name: String,
    pub session_dir: PathBuf,
    pub start_iso: String,
    pub fs: u16,
    pub duration_s: f64,
    pub samples: u64,
    pub eeg_bytes: u64,
    pub frames: u64,
    pub events: u64,
    pub has_video: bool,
    pub video_filename: Option<String>,
    pub video_bytes: u64,
    pub video_start_elapsed_s: f64,
    pub active: bool,
}

fn is_valid_session_name(name: &str) -> bool {
    if !name.starts_with("session_") || name.len() <= 8 {
        return false;
    }
    name[8..]
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn resolve_session_dir(recordings_dir: &Path, session_name: &str) -> Result<PathBuf> {
    let clean = session_name.trim();
    if !is_valid_session_name(clean) {
        return Err(CatEarsError::SessionNotFound(clean.to_string()));
    }
    let candidate = recordings_dir.join(clean);
    if !candidate.is_dir() {
        return Err(CatEarsError::SessionNotFound(clean.to_string()));
    }
    let base_canon = fs::canonicalize(recordings_dir)?;
    let cand_canon = fs::canonicalize(&candidate)?;
    if !cand_canon.starts_with(&base_canon) {
        return Err(CatEarsError::SessionNotFound(clean.to_string()));
    }
    Ok(cand_canon)
}

fn parse_eeg_csv_row(line: &str) -> Option<EegCsvRow> {
    let mut parts = line.trim().split(',');
    let elapsed_s: f64 = parts.next()?.parse().ok()?;
    let _iso = parts.next()?;
    let seq: u32 = parts.next()?.parse().ok()?;
    let ch1_adc_v: f64 = parts.next()?.parse().ok()?;
    let ch2_adc_v: f64 = parts.next()?.parse().ok()?;
    let ch1_uv: f64 = parts.next()?.parse().ok()?;
    let ch2_uv: f64 = parts.next()?.parse().ok()?;
    let flags: u8 = parts.next()?.parse().ok()?;
    Some(EegCsvRow {
        elapsed_s,
        seq,
        ch1_adc_v,
        ch2_adc_v,
        ch1_uv,
        ch2_uv,
        flags,
    })
}

fn read_tail_elapsed(eeg_path: &Path) -> f64 {
    let Ok(mut f) = File::open(eeg_path) else {
        return 0.0;
    };
    let Ok(size) = f.seek(SeekFrom::End(0)) else {
        return 0.0;
    };
    if size == 0 {
        return 0.0;
    }
    if size > 8192 {
        let _ = f.seek(SeekFrom::Start(size - 8192));
    } else {
        let _ = f.seek(SeekFrom::Start(0));
    }
    let mut reader = BufReader::new(f);
    let mut skip = String::new();
    let _ = reader.read_line(&mut skip); // skip header or partial line

    let mut last_t = 0.0;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if let Some(r) = parse_eeg_csv_row(&line) {
                    last_t = r.elapsed_s;
                }
            }
        }
    }
    last_t
}

fn find_video_file(session_dir: &Path, preferred: Option<&str>) -> Option<PathBuf> {
    if let Some(pref) = preferred {
        if let Some(name) = Path::new(pref).file_name() {
            let p = session_dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    for ext in ["webm", "mp4", "mkv"] {
        let p = session_dir.join(format!("camera.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Read metadata for a single session directory.
pub fn read_session_meta(session_dir: &Path) -> SessionMeta {
    let meta_json_path = session_dir.join("meta.json");
    let raw_meta: serde_json::Value = fs::read_to_string(&meta_json_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null);

    let eeg_path = session_dir.join("eeg.csv");
    let eeg_bytes = fs::metadata(&eeg_path).map(|m| m.len()).unwrap_or(0);

    let mut duration_s = raw_meta
        .get("duration_s")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if duration_s <= 0.0 && eeg_bytes > 0 {
        duration_s = read_tail_elapsed(&eeg_path);
    }

    let preferred_video = raw_meta.get("video_filename").and_then(|v| v.as_str());
    let video_path = find_video_file(session_dir, preferred_video);
    let video_bytes = video_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(0);

    let frames = raw_meta
        .get("frames")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| {
            let frames_dir = session_dir.join("frames");
            fs::read_dir(frames_dir)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| {
                            e.path()
                                .extension()
                                .map(|ext| ext.eq_ignore_ascii_case("jpg"))
                                .unwrap_or(false)
                        })
                        .count() as u64
                })
                .unwrap_or(0)
        });

    let events = raw_meta
        .get("events")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| {
            let ev_path = session_dir.join("events.csv");
            File::open(ev_path)
                .map(|f| BufReader::new(f).lines().count().saturating_sub(1) as u64)
                .unwrap_or(0)
        });

    SessionMeta {
        session_name: session_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        session_dir: session_dir.to_path_buf(),
        start_iso: raw_meta
            .get("start_iso")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        fs: raw_meta
            .get("fs")
            .and_then(|v| v.as_u64())
            .map(|v| v as u16)
            .unwrap_or(250),
        duration_s: (duration_s * 1000.0).round() / 1000.0,
        samples: raw_meta
            .get("samples")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        eeg_bytes,
        frames,
        events,
        has_video: video_path.is_some() && video_bytes > 0,
        video_filename: video_path
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
        video_bytes,
        video_start_elapsed_s: raw_meta
            .get("video_start_elapsed_s")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        active: raw_meta
            .get("active")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}

/// List all valid `session_*` directories sorted newest-first.
pub fn list_sessions(recordings_dir: &Path) -> Vec<SessionMeta> {
    let Ok(rd) = fs::read_dir(recordings_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(is_valid_session_name)
                    .unwrap_or(false)
        })
        .collect();
    dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    dirs.iter().map(|d| read_session_meta(d)).collect()
}

/// Read event markers from `events.csv`.
pub fn read_events(session_dir: &Path) -> Vec<ReplayEvent> {
    let path = session_dir.join("events.csv");
    let Ok(mut rdr) = csv::Reader::from_path(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rec in rdr.records().flatten() {
        let elapsed_s = rec.get(0).and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let iso_time = rec.get(1).unwrap_or("").to_string();
        let seq = rec.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
        let marker = rec.get(3).unwrap_or("").to_string();
        out.push(ReplayEvent {
            elapsed_s,
            iso_time,
            seq,
            marker,
        });
    }
    out
}

/// Read snapshot frame entries from `frames.csv`.
pub fn read_frames(session_dir: &Path) -> Vec<ReplayFrameEntry> {
    let path = session_dir.join("frames.csv");
    let Ok(mut rdr) = csv::Reader::from_path(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rec in rdr.records().flatten() {
        let frame_idx = rec.get(0).and_then(|s| s.parse().ok()).unwrap_or(0);
        let elapsed_s = rec.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let iso_time = rec.get(2).unwrap_or("").to_string();
        let seq = rec.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
        let rel = rec.get(4).unwrap_or("").to_string();
        let marker = rec.get(5).unwrap_or("").to_string();
        let base_name = Path::new(&rel)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel.clone());
        let filepath = session_dir.join("frames").join(&base_name);
        out.push(ReplayFrameEntry {
            frame_idx,
            elapsed_s,
            iso_time,
            seq,
            filename: base_name,
            filepath,
            marker,
        });
    }
    out
}

/// Sample evenly spaced byte offsets in `eeg.csv` for fast multi-hour overview plotting.
pub fn read_eeg_overview(eeg_path: &Path, bins: usize) -> Result<(f64, Vec<OverviewBin>)> {
    if !eeg_path.is_file() {
        return Ok((0.0, Vec::new()));
    }
    let bins = bins.clamp(20, 2000);
    let mut duration_s = read_tail_elapsed(eeg_path);
    let mut out = Vec::with_capacity(bins);

    let mut f = File::open(eeg_path)?;
    let mut header = String::new();
    {
        let mut r = BufReader::new(&mut f);
        if r.read_line(&mut header)? == 0 {
            return Ok((0.0, Vec::new()));
        }
    }
    let header_end = header.len() as u64;
    let file_size = f.seek(SeekFrom::End(0))?;
    if file_size <= header_end {
        return Ok((duration_s, Vec::new()));
    }
    let data_bytes = file_size - header_end;
    let step = (data_bytes / bins as u64).max(1);
    let mut last_t = -1.0f64;
    let mut snippet = Vec::with_capacity(20);
    let mut line = String::new();

    for b in 0..bins as u64 {
        let pos = header_end + b * step;
        if pos >= file_size {
            break;
        }
        f.seek(SeekFrom::Start(pos))?;
        let mut r = BufReader::new(&mut f);
        if pos > header_end {
            line.clear();
            let _ = r.read_line(&mut line);
        }
        snippet.clear();
        for _ in 0..20 {
            line.clear();
            match r.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Some(row) = parse_eeg_csv_row(&line) {
                        snippet.push(row);
                    }
                }
            }
        }
        if snippet.is_empty() {
            continue;
        }
        let t_mid = snippet[snippet.len() / 2].elapsed_s;
        if t_mid <= last_t {
            continue;
        }
        last_t = t_mid;

        let n = snippet.len() as f64;
        let m1 = snippet.iter().map(|s| s.ch1_uv).sum::<f64>() / n;
        let m2 = snippet.iter().map(|s| s.ch2_uv).sum::<f64>() / n;
        let rms1 = (snippet.iter().map(|s| (s.ch1_uv - m1).powi(2)).sum::<f64>() / n).sqrt();
        let rms2 = (snippet.iter().map(|s| (s.ch2_uv - m2).powi(2)).sum::<f64>() / n).sqrt();
        let dc1 = snippet.iter().map(|s| s.ch1_adc_v).sum::<f64>() / n;
        let dc2 = snippet.iter().map(|s| s.ch2_adc_v).sum::<f64>() / n;
        let sat = snippet.iter().any(|s| (s.flags & 0x0C) != 0);

        out.push(OverviewBin {
            t: (t_mid * 1000.0).round() / 1000.0,
            ch1_rms_uv: (rms1 * 100.0).round() / 100.0,
            ch2_rms_uv: (rms2 * 100.0).round() / 100.0,
            ch1_dc_v: (dc1 * 1000.0).round() / 1000.0,
            ch2_dc_v: (dc2 * 1000.0).round() / 1000.0,
            sat,
        });
    }

    if let Some(last) = out.last() {
        if last.t > duration_s {
            duration_s = last.t;
        }
    }
    Ok(((duration_s * 1000.0).round() / 1000.0, out))
}

/// Binary-search byte offsets in `eeg.csv` and return rows within
/// `[t_center - win_s/2 - pad_s, t_center + win_s/2 + 0.5]`.
pub fn read_eeg_window(
    eeg_path: &Path,
    t_center: f64,
    win_s: f64,
    pad_s: f64,
    max_rows: usize,
) -> Result<Vec<EegCsvRow>> {
    if !eeg_path.is_file() {
        return Ok(Vec::new());
    }
    let t_start = (t_center - win_s * 0.5 - pad_s).max(0.0);
    let t_end = (t_center + win_s * 0.5 + 0.5).max(t_start + 0.5);

    let mut f = File::open(eeg_path)?;
    let mut header = String::new();
    {
        let mut r = BufReader::new(&mut f);
        if r.read_line(&mut header)? == 0 {
            return Ok(Vec::new());
        }
    }
    let header_end = header.len() as u64;
    let file_size = f.seek(SeekFrom::End(0))?;
    if file_size <= header_end {
        return Ok(Vec::new());
    }

    let mut lo = header_end;
    let mut hi = file_size;
    let mut best_pos = header_end;
    let mut line = String::new();

    if t_start > 0.0 {
        for _ in 0..40 {
            if hi.saturating_sub(lo) <= 4096 {
                break;
            }
            let mid = (lo + hi) / 2;
            f.seek(SeekFrom::Start(mid))?;
            let mut r = BufReader::new(&mut f);
            let mut offset = mid;
            if mid > header_end {
                line.clear();
                offset += r.read_line(&mut line)? as u64;
            }
            let line_pos = offset;
            line.clear();
            let n = r.read_line(&mut line)?;
            if n == 0 {
                hi = mid;
                continue;
            }
            match parse_eeg_csv_row(&line) {
                None => hi = mid,
                Some(parsed) => {
                    if parsed.elapsed_s < t_start {
                        best_pos = line_pos;
                        lo = line_pos;
                    } else {
                        hi = mid;
                    }
                }
            }
        }
    }

    let scan_start = best_pos.saturating_sub(4096).max(header_end);
    f.seek(SeekFrom::Start(scan_start))?;
    let mut r = BufReader::new(f);
    if scan_start > header_end {
        line.clear();
        let _ = r.read_line(&mut line);
    }

    let mut rows = Vec::new();
    while rows.len() < max_rows {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            break;
        }
        let Some(parsed) = parse_eeg_csv_row(&line) else {
            continue;
        };
        if parsed.elapsed_s < t_start {
            continue;
        }
        if parsed.elapsed_s > t_end {
            break;
        }
        rows.push(parsed);
    }
    Ok(rows)
}

/// Stateful controller for synchronized session replay, seeking, filtering, and FFT.
pub struct ReplayController {
    session_dir: Option<PathBuf>,
    meta: Option<SessionMeta>,
    events: Vec<ReplayEvent>,
    frames: Vec<ReplayFrameEntry>,
    overview: Vec<OverviewBin>,
    duration_s: f64,
    fs: u16,
    playing: bool,
    speed: f64,
    playhead_s: f64,
    dsp_cfg: DspConfig,

    raw_rows: Vec<EegCsvRow>,
    filt_t: Vec<f64>,
    filt1: Vec<f64>,
    filt2: Vec<f64>,
    raw_v1: Vec<f64>,
    raw_v2: Vec<f64>,
    win_min_t: f64,
    win_max_t: f64,

    cached_fft_t: f64,
    cached_fft1: Option<EegFftResult>,
    cached_fft2: Option<EegFftResult>,
    fft_dirty: bool,
}

impl Default for ReplayController {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayController {
    pub fn new() -> Self {
        Self {
            session_dir: None,
            meta: None,
            events: Vec::new(),
            frames: Vec::new(),
            overview: Vec::new(),
            duration_s: 0.0,
            fs: 250,
            playing: false,
            speed: 1.0,
            playhead_s: 0.0,
            dsp_cfg: DspConfig::default(),
            raw_rows: Vec::new(),
            filt_t: Vec::new(),
            filt1: Vec::new(),
            filt2: Vec::new(),
            raw_v1: Vec::new(),
            raw_v2: Vec::new(),
            win_min_t: 0.0,
            win_max_t: -1.0,
            cached_fft_t: -1.0,
            cached_fft1: None,
            cached_fft2: None,
            fft_dirty: true,
        }
    }

    pub fn load_session(&mut self, recordings_dir: &Path, session_name: &str) -> Result<()> {
        let dir = resolve_session_dir(recordings_dir, session_name)?;
        let meta = read_session_meta(&dir);
        let events = read_events(&dir);
        let frames = read_frames(&dir);
        let (ov_dur, overview) = read_eeg_overview(&dir.join("eeg.csv"), 500)?;
        let duration_s = meta.duration_s.max(ov_dur).max(0.1);
        let fs = if meta.fs == 0 { 250 } else { meta.fs };

        self.session_dir = Some(dir);
        self.meta = Some(meta);
        self.events = events;
        self.frames = frames;
        self.overview = overview;
        self.duration_s = duration_s;
        self.fs = fs;
        self.playing = false;
        self.playhead_s = 0.0;
        self.raw_rows.clear();
        self.win_min_t = 0.0;
        self.win_max_t = -1.0;
        self.fft_dirty = true;
        self.ensure_window_loaded(0.0, 5.0, true)?;
        Ok(())
    }

    pub fn meta(&self) -> Option<&SessionMeta> {
        self.meta.as_ref()
    }

    pub fn events(&self) -> &[ReplayEvent] {
        &self.events
    }

    pub fn frames(&self) -> &[ReplayFrameEntry] {
        &self.frames
    }

    pub fn overview(&self) -> &[OverviewBin] {
        &self.overview
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn playhead_s(&self) -> f64 {
        self.playhead_s
    }

    pub fn duration_s(&self) -> f64 {
        self.duration_s
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn play(&mut self) {
        if self.session_dir.is_some() {
            self.playing = true;
        }
    }

    pub fn pause(&mut self) {
        self.playing = false;
    }

    pub fn toggle_play(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed.clamp(0.1, 32.0);
    }

    pub fn seek(&mut self, t: f64) {
        if self.session_dir.is_none() {
            return;
        }
        self.playhead_s = t.clamp(0.0, self.duration_s);
        self.fft_dirty = true;
    }

    pub fn jump_relative(&mut self, dt_s: f64) {
        self.seek(self.playhead_s + dt_s);
    }

    pub fn set_dsp_config(&mut self, cfg: DspConfig) {
        if self.dsp_cfg != cfg {
            self.dsp_cfg = cfg;
            self.apply_filter_to_cache();
            self.fft_dirty = true;
        }
    }

    pub fn dsp_config(&self) -> DspConfig {
        self.dsp_cfg
    }

    pub fn nearest_frame(&self, t: f64) -> Option<&ReplayFrameEntry> {
        self.frames.iter().min_by(|a, b| {
            (a.elapsed_s - t)
                .abs()
                .partial_cmp(&(b.elapsed_s - t).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// Advance playback time by `dt_s` seconds (call once per UI frame).
    pub fn tick(&mut self, dt_s: f64) {
        if self.playing && self.session_dir.is_some() {
            let clamped = dt_s.clamp(0.0, 0.2);
            self.playhead_s += clamped * self.speed;
            if self.playhead_s >= self.duration_s {
                self.playhead_s = self.duration_s;
                self.playing = false;
            }
        }
    }

    fn apply_filter_to_cache(&mut self) {
        let n = self.raw_rows.len();
        self.filt_t = Vec::with_capacity(n);
        self.filt1 = Vec::with_capacity(n);
        self.filt2 = Vec::with_capacity(n);
        self.raw_v1 = Vec::with_capacity(n);
        self.raw_v2 = Vec::with_capacity(n);

        let mut chain1 = build_biquad_chain(self.fs as f64, &self.dsp_cfg);
        let mut chain2 = build_biquad_chain(self.fs as f64, &self.dsp_cfg);
        let is_raw = self.dsp_cfg.filter_mode.is_raw();
        let invert = self.dsp_cfg.invert_polarity;

        for r in &self.raw_rows {
            self.filt_t.push(r.elapsed_s);
            self.raw_v1.push(r.ch1_adc_v);
            self.raw_v2.push(r.ch2_adc_v);
            if is_raw {
                self.filt1.push(r.ch1_adc_v);
                self.filt2.push(r.ch2_adc_v);
            } else {
                // `eeg.csv` stores `ch*_uv` already inverted (invert=true).
                let mut x1 = if invert { r.ch1_uv } else { -r.ch1_uv };
                let mut x2 = if invert { r.ch2_uv } else { -r.ch2_uv };
                for bq in &mut chain1 {
                    x1 = bq.process(x1);
                }
                for bq in &mut chain2 {
                    x2 = bq.process(x2);
                }
                self.filt1.push(x1);
                self.filt2.push(x2);
            }
        }
        self.fft_dirty = true;
    }

    fn ensure_window_loaded(&mut self, t_center: f64, timebase_s: f64, force: bool) -> Result<()> {
        let Some(dir) = self.session_dir.as_ref() else {
            return Ok(());
        };
        let half_vis = timebase_s.max(1.0) * 0.5;
        let need_min = (t_center - half_vis).max(0.0);
        let need_max = (t_center + half_vis).min(self.duration_s);
        let cached = !force
            && !self.raw_rows.is_empty()
            && self.win_min_t <= (need_min - 1.5).max(0.0)
            && self.win_max_t >= need_max + 1.5;
        if cached {
            return Ok(());
        }

        let max_rows = (((timebase_s * 2.0 + 12.0) * (self.fs.max(250) as f64)).ceil() as usize)
            .clamp(25_000, 100_000);
        let rows = read_eeg_window(
            &dir.join("eeg.csv"),
            t_center,
            24.0_f64.max(timebase_s * 2.0),
            5.0,
            max_rows,
        )?;
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            self.win_min_t = first.elapsed_s;
            self.win_max_t = last.elapsed_s;
        } else {
            self.win_min_t = t_center;
            self.win_max_t = t_center;
        }
        self.raw_rows = rows;
        self.apply_filter_to_cache();
        Ok(())
    }

    /// Build a complete render-ready snapshot for the current playhead and view configuration.
    pub fn render_frame(&mut self, view: &ViewConfig) -> ReplayRenderFrame {
        let timebase = view.timebase_sec.max(0.5);
        let _ = self.ensure_window_loaded(self.playhead_s, timebase, false);

        let is_raw = self.dsp_cfg.filter_mode.is_raw();
        let t_min = self.playhead_s - timebase * 0.5;
        let t_max = self.playhead_s + timebase * 0.5;

        let mut vis_t = Vec::new();
        let mut vis_y1 = Vec::new();
        let mut vis_y2 = Vec::new();
        let mut vis_r1 = Vec::new();
        let mut vis_r2 = Vec::new();
        let mut last_flags = 0u8;

        for (i, &ti) in self.filt_t.iter().enumerate() {
            if ti >= t_min && ti <= t_max {
                vis_t.push(ti);
                vis_y1.push(self.filt1[i]);
                vis_y2.push(self.filt2[i]);
                vis_r1.push(self.raw_v1[i]);
                vis_r2.push(self.raw_v2[i]);
                last_flags = self.raw_rows[i].flags;
            }
        }

        let build_ch = |ys: &[f64], rs: &[f64], is_ch2: bool| -> ChannelRenderData {
            let stats = compute_stats(ys, rs);
            let (y_min, y_max, mid_val, y_ticks) = if is_raw {
                (0.0, 3.3, 1.65, vec![0.0, 0.825, 1.65, 2.475, 3.3])
            } else {
                let span = match view.y_scale {
                    YScale::Auto => nice_auto_scale(stats.max_abs),
                    YScale::FixedUv(v) => v.max(1.0),
                };
                (-span, span, 0.0, vec![-span, -span * 0.5, 0.0, span * 0.5, span])
            };
            let points = match view.max_plot_points {
                Some(max_pts) if max_pts > 0 => downsample_minmax(&vis_t, ys, max_pts),
                _ => vis_t
                    .iter()
                    .zip(ys.iter())
                    .map(|(&x, &y)| PlotPoint { x, y })
                    .collect(),
            };
            let (settle_bit, sat_bit, hold_bit) = if is_ch2 {
                (FLAG_CH2_SETTLE, FLAG_CH2_SAT, FLAG_CH2_HOLD)
            } else {
                (FLAG_CH1_SETTLE, FLAG_CH1_SAT, FLAG_CH1_HOLD)
            };
            ChannelRenderData {
                points,
                x_min: t_min,
                x_max: t_max,
                y_min,
                y_max,
                y_ticks,
                mid_val,
                is_raw_mode: is_raw,
                stats,
                saturated: (last_flags & sat_bit) != 0,
                settling: (last_flags & settle_bit) != 0,
                hold: (last_flags & hold_bit) != 0,
            }
        };

        let ch1 = view
            .ch_view
            .show_ch1()
            .then(|| build_ch(&vis_y1, &vis_r1, false));
        let ch2 = view
            .ch_view
            .show_ch2()
            .then(|| build_ch(&vis_y2, &vis_r2, true));

        if !is_raw && (self.fft_dirty || (self.playhead_s - self.cached_fft_t).abs() >= 0.09) {
            let end_idx = self.filt_t.partition_point(|&t| t <= self.playhead_s);
            let fft_end = if end_idx >= 128 {
                end_idx
            } else {
                self.filt1.len().min(1024)
            };
            self.cached_fft1 = compute_eeg_fft(&self.filt1[..fft_end], self.fs as f64);
            self.cached_fft2 = compute_eeg_fft(&self.filt2[..fft_end], self.fs as f64);
            self.cached_fft_t = self.playhead_s;
            self.fft_dirty = false;
        }
        let fft1 = if is_raw {
            None
        } else {
            self.cached_fft1.clone()
        };
        let fft2 = if is_raw {
            None
        } else {
            self.cached_fft2.clone()
        };
        let fft_y_max = compute_fft_y_max(fft1.as_ref(), fft2.as_ref(), view.ch_view);

        ReplayRenderFrame {
            session_name: self
                .meta
                .as_ref()
                .map(|m| m.session_name.clone())
                .unwrap_or_default(),
            playhead_s: self.playhead_s,
            duration_s: self.duration_s,
            fs: self.fs,
            playing: self.playing,
            speed: self.speed,
            overview: self.overview.clone(),
            events: self.events.clone(),
            ch1,
            ch2,
            fft1,
            fft2,
            fft_y_max,
            nearest_frame: self.nearest_frame(self.playhead_s).cloned(),
        }
    }
}
