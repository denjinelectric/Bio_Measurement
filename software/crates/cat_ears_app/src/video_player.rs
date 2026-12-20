//! Synchronized Replay video decoder backed by Win32 Media Foundation (`IMFSourceReader`).
//!
//! Supports both native `camera.mp4` (H.264) recorded by `EEGraph` and legacy
//! `camera.webm` files recorded by the web-based system. Decoding runs on a single
//! persistent background thread that coalesces rapid scrub requests.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use egui::ColorImage;

struct DecodedFrame {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    seq: u64,
}

enum PlayerCmd {
    Open(PathBuf),
    Seek(f64),
    Close,
    Shutdown,
}

enum PlayerEvent {
    Opened,
    Error(String),
}

/// Persistent background video decoder bound to a Replay session's playhead.
pub struct ReplayVideoPlayer {
    cmd_tx: Sender<PlayerCmd>,
    event_rx: Receiver<PlayerEvent>,
    latest: Arc<Mutex<Option<DecodedFrame>>>,
    worker: Option<JoinHandle<()>>,
    has_video: bool,
    start_elapsed_s: f64,
    last_requested_s: f64,
    last_uploaded_seq: u64,
    last_error: Option<String>,
    texture: Option<egui::TextureHandle>,
}

impl Default for ReplayVideoPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayVideoPlayer {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let latest = Arc::new(Mutex::new(None));
        let latest_worker = Arc::clone(&latest);

        let worker = thread::Builder::new()
            .name("cat_ears_replay_vid".to_string())
            .spawn(move || player_worker_loop(cmd_rx, event_tx, latest_worker))
            .ok();

        Self {
            cmd_tx,
            event_rx,
            latest,
            worker,
            has_video: false,
            start_elapsed_s: 0.0,
            last_requested_s: -1.0,
            last_uploaded_seq: 0,
            last_error: None,
            texture: None,
        }
    }

    pub fn open(&mut self, path: &Path, start_elapsed_s: f64) {
        self.has_video = true;
        self.start_elapsed_s = start_elapsed_s;
        self.last_requested_s = -1.0;
        self.last_uploaded_seq = 0;
        self.last_error = None;
        self.texture = None;
        *self.latest.lock().unwrap() = None;
        let _ = self.cmd_tx.send(PlayerCmd::Open(path.to_path_buf()));
    }

    pub fn close(&mut self) {
        self.has_video = false;
        self.start_elapsed_s = 0.0;
        self.last_requested_s = -1.0;
        self.last_uploaded_seq = 0;
        self.last_error = None;
        self.texture = None;
        *self.latest.lock().unwrap() = None;
        let _ = self.cmd_tx.send(PlayerCmd::Close);
    }

    pub fn has_video(&self) -> bool {
        self.has_video
    }

    #[allow(dead_code)]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn update_for_playhead(
        &mut self,
        playhead_s: f64,
        ctx: &egui::Context,
    ) -> Option<&egui::TextureHandle> {
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                PlayerEvent::Opened => {
                    self.last_error = None;
                }
                PlayerEvent::Error(err) => {
                    self.has_video = false;
                    self.last_error = Some(err);
                }
            }
        }

        if self.has_video {
            let target_s = (playhead_s - self.start_elapsed_s).max(0.0);
            if self.last_requested_s < 0.0 || (target_s - self.last_requested_s).abs() >= 0.03 {
                self.last_requested_s = target_s;
                let _ = self.cmd_tx.send(PlayerCmd::Seek(target_s));
            }
        }

        let copy = {
            let g = self.latest.lock().unwrap();
            match g.as_ref() {
                Some(f) if f.seq != self.last_uploaded_seq => {
                    Some((f.width, f.height, f.rgb.clone(), f.seq))
                }
                _ => None,
            }
        };
        if let Some((w, h, rgb, seq)) = copy {
            let img = ColorImage::from_rgb([w as usize, h as usize], &rgb);
            if let Some(tex) = self.texture.as_mut() {
                tex.set(img, egui::TextureOptions::LINEAR);
            } else {
                self.texture =
                    Some(ctx.load_texture("replay_video", img, egui::TextureOptions::LINEAR));
            }
            self.last_uploaded_seq = seq;
        }
        self.texture.as_ref()
    }
}

