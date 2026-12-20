//! Native Windows webcam capture manager backed directly by Win32 Media Foundation.
//!
//! All COM / Media Foundation calls run on a single persistent background thread
//! (`cat_ears_cam`) initialized with `COINIT_MULTITHREADED` and `MFSTARTUP_FULL`.
//! Using `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING` allows Media Foundation to
//! convert native camera formats (e.g. NV12 / YUY2 / MJPG) straight into RGB32.

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Local;
use egui::ColorImage;
use image::codecs::jpeg::JpegEncoder;
use image::{ColorType, RgbImage};

/// Discovered camera device entry preserving its Media Foundation symbolic link.
#[derive(Debug, Clone)]
pub struct CameraDevice {
    pub symlink: String,
    pub label: String,
}

struct LatestFrame {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    seq: u64,
}

enum CamCmd {
    Scan,
    Start {
        symlink: String,
        label: String,
    },
    StartVideo {
        path: PathBuf,
        bitrate_kbps: u32,
        burn_overlay: bool,
    },
    StopVideo {
        reply: Sender<Result<u64, String>>,
    },
    Stop,
    Shutdown,
}

enum CamEvent {
    Devices(Vec<CameraDevice>),
    Started(String),
    Stopped,
    Error(String),
}

/// Persistent single-thread webcam controller with JPEG snapshot encoding.
pub struct CameraManager {
    devices: Vec<CameraDevice>,
    selected_idx: usize,
    running: bool,
    last_error: Option<String>,
    cmd_tx: Sender<CamCmd>,
    event_rx: Receiver<CamEvent>,
    latest: Arc<Mutex<Option<LatestFrame>>>,
    worker: Option<JoinHandle<()>>,
    last_uploaded_seq: u64,
    texture: Option<egui::TextureHandle>,
    last_snap_at: Option<Instant>,
    video_recording: bool,
}

impl Default for CameraManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraManager {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let latest = Arc::new(Mutex::new(None));
        let latest_worker = Arc::clone(&latest);

        let worker = thread::Builder::new()
            .name("cat_ears_cam".to_string())
            .spawn(move || camera_worker_loop(cmd_rx, event_tx, latest_worker))
            .ok();