impl Drop for ReplayVideoPlayer {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(PlayerCmd::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::mem::ManuallyDrop;
    use std::path::Path;
    use std::ptr;
    use windows::core::{GUID, HSTRING};
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFMediaBuffer, IMFMediaType, IMFSourceReader, MFCreateAttributes,
        MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Video, MFShutdown, MFStartup,
        MFVideoFormat_RGB32, MFSTARTUP_FULL, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE,
        MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
        MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
        MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::Variant::VT_I8;

    const VIDEO_STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    pub struct MfSession {
        co_init_ok: bool,
        mf_started: bool,
    }

    impl MfSession {
        pub fn init() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let co_init_ok = if hr == S_OK || hr == S_FALSE {
                true
            } else if hr == RPC_E_CHANGED_MODE {
                false
            } else {
                return Err(format!("COM 初期化エラー: 0x{:08X}", hr.0 as u32));
            };
            if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
                if co_init_ok {
                    unsafe { CoUninitialize() };
                }
                return Err(format!("Media Foundation 初期化エラー: {e}"));
            }
            Ok(Self {
                co_init_ok,
                mf_started: true,
            })
        }
    }

    impl Drop for MfSession {
        fn drop(&mut self) {
            if self.mf_started {
                let _ = unsafe { MFShutdown() };
            }
            if self.co_init_ok {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct BufferLockGuard<'a> {
        buffer: &'a IMFMediaBuffer,
    }

    impl Drop for BufferLockGuard<'_> {
        fn drop(&mut self) {
            let _ = unsafe { self.buffer.Unlock() };
        }
    }

    fn read_geometry(mt: &IMFMediaType) -> Result<(u32, u32, i32), String> {
        let size_u64 = unsafe { mt.GetUINT64(&MF_MT_FRAME_SIZE) }
            .map_err(|e| format!("MF_MT_FRAME_SIZE 取得エラー: {e}"))?;
        let width = (size_u64 >> 32) as u32;
        let height = (size_u64 & 0xFFFF_FFFF) as u32;
        if width == 0 || height == 0 {
            return Err(format!("無効な動画サイズ: {width}x{height}"));
        }
        let stride = unsafe { mt.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
            .map(|v| v as i32)
            .unwrap_or((width * 4) as i32);
        Ok((width, height, stride))
    }

    fn make_propvar_i64(val: i64) -> PROPVARIANT {
        PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_I8,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 { hVal: val },
                }),
            },
        }
    }

    type RawVideoFrame = (i64, u32, u32, Vec<u8>);

    pub struct MfVideoReader {
        path: std::path::PathBuf,
        reader: IMFSourceReader,
        width: u32,
        height: u32,
        stride: i32,
        cur_ts_100ns: i64,
        eof: bool,
        can_seek: bool,
    }

    impl MfVideoReader {
        pub fn open(path: &Path) -> Result<Self, String> {
            let mut attrs: Option<IMFAttributes> = None;
            unsafe { MFCreateAttributes(&mut attrs, 1) }
                .map_err(|e| format!("動画属性生成エラー: {e}"))?;
            let attrs = attrs.ok_or_else(|| "動画属性が null です".to_string())?;
            unsafe { attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1) }
                .map_err(|e| format!("ビデオ処理有効化エラー: {e}"))?;

            let url = HSTRING::from(path.to_string_lossy().as_ref());
            let reader = unsafe { MFCreateSourceReaderFromURL(&url, &attrs) }
                .map_err(|e| format!("動画オープンエラー: {e}"))?;

            let out_mt = unsafe { MFCreateMediaType() }
                .map_err(|e| format!("出力メディアタイプ生成エラー: {e}"))?;
            unsafe { out_mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }
                .map_err(|e| format!("MF_MT_MAJOR_TYPE 設定エラー: {e}"))?;
            unsafe { out_mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32) }
                .map_err(|e| format!("RGB32 設定エラー: {e}"))?;
            unsafe { reader.SetCurrentMediaType(VIDEO_STREAM, None, &out_mt) }
                .map_err(|e| format!("RGB32 出力設定エラー: {e}"))?;

            let cur_mt = unsafe { reader.GetCurrentMediaType(VIDEO_STREAM) }
                .map_err(|e| format!("出力形式取得エラー: {e}"))?;
            let (width, height, stride) = read_geometry(&cur_mt)?;
            let _ = unsafe { reader.SetStreamSelection(VIDEO_STREAM, true) };

            Ok(Self {
                path: path.to_path_buf(),
                reader,
                width,
                height,
                stride,
                cur_ts_100ns: -1,
                eof: false,
                can_seek: true,
            })
        }

        fn read_next_frame(&mut self) -> Result<Option<RawVideoFrame>, String> {
            for _ in 0..8 {
                let mut flags = 0u32;
                let mut ts_100ns = 0i64;
                let mut sample = None;
                unsafe {
                    self.reader.ReadSample(
                        VIDEO_STREAM,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut ts_100ns),
                        Some(&mut sample),
                    )
                }
                .map_err(|e| format!("動画フレーム取得エラー: {e}"))?;

                if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                    return Err("動画デコードエラー".to_string());
                }
                if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
                    if let Ok(cur_mt) = unsafe { self.reader.GetCurrentMediaType(VIDEO_STREAM) } {
                        if let Ok((w, h, s)) = read_geometry(&cur_mt) {
                            self.width = w;
                            self.height = h;
                            self.stride = s;
                        }
                    }
                }
                if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                    self.eof = true;
                    return Ok(None);
                }

                let Some(sample) = sample else {
                    continue;
                };

                let buffer = unsafe { sample.ConvertToContiguousBuffer() }
                    .map_err(|e| format!("動画バッファ変換エラー: {e}"))?;
                let mut ptr = ptr::null_mut::<u8>();
                let mut cur_len = 0u32;
                unsafe { buffer.Lock(&mut ptr, None, Some(&mut cur_len)) }
                    .map_err(|e| format!("動画バッファロックエラー: {e}"))?;
                let _unlock = BufferLockGuard { buffer: &buffer };

                if ptr.is_null() || cur_len == 0 {
                    continue;
                }

                let w = self.width as usize;
                let h = self.height as usize;
                let row_bytes = w.saturating_mul(4);
                let row_stride = if self.stride == 0 {
                    row_bytes
                } else {
                    self.stride.unsigned_abs() as usize
                };
                if row_stride < row_bytes {
                    continue;
                }

                let data = unsafe { std::slice::from_raw_parts(ptr, cur_len as usize) };
                let needed = row_stride
                    .saturating_mul(h.saturating_sub(1))
                    .saturating_add(row_bytes);
                if data.len() < needed {
                    continue;
                }

                let bottom_up = self.stride < 0;
                let mut rgb = vec![0u8; w * h * 3];
                for y in 0..h {
                    let src_y = if bottom_up { h - 1 - y } else { y };
                    let src_row = &data[src_y * row_stride..src_y * row_stride + row_bytes];
                    let dst_row = &mut rgb[y * w * 3..(y + 1) * w * 3];
                    for x in 0..w {
                        let s = x * 4;
                        let d = x * 3;
                        dst_row[d] = src_row[s + 2];
                        dst_row[d + 1] = src_row[s + 1];
                        dst_row[d + 2] = src_row[s];
                    }
                }
                self.cur_ts_100ns = ts_100ns;
                return Ok(Some((ts_100ns, self.width, self.height, rgb)));
            }
            Ok(None)
        }

        pub fn frame_at(&mut self, target_s: f64) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            let target_100ns = (target_s.max(0.0) * 10_000_000.0) as i64;
            let mut max_steps = 60usize;

            if self.cur_ts_100ns >= 0
                && (target_100ns < self.cur_ts_100ns
                    || (target_100ns - self.cur_ts_100ns) > 15_000_000)
            {
                let mut sought = false;
                if self.can_seek {
                    let pv = make_propvar_i64(target_100ns);
                    if unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &pv) }.is_ok() {
                        self.eof = false;
                        self.cur_ts_100ns = -1;
                        sought = true;
                    } else {
                        // Streaming/unindexed WebM does not support SetCurrentPosition (0xC00D36B2).
                        self.can_seek = false;
                    }
                }
                if !sought {
                    if target_100ns < self.cur_ts_100ns {
                        // Backward seek on unindexed stream: reopen from start and step forward.
                        let mut reopened = Self::open(&self.path)?;
                        reopened.can_seek = false;
                        *self = reopened;
                    }
                    max_steps = 1200;
                }
            } else if self.eof {
                return Ok(None);
            }

            let mut last_frame = None;
            for _ in 0..max_steps {
                match self.read_next_frame()? {
                    Some((ts, w, h, rgb)) => {
                        last_frame = Some((w, h, rgb));
                        if ts >= target_100ns {
                            break;
                        }
                    }
                    None => break,
                }
            }
            Ok(last_frame)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::Path;

    pub struct MfSession;
    impl MfSession {
        pub fn init() -> Result<Self, String> {
            Ok(Self)
        }
    }

    pub struct MfVideoReader;
    impl MfVideoReader {
        pub fn open(_path: &Path) -> Result<Self, String> {
            Err("動画再生は Windows のみ対応しています".to_string())
        }
        pub fn frame_at(&mut self, _target_s: f64) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            Ok(None)
        }
    }
}