        Self {
            devices: Vec::new(),
            selected_idx: 0,
            running: false,
            last_error: None,
            cmd_tx,
            event_rx,
            latest,
            worker,
            last_uploaded_seq: 0,
            texture: None,
            last_snap_at: None,
            video_recording: false,
        }
    }

    pub fn refresh_devices(&mut self) {
        let _ = self.cmd_tx.send(CamCmd::Scan);
    }

    /// Poll events from the persistent camera worker thread (non-blocking).
    /// Returns an optional toast message for status transitions.
    pub fn poll(&mut self) -> Option<String> {
        let mut toast = None;
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                CamEvent::Devices(list) => {
                    self.devices = list;
                    if self.selected_idx >= self.devices.len() {
                        self.selected_idx = 0;
                    }
                }
                CamEvent::Started(label) => {
                    self.running = true;
                    self.last_error = None;
                    self.last_snap_at = None;
                    toast = Some(format!("カメラ開始: {label}"));
                }
                CamEvent::Stopped => {
                    self.running = false;
                    self.last_snap_at = None;
                }
                CamEvent::Error(msg) => {
                    self.running = false;
                    self.last_error = Some(msg.clone());
                    toast = Some(msg);
                }
            }
        }
        toast
    }

    pub fn devices(&self) -> &[CameraDevice] {
        &self.devices
    }

    pub fn selected_idx(&self) -> usize {
        self.selected_idx
    }

    pub fn set_selected_idx(&mut self, idx: usize) {
        if idx < self.devices.len() {
            self.selected_idx = idx;
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.clone()
    }

    pub fn reset_snap_timer(&mut self) {
        self.last_snap_at = None;
    }

    pub fn should_take_periodic_snap(&mut self, fps: f32) -> bool {
        if !self.running || fps <= 0.0 {
            return false;
        }
        let interval = Duration::from_secs_f32((1.0 / fps).max(0.25));
        match self.last_snap_at {
            None => {
                self.last_snap_at = Some(Instant::now());
                true
            }
            Some(last) if last.elapsed() >= interval => {
                self.last_snap_at = Some(Instant::now());
                true
            }
            _ => false,
        }
    }

    pub fn start(&mut self) -> Result<String, String> {
        let Some(dev) = self.devices.get(self.selected_idx).cloned() else {
            self.refresh_devices();
            return Err("カメラが見つかりません".to_string());
        };
        self.last_error = None;
        self.last_uploaded_seq = 0;
        *self.latest.lock().unwrap() = None;
        let _ = self.cmd_tx.send(CamCmd::Start {
            symlink: dev.symlink,
            label: dev.label.clone(),
        });
        Ok(format!("カメラ起動中: {}", dev.label))
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.video_recording = false;
        self.last_snap_at = None;
        let _ = self.cmd_tx.send(CamCmd::Stop);
    }

    pub fn is_video_recording(&self) -> bool {
        self.video_recording
    }

    pub fn start_video_recording(&mut self, path: PathBuf, bitrate_kbps: u32, burn_overlay: bool) {
        if !self.running {
            return;
        }
        self.video_recording = true;
        let _ = self.cmd_tx.send(CamCmd::StartVideo {
            path,
            bitrate_kbps,
            burn_overlay,
        });
    }

    pub fn stop_video_recording(&mut self) -> Option<Result<u64, String>> {
        if !self.video_recording {
            return None;
        }
        self.video_recording = false;
        let (tx, rx) = mpsc::channel();
        let _ = self.cmd_tx.send(CamCmd::StopVideo { reply: tx });
        rx.recv_timeout(Duration::from_secs(3)).ok()
    }

    /// Upload any newly captured frame into an `egui::TextureHandle` and return it for preview.
    pub fn update_texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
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
                    Some(ctx.load_texture("cam_preview", img, egui::TextureOptions::LINEAR));
            }
            self.last_uploaded_seq = seq;
        }
        self.texture.as_ref()
    }

    /// Encode the most recent frame as JPEG bytes (optionally drawing a dark bottom info strip).
    pub fn capture_jpeg(&self, burn_overlay: bool, overlay_text: Option<&str>) -> Option<Vec<u8>> {
        let (w, h, mut rgb) = {
            let g = self.latest.lock().unwrap();
            let f = g.as_ref()?;
            (f.width, f.height, f.rgb.clone())
        };

        if burn_overlay {
            let bar_h = 26u32.min(h);
            let y0 = h.saturating_sub(bar_h);
            for y in y0..h {
                for x in 0..w {
                    let idx = ((y * w + x) * 3) as usize;
                    if idx + 2 < rgb.len() {
                        rgb[idx] = (rgb[idx] as u16 / 3) as u8;
                        rgb[idx + 1] = (rgb[idx + 1] as u16 / 3) as u8;
                        rgb[idx + 2] = (rgb[idx + 2] as u16 / 3) as u8;
                    }
                }
            }
            let _ = (Local::now(), overlay_text);
        }

        let img = RgbImage::from_raw(w, h, rgb)?;
        let mut out = Cursor::new(Vec::new());
        let mut enc = JpegEncoder::new_with_quality(&mut out, 82);
        enc.encode(&img, w, h, ColorType::Rgb8.into()).ok()?;
        Some(out.into_inner())
    }
}

impl Drop for CameraManager {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(CamCmd::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::CameraDevice;
    use std::ffi::c_void;
    use std::ptr;
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::Media::MediaFoundation::{
        IMFActivate, IMFAttributes, IMFMediaBuffer, IMFMediaSource, IMFMediaType, IMFSourceReader,
        MFCreateAttributes, MFCreateDeviceSource, MFCreateMediaType,
        MFCreateSourceReaderFromMediaSource, MFEnumDeviceSources, MFMediaType_Video, MFShutdown,
        MFStartup, MFVideoFormat_RGB32, MFSTARTUP_FULL, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_MT_DEFAULT_STRIDE,
        MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
        MF_SOURCE_READERF_ERROR, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
        MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
    };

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

    fn read_allocated_string(
        attrs: &IMFAttributes,
        key: &windows::core::GUID,
    ) -> Result<String, String> {
        let mut pwstr = PWSTR::null();
        let mut len = 0u32;
        unsafe { attrs.GetAllocatedString(key, &mut pwstr, &mut len) }
            .map_err(|e| format!("属性文字列取得エラー: {e}"))?;
        if pwstr.is_null() {
            return Err("属性文字列ポインタが null です".to_string());
        }
        let s = unsafe { pwstr.to_string() }.map_err(|e| format!("UTF-16 変換エラー: {e}"));
        unsafe {
            CoTaskMemFree(Some(pwstr.0.cast::<c_void>()));
        }
        s
    }

    fn enum_activate_list() -> Result<Vec<IMFActivate>, String> {
        let mut attrs: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut attrs, 1) }
            .map_err(|e| format!("MFCreateAttributes エラー: {e}"))?;
        let attrs = attrs.ok_or_else(|| "IMFAttributes が null です".to_string())?;