fn player_worker_loop(
    cmd_rx: Receiver<PlayerCmd>,
    event_tx: Sender<PlayerEvent>,
    latest: Arc<Mutex<Option<DecodedFrame>>>,
) {
    let mut mf_session: Option<platform::MfSession> = None;
    let mut reader: Option<platform::MfVideoReader> = None;
    let mut seq = 0u64;

    while let Ok(first) = cmd_rx.recv() {

        let mut pending_open: Option<PathBuf> = None;
        let mut pending_seek: Option<f64> = None;
        let mut close_now = false;
        let mut exit_now = false;

        let mut handle_cmd = |c: PlayerCmd| match c {
            PlayerCmd::Open(p) => {
                pending_open = Some(p);
                pending_seek = Some(0.0);
                close_now = false;
            }
            PlayerCmd::Seek(t) => {
                pending_seek = Some(t);
            }
            PlayerCmd::Close => {
                pending_open = None;
                pending_seek = None;
                close_now = true;
            }
            PlayerCmd::Shutdown => {
                exit_now = true;
            }
        };

        handle_cmd(first);
        while let Ok(c) = cmd_rx.try_recv() {
            handle_cmd(c);
        }

        if exit_now {
            break;
        }
        if close_now {
            reader = None;
            continue;
        }

        if let Some(path) = pending_open {
            reader = None;
            if mf_session.is_none() {
                match platform::MfSession::init() {
                    Ok(s) => mf_session = Some(s),
                    Err(e) => {
                        let _ = event_tx.send(PlayerEvent::Error(e));
                        continue;
                    }
                }
            }
            match platform::MfVideoReader::open(&path) {
                Ok(r) => {
                    reader = Some(r);
                    seq = 0;
                    let _ = event_tx.send(PlayerEvent::Opened);
                }
                Err(e) => {
                    let _ = event_tx.send(PlayerEvent::Error(e));
                    continue;
                }
            }
        }

        if let (Some(r), Some(target_s)) = (reader.as_mut(), pending_seek) {
            match r.frame_at(target_s) {
                Ok(Some((w, h, rgb))) => {
                    seq += 1;
                    *latest.lock().unwrap() = Some(DecodedFrame {
                        width: w,
                        height: h,
                        rgb,
                        seq,
                    });
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = event_tx.send(PlayerEvent::Error(e));
                    reader = None;
                }
            }
        }
    }

    drop(reader);
    drop(mf_session);
}

#[cfg(all(test, windows))]
mod tests {
    use super::platform;
    use std::path::PathBuf;

    #[test]
    #[ignore = "requires Windows Media Foundation codecs and existing session_20261214_232518/camera.webm"]
    fn real_webm_and_mp4_roundtrip() {
        let _session = platform::MfSession::init().expect("init MF");

        // 1) Legacy web-recorded camera.webm decode + seek
        let webm = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("cat_ears_eeg")
            .join("recordings")
            .join("session_20261214_232518")
            .join("camera.webm");
        let mut wr = platform::MfVideoReader::open(&webm).expect("open camera.webm");
        let (w0, h0, rgb0) = wr.frame_at(0.0).expect("read t=0").expect("frame t=0");
        assert_eq!((w0, h0), (640, 360));
        assert_eq!(rgb0.len(), (w0 * h0 * 3) as usize);
        let (w2, h2, rgb2) = wr.frame_at(2.0).expect("seek t=2").expect("frame t=2");
        assert_eq!((w2, h2), (640, 360));
        assert_eq!(rgb2.len(), (w2 * h2 * 3) as usize);
        println!("WEBM OK: t=0 {}x{}, t=2 {}x{}", w0, h0, w2, h2);

        // 2) Native H.264 camera.mp4 encode + decode roundtrip
        let mp4 = std::env::temp_dir().join("eegraph_test_roundtrip.mp4");
        let _ = std::fs::remove_file(&mp4);
        let bytes = crate::camera::encode_test_mp4(&mp4, 640, 360).expect("encode mp4");
        assert!(bytes > 0, "expected non-empty mp4");
        let mut mr = platform::MfVideoReader::open(&mp4).expect("open encoded mp4");
        let (mw, mh, mrgb) = mr.frame_at(0.0).expect("read mp4 t=0").expect("mp4 frame");
        // H.264 macroblock padding rounds 360 -> 368 on some MF decoders.
        assert_eq!(mw, 640);
        assert!(mh == 360 || mh == 368, "unexpected mp4 height: {mh}");
        assert_eq!(mrgb.len(), (mw * mh * 3) as usize);
        let _ = std::fs::remove_file(&mp4);
        println!("MP4 ROUNDTRIP OK: {} bytes, {}x{}", bytes, mw, mh);
    }
}