        unsafe {
            attrs.SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
        }
        .map_err(|e| format!("デバイス種別属性設定エラー: {e}"))?;

        let mut pp_devices: *mut Option<IMFActivate> = ptr::null_mut();
        let mut count = 0u32;
        unsafe { MFEnumDeviceSources(&attrs, &mut pp_devices, &mut count) }
            .map_err(|e| format!("MFEnumDeviceSources エラー: {e}"))?;

        let mut list = Vec::with_capacity(count as usize);
        if !pp_devices.is_null() {
            for i in 0..(count as usize) {
                if let Some(act) = unsafe { ptr::read(pp_devices.add(i)) } {
                    list.push(act);
                }
            }
            unsafe {
                CoTaskMemFree(Some(pp_devices.cast::<c_void>()));
            }
        }
        Ok(list)
    }

    pub fn enumerate_devices() -> Result<Vec<CameraDevice>, String> {
        let activates = enum_activate_list()?;
        let mut devices = Vec::with_capacity(activates.len());
        for act in activates {
            let label = read_allocated_string(&act, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                .unwrap_or_else(|_| "Unknown Camera".to_string());
            if let Ok(symlink) =
                read_allocated_string(&act, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
            {
                devices.push(CameraDevice { symlink, label });
            }
        }
        Ok(devices)
    }

    fn read_format_geometry(mt: &IMFMediaType) -> Result<(u32, u32, i32), String> {
        let size_u64 = unsafe { mt.GetUINT64(&MF_MT_FRAME_SIZE) }
            .map_err(|e| format!("MF_MT_FRAME_SIZE 取得エラー: {e}"))?;
        let width = (size_u64 >> 32) as u32;
        let height = (size_u64 & 0xFFFF_FFFF) as u32;
        if width == 0 || height == 0 {
            return Err(format!("無効なフレームサイズ: {width}x{height}"));
        }
        let stride = unsafe { mt.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
            .map(|v| v as i32)
            .unwrap_or((width * 4) as i32);
        Ok((width, height, stride))
    }

    fn pick_preferred_native_type(reader: &IMFSourceReader) -> Option<IMFMediaType> {
        let mut best: Option<(i64, IMFMediaType)> = None;
        for idx in 0..64u32 {
            let Ok(mt) = (unsafe { reader.GetNativeMediaType(VIDEO_STREAM, idx) }) else {
                break;
            };
            let Ok(size_u64) = (unsafe { mt.GetUINT64(&MF_MT_FRAME_SIZE) }) else {
                continue;
            };
            let w = (size_u64 >> 32) as i64;
            let h = (size_u64 & 0xFFFF_FFFF) as i64;
            if w <= 0 || h <= 0 {
                continue;
            }
            let fps = unsafe { mt.GetUINT64(&MF_MT_FRAME_RATE) }
                .ok()
                .and_then(|fr| {
                    let num = fr >> 32;
                    let den = fr & 0xFFFF_FFFF;
                    (den > 0).then_some((num as f64) / (den as f64))
                })
                .unwrap_or(0.0);

            let is_16_9 = (w * 9 - h * 16).abs() <= 32;
            let aspect_penalty = if is_16_9 { 0 } else { 1500 };
            let res_penalty = (w - 960).abs() + (h - 540).abs();
            let range_penalty = if (640..=1280).contains(&w) { 0 } else { 2000 };
            let fps_penalty = ((fps - 30.0).abs() * 10.0) as i64;
            let score = aspect_penalty + range_penalty + res_penalty + fps_penalty;

            match &best {
                None => best = Some((score, mt)),
                Some((best_score, _)) if score < *best_score => best = Some((score, mt)),
                _ => {}
            }
        }
        best.map(|(_, mt)| mt)
    }

    fn open_media_source(symlink: &str) -> Result<IMFMediaSource, String> {
        let mut src_attrs: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut src_attrs, 2) }
            .map_err(|e| format!("MFCreateAttributes エラー: {e}"))?;
        let src_attrs = src_attrs.ok_or_else(|| "IMFAttributes が null です".to_string())?;

        let symlink_w = HSTRING::from(symlink);
        unsafe {
            src_attrs.SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
        }
        .map_err(|e| format!("デバイス種別設定エラー: {e}"))?;
        unsafe {
            src_attrs.SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                &symlink_w,
            )
        }
        .map_err(|e| format!("シンボリックリンク設定エラー: {e}"))?;

        let first_err = match unsafe { MFCreateDeviceSource(&src_attrs) } {
            Ok(src) => return Ok(src),
            Err(e) => e.to_string(),
        };

        // Fallback: re-enumerate and activate matching IMFActivate directly.
        let activates = enum_activate_list()?;
        for act in activates {
            if let Ok(link) =
                read_allocated_string(&act, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
            {
                if link == symlink {
                    return unsafe { act.ActivateObject::<IMFMediaSource>() }.map_err(|e| {
                        format!("カメラオープン失敗 ({first_err} / ActivateObject: {e})")
                    });
                }
            }
        }

        Err(format!("カメラオープン失敗: {first_err}"))
    }

    pub struct MfCamera {
        media_source: IMFMediaSource,
        source_reader: Option<IMFSourceReader>,
        width: u32,
        height: u32,
        stride: i32,
    }

    impl MfCamera {
        pub fn open(symlink: &str) -> Result<Self, String> {
            let media_source = open_media_source(symlink)?;

            let mut reader_attrs: Option<IMFAttributes> = None;
            unsafe { MFCreateAttributes(&mut reader_attrs, 1) }
                .map_err(|e| format!("SourceReader 属性生成エラー: {e}"))?;
            let reader_attrs =
                reader_attrs.ok_or_else(|| "SourceReader 属性が null です".to_string())?;
            unsafe { reader_attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1) }
                .map_err(|e| format!("ビデオ処理有効化エラー: {e}"))?;

            let reader =
                unsafe { MFCreateSourceReaderFromMediaSource(&media_source, &reader_attrs) }
                    .map_err(|e| {
                        let _ = unsafe { media_source.Shutdown() };
                        format!("SourceReader 作成エラー: {e}")
                    })?;

            if let Some(native_mt) = pick_preferred_native_type(&reader) {
                let _ = unsafe { reader.SetCurrentMediaType(VIDEO_STREAM, None, &native_mt) };
            }

            let out_mt = unsafe { MFCreateMediaType() }.map_err(|e| {
                let _ = unsafe { media_source.Shutdown() };
                format!("MFCreateMediaType エラー: {e}")
            })?;
            unsafe { out_mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }.map_err(|e| {
                let _ = unsafe { media_source.Shutdown() };
                format!("MF_MT_MAJOR_TYPE 設定エラー: {e}")
            })?;
            unsafe { out_mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32) }.map_err(|e| {
                let _ = unsafe { media_source.Shutdown() };
                format!("MF_MT_SUBTYPE 設定エラー: {e}")
            })?;
            unsafe { reader.SetCurrentMediaType(VIDEO_STREAM, None, &out_mt) }.map_err(|e| {
                let _ = unsafe { media_source.Shutdown() };
                format!("RGB32 出力設定エラー: {e}")
            })?;

            let cur_mt = unsafe { reader.GetCurrentMediaType(VIDEO_STREAM) }.map_err(|e| {
                let _ = unsafe { media_source.Shutdown() };
                format!("出力形式取得エラー: {e}")
            })?;
            let (width, height, stride) = read_format_geometry(&cur_mt).inspect_err(|_| {
                let _ = unsafe { media_source.Shutdown() };
            })?;

            unsafe { reader.SetStreamSelection(VIDEO_STREAM, true) }.map_err(|e| {
                let _ = unsafe { media_source.Shutdown() };
                format!("ストリーム選択エラー: {e}")
            })?;

            Ok(Self {
                media_source,
                source_reader: Some(reader),
                width,
                height,
                stride,
            })
        }

        pub fn read_rgb_frame(&mut self) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            let reader = self
                .source_reader
                .as_ref()
                .ok_or_else(|| "SourceReader が閉じられています".to_string())?;

            for _ in 0..20 {
                let mut flags = 0u32;
                let mut sample = None;
                unsafe {
                    reader.ReadSample(
                        VIDEO_STREAM,
                        0,
                        None,
                        Some(&mut flags),
                        None,
                        Some(&mut sample),
                    )
                }
                .map_err(|e| format!("フレーム取得エラー: {e}"))?;

                if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                    return Err("カメラストリームでエラーが発生しました".to_string());
                }
                if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
                    if let Ok(cur_mt) = unsafe { reader.GetCurrentMediaType(VIDEO_STREAM) } {
                        if let Ok((w, h, s)) = read_format_geometry(&cur_mt) {
                            self.width = w;
                            self.height = h;
                            self.stride = s;
                        }
                    }
                }
                if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                    return Err("カメラストリームが終了しました".to_string());
                }

                let Some(sample) = sample else {
                    continue;
                };

                let buffer = unsafe { sample.ConvertToContiguousBuffer() }
                    .map_err(|e| format!("バッファ変換エラー: {e}"))?;
                let mut ptr = ptr::null_mut::<u8>();
                let mut cur_len = 0u32;
                unsafe { buffer.Lock(&mut ptr, None, Some(&mut cur_len)) }
                    .map_err(|e| format!("バッファロックエラー: {e}"))?;
                let _unlock = BufferLockGuard { buffer: &buffer };

                if ptr.is_null() || cur_len == 0 {
                    return Ok(None);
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
                    return Err("無効なストライドです".to_string());
                }

                let data = unsafe { std::slice::from_raw_parts(ptr, cur_len as usize) };
                let needed = row_stride
                    .saturating_mul(h.saturating_sub(1))
                    .saturating_add(row_bytes);
                if data.len() < needed {
                    return Ok(None);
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
                        // RGB32 in Media Foundation is B, G, R, (X/A)
                        dst_row[d] = src_row[s + 2];
                        dst_row[d + 1] = src_row[s + 1];
                        dst_row[d + 2] = src_row[s];
                    }
                }
                return Ok(Some((self.width, self.height, rgb)));
            }

            Ok(None)
        }
    }

    impl Drop for MfCamera {
        fn drop(&mut self) {
            self.source_reader = None;
            let _ = unsafe { self.media_source.Shutdown() };
        }
    }

    pub struct MfVideoWriter {
        writer: windows::Win32::Media::MediaFoundation::IMFSinkWriter,
        stream_idx: u32,
        width: u32,
        height: u32,
        path: std::path::PathBuf,
        start_at: std::time::Instant,
        last_ts_100ns: i64,
        finalized: bool,
    }

    impl MfVideoWriter {
        pub fn create(
            path: &std::path::Path,
            width: u32,
            height: u32,
            bitrate_kbps: u32,
        ) -> Result<Self, String> {
            use windows::Win32::Media::MediaFoundation::{
                MFCreateSinkWriterFromURL, MFVideoFormat_H264, MFVideoInterlace_Progressive,
                MF_MT_AVG_BITRATE, MF_MT_INTERLACE_MODE, MF_MT_PIXEL_ASPECT_RATIO,
                MF_SINK_WRITER_DISABLE_THROTTLING,
            };

            let w = width & !1;
            let h = height & !1;
            if w == 0 || h == 0 {
                return Err(format!("無効な動画解像度: {width}x{height}"));
            }

            let mut attrs: Option<IMFAttributes> = None;
            unsafe { MFCreateAttributes(&mut attrs, 2) }
                .map_err(|e| format!("SinkWriter 属性生成エラー: {e}"))?;
            let attrs = attrs.ok_or_else(|| "SinkWriter 属性が null です".to_string())?;
            unsafe { attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1) }
                .map_err(|e| format!("スロットリング無効化エラー: {e}"))?;

            let url = HSTRING::from(path.to_string_lossy().as_ref());
            let writer = unsafe { MFCreateSinkWriterFromURL(&url, None, &attrs) }
                .map_err(|e| format!("SinkWriter 作成エラー: {e}"))?;

            let frame_size = ((w as u64) << 32) | (h as u64);
            let frame_rate = (15u64 << 32) | 1u64;
            let par = (1u64 << 32) | 1u64;

            let out_mt = unsafe { MFCreateMediaType() }
                .map_err(|e| format!("出力メディアタイプ生成エラー: {e}"))?;
            unsafe { out_mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }
                .map_err(|e| format!("出力メジャータイプ設定エラー: {e}"))?;
            unsafe { out_mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264) }
                .map_err(|e| format!("H264 設定エラー: {e}"))?;
            unsafe { out_mt.SetUINT32(&MF_MT_AVG_BITRATE, bitrate_kbps.clamp(200, 8000) * 1000) }
                .map_err(|e| format!("ビットレート設定エラー: {e}"))?;
            unsafe { out_mt.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32) }
                .map_err(|e| format!("インターレース設定エラー: {e}"))?;
            unsafe { out_mt.SetUINT64(&MF_MT_FRAME_SIZE, frame_size) }
                .map_err(|e| format!("フレームサイズ設定エラー: {e}"))?;
            unsafe { out_mt.SetUINT64(&MF_MT_FRAME_RATE, frame_rate) }
                .map_err(|e| format!("フレームレート設定エラー: {e}"))?;
            unsafe { out_mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, par) }
                .map_err(|e| format!("PAR 設定エラー: {e}"))?;

            let stream_idx = unsafe { writer.AddStream(&out_mt) }
                .map_err(|e| format!("動画ストリーム追加エラー: {e}"))?;

            let in_mt = unsafe { MFCreateMediaType() }
                .map_err(|e| format!("入力メディアタイプ生成エラー: {e}"))?;
            unsafe { in_mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }
                .map_err(|e| format!("入力メジャータイプ設定エラー: {e}"))?;
            unsafe { in_mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32) }
                .map_err(|e| format!("入力 RGB32 設定エラー: {e}"))?;
            unsafe { in_mt.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32) }
                .map_err(|e| format!("入力インターレース設定エラー: {e}"))?;
            unsafe { in_mt.SetUINT64(&MF_MT_FRAME_SIZE, frame_size) }
                .map_err(|e| format!("入力フレームサイズ設定エラー: {e}"))?;
            unsafe { in_mt.SetUINT64(&MF_MT_FRAME_RATE, frame_rate) }
                .map_err(|e| format!("入力フレームレート設定エラー: {e}"))?;
            unsafe { in_mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, par) }
                .map_err(|e| format!("入力 PAR 設定エラー: {e}"))?;
            unsafe { in_mt.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4) }
                .map_err(|e| format!("入力ストライド設定エラー: {e}"))?;

            unsafe { writer.SetInputMediaType(stream_idx, &in_mt, None) }
                .map_err(|e| format!("入力メディアタイプ設定エラー: {e}"))?;
            unsafe { writer.BeginWriting() }
                .map_err(|e| format!("動画書き込み開始エラー: {e}"))?;

            Ok(Self {
                writer,
                stream_idx,
                width: w,
                height: h,
                path: path.to_path_buf(),
                start_at: std::time::Instant::now(),
                last_ts_100ns: -1,
                finalized: false,
            })
        }

        pub fn write_rgb_frame(
            &mut self,
            src_w: u32,
            src_h: u32,
            rgb: &[u8],
            burn_overlay: bool,
            ts_override_100ns: Option<i64>,
        ) -> Result<(), String> {
            use windows::Win32::Media::MediaFoundation::{MFCreateMemoryBuffer, MFCreateSample};

            let w = self.width as usize;
            let h = self.height as usize;
            let sw = src_w as usize;
            let sh = src_h as usize;
            if sw < w || sh < h {
                return Ok(());
            }

            let byte_len = (w * h * 4) as u32;
            let buffer = unsafe { MFCreateMemoryBuffer(byte_len) }
                .map_err(|e| format!("動画バッファ生成エラー: {e}"))?;
            let mut dst_ptr = ptr::null_mut::<u8>();
            unsafe { buffer.Lock(&mut dst_ptr, None, None) }
                .map_err(|e| format!("動画バッファロックエラー: {e}"))?;
            {
                let _unlock = BufferLockGuard { buffer: &buffer };
                let dst = unsafe { std::slice::from_raw_parts_mut(dst_ptr, byte_len as usize) };
                let bar_y0 = if burn_overlay {
                    h.saturating_sub(26.min(h))
                } else {
                    h
                };
                for y in 0..h {
                    let dim = y >= bar_y0;
                    for x in 0..w {
                        let s = (y * sw + x) * 3;
                        let d = (y * w + x) * 4;
                        if s + 2 < rgb.len() {
                            let (r, g, b) = if dim {
                                (rgb[s] / 3, rgb[s + 1] / 3, rgb[s + 2] / 3)
                            } else {
                                (rgb[s], rgb[s + 1], rgb[s + 2])
                            };
                            dst[d] = b;
                            dst[d + 1] = g;
                            dst[d + 2] = r;
                            dst[d + 3] = 255;
                        }
                    }
                }
            }
            unsafe { buffer.SetCurrentLength(byte_len) }
                .map_err(|e| format!("動画バッファ長設定エラー: {e}"))?;

            let sample =
                unsafe { MFCreateSample() }.map_err(|e| format!("サンプル生成エラー: {e}"))?;
            unsafe { sample.AddBuffer(&buffer) }
                .map_err(|e| format!("バッファ追加エラー: {e}"))?;

            let raw_ts = ts_override_100ns.unwrap_or_else(|| {
                (self.start_at.elapsed().as_nanos() / 100) as i64
            });
            let ts = if raw_ts <= self.last_ts_100ns {
                self.last_ts_100ns + 666_667
            } else {
                raw_ts
            };
            self.last_ts_100ns = ts;

            unsafe { sample.SetSampleTime(ts) }
                .map_err(|e| format!("タイムスタンプ設定エラー: {e}"))?;
            unsafe { sample.SetSampleDuration(666_667) }
                .map_err(|e| format!("デュレーション設定エラー: {e}"))?;
            unsafe { self.writer.WriteSample(self.stream_idx, &sample) }
                .map_err(|e| format!("動画書き込みエラー: {e}"))?;
            Ok(())
        }

        pub fn finalize(mut self) -> Result<u64, String> {
            self.finalized = true;
            unsafe { self.writer.Finalize() }
                .map_err(|e| format!("動画ファイナライズエラー: {e}"))?;
            Ok(std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0))
        }
    }

    impl Drop for MfVideoWriter {
        fn drop(&mut self) {
            if !self.finalized {
                let _ = unsafe { self.writer.Finalize() };
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::CameraDevice;

    pub struct MfSession;

    impl MfSession {
        pub fn init() -> Result<Self, String> {
            Ok(Self)
        }
    }

    pub fn enumerate_devices() -> Result<Vec<CameraDevice>, String> {
        Ok(Vec::new())
    }

    pub struct MfCamera;

    impl MfCamera {
        pub fn open(_symlink: &str) -> Result<Self, String> {
            Err("カメラ機能は Windows のみ対応しています".to_string())
        }

        pub fn read_rgb_frame(&mut self) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            Ok(None)
        }
    }

    pub struct MfVideoWriter;

    impl MfVideoWriter {
        pub fn create(
            _path: &std::path::Path,
            _width: u32,
            _height: u32,
            _bitrate_kbps: u32,
        ) -> Result<Self, String> {
            Err("動画録画は Windows のみ対応しています".to_string())
        }

        pub fn write_rgb_frame(
            &mut self,
            _src_w: u32,
            _src_h: u32,
            _rgb: &[u8],
            _burn_overlay: bool,
            _ts_override_100ns: Option<i64>,
        ) -> Result<(), String> {
            Ok(())
        }

        pub fn finalize(self) -> Result<u64, String> {
            Ok(0)
        }
    }
}

fn camera_worker_loop(
    cmd_rx: Receiver<CamCmd>,
    event_tx: Sender<CamEvent>,
    latest: Arc<Mutex<Option<LatestFrame>>>,
) {
    let mut mf_session: Option<platform::MfSession> = None;
    let mut mf_init_err: Option<String> = None;
    let mut active_cam: Option<platform::MfCamera> = None;
    let mut pending_video: Option<(PathBuf, u32, bool)> = None;
    let mut active_video: Option<(platform::MfVideoWriter, bool, Instant)> = None;
    let mut seq = 0u64;

    loop {
        // Block when idle to keep background CPU usage at 0%.
        let first_cmd = if active_cam.is_some() {
            cmd_rx.try_recv().ok()
        } else {
            match cmd_rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };

        let mut cmds = Vec::new();
        if let Some(c) = first_cmd {
            cmds.push(c);
        }
        while let Ok(c) = cmd_rx.try_recv() {
            cmds.push(c);
        }

        let mut should_exit = false;
        for cmd in cmds {
            match cmd {
                CamCmd::Scan => {
                    if mf_session.is_none() {
                        match platform::MfSession::init() {
                            Ok(s) => {
                                mf_session = Some(s);
                                mf_init_err = None;
                            }
                            Err(e) => {
                                mf_init_err = Some(e.clone());
                                let _ = event_tx.send(CamEvent::Error(e));
                                continue;
                            }
                        }
                    }
                    match platform::enumerate_devices() {
                        Ok(list) => {
                            let _ = event_tx.send(CamEvent::Devices(list));
                        }
                        Err(e) => {
                            let _ = event_tx.send(CamEvent::Error(e));
                        }
                    }
                }
                CamCmd::Start { symlink, label } => {
                    active_cam = None;
                    if mf_session.is_none() {
                        match platform::MfSession::init() {
                            Ok(s) => {
                                mf_session = Some(s);
                                mf_init_err = None;
                            }
                            Err(e) => {
                                mf_init_err = Some(e.clone());
                                let _ = event_tx.send(CamEvent::Error(e));
                                continue;
                            }
                        }
                    }
                    if let Some(err) = mf_init_err.as_ref() {
                        let _ = event_tx.send(CamEvent::Error(err.clone()));
                        continue;
                    }
                    match platform::MfCamera::open(&symlink) {
                        Ok(cam) => {
                            active_cam = Some(cam);
                            seq = 0;
                            let _ = event_tx.send(CamEvent::Started(label));
                        }
                        Err(err) => {
                            let _ = event_tx.send(CamEvent::Error(err));
                        }
                    }
                }
                CamCmd::StartVideo {
                    path,
                    bitrate_kbps,
                    burn_overlay,
                } => {
                    if let Some((w, _, _)) = active_video.take() {
                        let _ = w.finalize();
                    }
                    pending_video = Some((path, bitrate_kbps, burn_overlay));
                }
                CamCmd::StopVideo { reply } => {
                    pending_video = None;
                    let res = if let Some((w, _, _)) = active_video.take() {
                        w.finalize()
                    } else {
                        Ok(0)
                    };
                    let _ = reply.send(res);
                }
                CamCmd::Stop => {
                    pending_video = None;
                    if let Some((w, _, _)) = active_video.take() {
                        let _ = w.finalize();
                    }
                    active_cam = None;
                    let _ = event_tx.send(CamEvent::Stopped);
                }
                CamCmd::Shutdown => {
                    pending_video = None;
                    if let Some((w, _, _)) = active_video.take() {
                        let _ = w.finalize();
                    }
                    active_cam = None;
                    should_exit = true;
                    break;
                }
            }
        }
        if should_exit {
            break;
        }

        if let Some(cam) = active_cam.as_mut() {
            match cam.read_rgb_frame() {
                Ok(Some((w, h, rgb))) => {
                    if active_video.is_none() {
                        if let Some((path, bitrate_kbps, burn_overlay)) = pending_video.take() {
                            match platform::MfVideoWriter::create(&path, w, h, bitrate_kbps) {
                                Ok(mut vw) => {
                                    let _ = vw.write_rgb_frame(w, h, &rgb, burn_overlay, Some(0));
                                    active_video = Some((vw, burn_overlay, Instant::now()));
                                }
                                Err(e) => {
                                    let _ = event_tx.send(CamEvent::Error(e));
                                }
                            }
                        }
                    } else if let Some((vw, burn_overlay, last_write)) = active_video.as_mut() {
                        if last_write.elapsed() >= Duration::from_millis(60) {
                            let _ = vw.write_rgb_frame(w, h, &rgb, *burn_overlay, None);
                            *last_write = Instant::now();
                        }
                    }

                    seq += 1;
                    *latest.lock().unwrap() = Some(LatestFrame {
                        width: w,
                        height: h,
                        rgb,
                        seq,
                    });
                }
                Ok(None) => {}
                Err(e) => {
                    pending_video = None;
                    if let Some((w, _, _)) = active_video.take() {
                        let _ = w.finalize();
                    }
                    active_cam = None;
                    let _ = event_tx.send(CamEvent::Error(e));
                }
            }
            thread::sleep(Duration::from_millis(12));
        }
    }

    if let Some((w, _, _)) = active_video.take() {
        let _ = w.finalize();
    }
    drop(active_cam);
    drop(mf_session);
}

#[cfg(all(test, windows))]
pub(crate) fn encode_test_mp4(path: &std::path::Path, width: u32, height: u32) -> Result<u64, String> {
    let _session = platform::MfSession::init()?;
    let mut writer = platform::MfVideoWriter::create(path, width, height, 800)?;
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    for i in 0..15i64 {
        let val = (i * 16) as u8;
        for px in rgb.as_chunks_mut::<3>().0 {
            px[0] = val;
            px[1] = 255u8.saturating_sub(val);
            px[2] = 128;
        }
        writer.write_rgb_frame(width, height, &rgb, false, Some(i * 666_667))?;
    }
    writer.finalize()
}

/// Open camera 0 once and capture a single frame for diagnostics.
pub fn probe_camera_once() -> Result<String, String> {
    let _session = platform::MfSession::init()?;
    let devices = platform::enumerate_devices()?;
    if devices.is_empty() {
        return Err("No cameras found".to_string());
    }
    let dev = &devices[0];
    let mut cam = platform::MfCamera::open(&dev.symlink)?;
    let frame = cam
        .read_rgb_frame()?
        .ok_or_else(|| "No frame returned".to_string())?;
    let (w, h, rgb) = frame;
    Ok(format!(
        "OK label={} size={}x{} bytes={}",
        dev.label,
        w,
        h,
        rgb.len()
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::platform;

    #[test]
    #[ignore = "requires a physical webcam attached to Windows"]
    fn real_webcam_captures_frame() {
        let _session = platform::MfSession::init().expect("init Media Foundation");
        let devices = platform::enumerate_devices().expect("enumerate cameras");
        println!("Found {} camera(s):", devices.len());
        for (i, d) in devices.iter().enumerate() {
            println!("  [{i}] {} ({})", d.label, d.symlink);
        }
        assert!(!devices.is_empty(), "expected at least one camera");

        let mut cam = platform::MfCamera::open(&devices[0].symlink).expect("open camera 0");
        let frame = cam
            .read_rgb_frame()
            .expect("read_rgb_frame error")
            .expect("expected a frame from camera 0");
        let (w, h, rgb) = frame;
        println!("Captured frame: {}x{} ({} bytes)", w, h, rgb.len());
        assert!(w > 0 && h > 0);
        assert_eq!(rgb.len(), (w * h * 3) as usize);
    }
}
