//! Main `eframe::App` shell tying together `BackendController`, camera, flash worker, and all panels.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use cat_ears_core::{
    AcquisitionMode, BackendController, CaptureRateKsps, ChannelId, DeviceCommand, DspConfig,
    FlashEvent, FlashOptions, ScopeCaptureResult, SerialPortInfo, SessionMeta, Theme, Uf2Info,
    ViewConfig, EMBEDDED_FIRMWARE_UF2,
};
use egui::{vec2, CursorIcon, Pos2, Rect, ResizeDirection, Sense, ViewportCommand};

use crate::camera::CameraManager;
use crate::panels::{camera_zoom_modal, flash_modal, header, live_bar, live_side, replay_view, settings_view};
use crate::settings::AppSettings;
use crate::theme::{apply_visuals, install_windows_fonts, win11, UiColors};
use crate::video_player::ReplayVideoPlayer;
use crate::waveform::{
    draw_eeg_channel, draw_fft_strip, draw_scope_canvas, ChannelPlotOptions, FftStripOptions,
    TimeLabelMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Live,
    Replay,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraZoomSource {
    Live,
    Replay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveSideTab {
    Record,
    Hw,
    Camera,
    Scope,
}

type AutoConnectResult = (Vec<SerialPortInfo>, Option<String>, Option<String>);

enum FlashWorkerMsg {
    Event(FlashEvent),
    Done(Result<String, String>),
}

pub struct CatEarsApp {
    pub backend: BackendController,
    pub main_tab: MainTab,
    pub live_side_tab: LiveSideTab,
    pub theme: Theme,
    pub settings: AppSettings,
    pub applied_theme: Option<Theme>,
    pub applied_accent: Option<(u8, u8, u8)>,

    pub view: ViewConfig,
    pub live_dsp: DspConfig,
    pub replay_dsp: DspConfig,
    pub show_fft_strip: bool,
    pub show_replay_fft_strip: bool,

    // Hardware & ports
    pub ports: Vec<SerialPortInfo>,
    pub selected_port: String,
    pub prev_serial_port_before_demo: Option<String>,
    reconnect_rx: Option<Receiver<Result<String, String>>>,

    // Record / marker input
    pub memo_input: String,

    // Camera
    pub camera: CameraManager,
    pub camera_zoom: Option<CameraZoomSource>,
    pub cam_video_enabled: bool,
    pub cam_overlay_enabled: bool,
    video_rec_start_elapsed_s: f64,

    // High-speed scope
    pub scope_ch: ChannelId,
    pub scope_ksps: CaptureRateKsps,
    pub scope_auto_zoom: bool,
    pub scope_busy: bool,
    pub scope_last_error: Option<String>,
    scope_rx: Option<Receiver<Result<ScopeCaptureResult, String>>>,

    // Replay
    pub sessions: Vec<SessionMeta>,
    sessions_rx: Option<Receiver<Vec<SessionMeta>>>,
    pub selected_session: String,
    pub selected_event_idx: Option<usize>,
    pub selected_frame_idx: Option<usize>,
    pub jump_sec_input: String,
    pub replay_snap_texture: Option<egui::TextureHandle>,
    replay_snap_path: Option<PathBuf>,
    pub replay_video: ReplayVideoPlayer,

    // Firmware flash modal
    pub flash_modal_open: bool,
    pub flash_uf2_override: Option<PathBuf>,
    pub flash_uf2_info: Option<Uf2Info>,
    pub flash_in_progress: bool,
    pub flash_progress: f32,
    pub flash_status_text: String,
    flash_rx: Option<Receiver<FlashWorkerMsg>>,
    flash_prev_port: Option<String>,
    flash_completed_needs_reconnect: bool,

    // OS-modal parent handle template for native Explorer file dialogs
    file_dialog_base: rfd::FileDialog,

    // Windows 11 DWM rounded corners & live system accent border
    win_hwnd: Option<isize>,
    win_accent_rgb: (u8, u8, u8),
    win_last_focused: Option<bool>,
    win_accent_checked_at: Instant,

    // Header toast
    toast: Option<(String, Instant)>,
    auto_connect_rx: Option<Receiver<AutoConnectResult>>,
}

impl CatEarsApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_demo: bool) -> Self {
        install_windows_fonts(&cc.egui_ctx);
        let settings = AppSettings::load();
        let theme = settings.theme;
        let win_accent_rgb = win11::read_system_accent_color().unwrap_or((0xFF, 0x6B, 0x00));
        let eff_accent = if settings.use_system_accent {
            win_accent_rgb
        } else {
            (
                settings.custom_accent_rgb[0],
                settings.custom_accent_rgb[1],
                settings.custom_accent_rgb[2],
            )
        };
        apply_visuals(&cc.egui_ctx, theme, eff_accent);

        let rec_dir = detect_recordings_dir();
        let backend = BackendController::new(rec_dir);

        if start_demo {
            backend.engine.set_demo(true);
        }

        // Run initial port scan + auto-connect on a background thread so startup never blocks.
        let auto_connect_rx = if !start_demo {
            let eng = Arc::clone(&backend.engine);
            let (tx, rx) = mpsc::channel();
            thread::Builder::new()
                .name("cat_ears_autoconnect".to_string())
                .spawn(move || {
                    let ports = cat_ears_core::list_serial_ports();
                    let rec_port = ports.iter().find(|p| p.recommended).map(|p| p.device.clone());
                    let msg = rec_port.as_deref().map(|p| match eng.connect_serial(p) {
                        Ok(ok_msg) => ok_msg,
                        Err(e) => format!("自動接続失敗 ({p}): {e}"),
                    });
                    let _ = tx.send((ports, rec_port, msg));
                })
                .ok();
            Some(rx)
        } else {
            None
        };

        let flash_uf2_info = cat_ears_core::inspect_uf2(EMBEDDED_FIRMWARE_UF2).ok();
        let file_dialog_base = rfd::FileDialog::new().set_parent(cc);
        let win_hwnd = win11::extract_hwnd(cc);
        if let Some(hwnd) = win_hwnd {
            win11::apply_rounded_corners(hwnd);
        }

        let mut app = Self {
            backend,
            main_tab: MainTab::Live,
            live_side_tab: LiveSideTab::Record,
            theme,
            settings,
            applied_theme: Some(theme),
            applied_accent: Some(eff_accent),
            view: ViewConfig {
                accent_rgb: Some([eff_accent.0, eff_accent.1, eff_accent.2]),
                ..ViewConfig::default()
            },
            live_dsp: DspConfig::default(),
            replay_dsp: DspConfig::default(),
            show_fft_strip: false,
            show_replay_fft_strip: true,
            ports: Vec::new(),
            selected_port: String::new(),
            prev_serial_port_before_demo: None,
            reconnect_rx: None,
            memo_input: String::new(),
            camera: CameraManager::new(),
            camera_zoom: None,
            cam_video_enabled: true,
            cam_overlay_enabled: true,
            video_rec_start_elapsed_s: 0.0,
            scope_ch: ChannelId::Ch1,
            scope_ksps: CaptureRateKsps::Ksps100,
            scope_auto_zoom: true,
            scope_busy: false,
            scope_last_error: None,
            scope_rx: None,
            sessions: Vec::new(),
            sessions_rx: None,
            selected_session: String::new(),
            selected_event_idx: None,
            selected_frame_idx: None,
            jump_sec_input: String::new(),
            replay_snap_texture: None,
            replay_snap_path: None,
            replay_video: ReplayVideoPlayer::new(),
            flash_modal_open: false,
            flash_uf2_override: None,
            flash_uf2_info,
            flash_in_progress: false,
            flash_progress: 0.0,
            flash_status_text: "書き込み準備完了 (BOOT ボタン不要の 1200bps 自動切替に対応)".to_string(),
            flash_rx: None,
            flash_prev_port: None,
            flash_completed_needs_reconnect: false,
            file_dialog_base,
            win_hwnd,
            win_accent_rgb,
            win_last_focused: None,
            win_accent_checked_at: Instant::now(),
            toast: None,
            auto_connect_rx,
        };
        if start_demo {
            app.set_toast("デモ信号モードで起動しました");
        }
        app
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn effective_accent_rgb(&self) -> (u8, u8, u8) {
        if self.settings.use_system_accent {
            self.win_accent_rgb
        } else {
            (
                self.settings.custom_accent_rgb[0],
                self.settings.custom_accent_rgb[1],
                self.settings.custom_accent_rgb[2],
            )
        }
    }

    pub fn save_settings(&self) {
        self.settings.save();
    }

    pub fn reset_recordings_dir_to_default(&mut self) {
        if self.backend.recorder.status().active {
            self.set_toast("記録中はデータフォルダを変更できません");
            return;
        }
        let dir = default_recordings_dir_for_exe();
        let _ = std::fs::create_dir_all(&dir);
        match self.backend.recorder.set_output_dir(&dir) {
            Ok(_) => {
                if let Some(cfg_path) = settings_file_path() {
                    let _ = std::fs::remove_file(cfg_path);
                }
                self.sessions.clear();
                self.selected_session.clear();
                self.selected_event_idx = None;
                self.selected_frame_idx = None;
                self.replay_snap_texture = None;
                self.replay_snap_path = None;
                self.replay_video.close();
                self.refresh_sessions();
                self.set_toast(format!("保存先を既定へ戻しました: {}", dir.display()));
            }
            Err(e) => self.set_toast(format!("フォルダ変更エラー: {e}")),
        }
    }

    pub fn file_dialog(&self) -> rfd::FileDialog {
        self.file_dialog_base.clone()
    }

    pub fn active_toast(&self) -> Option<&str> {
        let (msg, at) = self.toast.as_ref()?;
        if at.elapsed() < Duration::from_secs(4) {
            Some(msg.as_str())
        } else {
            None
        }
    }

    pub fn refresh_ports(&mut self) {
        self.ports = self.backend.list_ports();
        if !self.ports.iter().any(|p| p.device == self.selected_port) {
            self.selected_port = self
                .ports
                .iter()
                .find(|p| p.recommended)
                .or_else(|| self.ports.first())
                .map(|p| p.device.clone())
                .unwrap_or_default();
        }
    }

    pub fn connect_serial_async(&mut self, port: String) {
        if port.trim().is_empty() {
            self.set_toast("COMポートを選択してください");
            return;
        }
        let eng = Arc::clone(&self.backend.engine);
        let (tx, rx) = mpsc::channel();
        self.reconnect_rx = Some(rx);
        self.set_toast(format!("{port} へ接続中..."));
        thread::Builder::new()
            .name("cat_ears_connect".to_string())
            .spawn(move || {
                let res = eng.connect_serial(&port).map_err(|e| e.to_string());
                let _ = tx.send(res);
            })
            .ok();
    }

    pub fn toggle_demo(&mut self, enabled: bool) {
        if enabled {
            let st = self.backend.engine.status();
            if st.mode == cat_ears_core::AcquisitionMode::Serial && !st.port.is_empty() {
                self.prev_serial_port_before_demo = Some(st.port);
            }
            self.backend.engine.set_demo(true);
            self.set_toast("デモ信号モード ON");
        } else {
            self.backend.engine.set_demo(false);
            if let Some(port) = self.prev_serial_port_before_demo.take() {
                self.selected_port = port.clone();
                self.connect_serial_async(port);
            } else {
                self.set_toast("デモ信号モード OFF");
            }
        }
    }

    pub fn send_device_cmd(&mut self, cmd: DeviceCommand) {
        match self.backend.engine.send_command(cmd) {
            Ok(msg) => self.set_toast(msg),
            Err(e) => self.set_toast(format!("送信エラー: {e}")),
        }
    }

    pub fn toggle_live_pause(&mut self) {
        let next = !self.backend.engine.is_paused();
        self.backend.engine.set_paused(next);
        self.set_toast(if next { "波形表示を一時停止" } else { "波形表示を再開" });
    }

    pub fn toggle_recording(&mut self) {
        if self.backend.recorder.status().active {
            if self.camera.is_running() {
                self.take_camera_snapshot("STOP");
            }
            let vres = if self.camera.is_video_recording() {
                self.camera.stop_video_recording()
            } else {
                None
            };
            let st = self.backend.stop_recording();
            if let Some(Ok(bytes)) = vres {
                if bytes > 0 {
                    let _ = self
                        .backend
                        .recorder
                        .register_video_file("camera.mp4", self.video_rec_start_elapsed_s);
                }
            }
            self.refresh_sessions();
            self.set_toast(format!(
                "保存完了: {}",
                st.session_name.unwrap_or_default()
            ));
        } else {
            match self.backend.start_recording() {
                Ok(st) => {
                    if self.camera.is_running() && self.cam_video_enabled {
                        if let Some(dir) = st.session_dir.as_ref() {
                            self.video_rec_start_elapsed_s = st.elapsed_s;
                            self.camera.start_video_recording(
                                dir.join("camera.mp4"),
                                self.settings.cam_bitrate_kbps,
                                self.settings.cam_video_fps,
                                self.cam_overlay_enabled,
                            );
                        }
                    }
                    self.set_toast(format!(
                        "記録開始: {}",
                        st.session_name.unwrap_or_default()
                    ));
                }
                Err(e) => self.set_toast(format!("記録開始エラー: {e}")),
            }
        }
    }

    pub fn send_marker(&mut self, label: &str) {
        match self.backend.recorder.add_marker(label) {
            Ok(ev) => {
                if self.camera.is_running() {
                    self.take_camera_snapshot(label);
                }
                self.set_toast(format!("マーカー記録: {} ({:.1}s)", ev.marker, ev.elapsed_s));
            }
            Err(e) => self.set_toast(format!("マーカーエラー: {e}")),
        }
    }

    pub fn take_camera_snapshot(&mut self, marker: &str) {
        let st = self.backend.recorder.status();
        let overlay = format!(
            "t={:.2}s seq={}{}",
            st.elapsed_s,
            st.last_seq,
            if marker.is_empty() {
                String::new()
            } else {
                format!(" [{marker}]")
            }
        );
        if let Some(jpeg) = self.camera.capture_jpeg(self.cam_overlay_enabled, Some(&overlay)) {
            match self.backend.recorder.save_frame(&jpeg, marker) {
                Ok(info) => self.set_toast(format!("撮影保存: {}", info.filename)),
                Err(e) => self.set_toast(format!("撮影エラー: {e}")),
            }
        }
    }

    /// Start webcam preview and, if a recording session is already active with video enabled,
    /// immediately attach H.264 MP4 recording to the active session directory.
    pub fn start_camera_synced(&mut self) {
        match self.camera.start() {
            Ok(msg) => {
                let rec = self.backend.recorder.status();
                if rec.active && self.cam_video_enabled && !self.camera.is_video_recording() {
                    if let Some(dir) = &rec.session_dir {
                        self.video_rec_start_elapsed_s = rec.elapsed_s;
                        self.camera.start_video_recording(
                            dir.join("camera.mp4"),
                            self.settings.cam_bitrate_kbps,
                            self.settings.cam_video_fps,
                            self.cam_overlay_enabled,
                        );
                    }
                    self.set_toast(format!("{msg} · 記録連動録画を開始"));
                } else {
                    self.set_toast(msg);
                }
            }
            Err(e) => self.set_toast(e),
        }
    }

    /// Finalize any active MP4 recording cleanly before stopping the webcam preview.
    pub fn stop_camera_synced(&mut self) {
        if self.camera.is_video_recording() {
            if let Some(Ok(bytes)) = self.camera.stop_video_recording() {
                if bytes > 0 {
                    let _ = self
                        .backend
                        .recorder
                        .register_video_file("camera.mp4", self.video_rec_start_elapsed_s);
                }
            }
        }
        self.camera.stop();
        self.set_toast("カメラを停止しました");
    }

    pub fn start_scope_capture(&mut self) {
        if self.scope_busy {
            return;
        }
        self.scope_busy = true;
        self.scope_last_error = None;
        let ch = self.scope_ch;
        let ksps = self.scope_ksps;
        // Run capture off the UI thread so the window stays responsive during serial wait.
        let status = self.backend.engine.status();
        if status.mode == cat_ears_core::AcquisitionMode::Idle {
            self.scope_busy = false;
            self.set_toast("デバイスが接続されていません（デモONまたは接続してください）");
            return;
        }
        let eng = Arc::clone(&self.backend.engine);
        let (tx, rx) = mpsc::channel();
        self.scope_rx = Some(rx);
        thread::Builder::new()
            .name("cat_ears_scope_cap".to_string())
            .spawn(move || {
                let res = eng.trigger_capture(ch, ksps).map_err(|e| e.to_string());
                let _ = tx.send(res);
            })
            .ok();
    }

    pub fn save_scope_csv(&mut self) {
        match self.backend.engine.save_last_capture(None) {
            Ok(info) => self.set_toast(format!("捕捉CSV保存: {}", info.filename)),
            Err(e) => self.set_toast(format!("CSV保存エラー: {e}")),
        }
    }

    pub fn save_scope_png(&mut self) {
        let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let default_name = format!("ExGView_scope_CH{}_{ts}.png", self.scope_ch.as_u8());
        if let Some(path) = self
            .file_dialog()
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .save_file()
        {
            match self.backend.export_last_scope_png_with_accent(
                self.scope_auto_zoom,
                self.theme,
                self.view.accent_rgb,
                &path,
            ) {
                Ok(()) => self.set_toast(format!("PNG保存: {}", path.display())),
                Err(e) => self.set_toast(format!("PNG保存エラー: {e}")),
            }
        }
    }

    pub fn save_live_png(&mut self) {
        let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let default_name = format!("ExGView_eeg_{ts}.png");
        if let Some(path) = self
            .file_dialog()
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .save_file()
        {
            match self.backend.export_live_png(&self.view, &path) {
                Ok(()) => self.set_toast(format!("PNG保存: {}", path.display())),
                Err(e) => self.set_toast(format!("PNG保存エラー: {e}")),
            }
        }
    }

    pub fn save_replay_png(&mut self) {
        let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let default_name = format!("ExGView_replay_{ts}.png");
        if let Some(path) = self
            .file_dialog()
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .save_file()
        {
            match self.backend.export_replay_png(&self.view, &path) {
                Ok(()) => self.set_toast(format!("PNG保存: {}", path.display())),
                Err(e) => self.set_toast(format!("PNG保存エラー: {e}")),
            }
        }
    }

    pub fn refresh_sessions(&mut self) {
        if self.sessions_rx.is_some() {
            return;
        }
        let dir = self.backend.recorder.output_dir();
        let (tx, rx) = mpsc::channel();
        self.sessions_rx = Some(rx);
        thread::Builder::new()
            .name("cat_ears_sessions_scan".to_string())
            .spawn(move || {
                let list = cat_ears_core::list_sessions(&dir);
                let _ = tx.send(list);
            })
            .ok();
    }

    pub fn refresh_sessions_if_empty(&mut self) {
        if self.sessions.is_empty() {
            self.refresh_sessions();
        }
    }

    pub fn load_replay_session(&mut self, name: &str) {
        match self.backend.load_session(name) {
            Ok(()) => {
                self.selected_session = name.to_string();
                self.selected_event_idx = None;
                self.selected_frame_idx = None;
                self.replay_snap_texture = None;
                self.replay_snap_path = None;

                let session_dir = self.backend.recorder.output_dir().join(name);
                let (video_name, video_start) = self
                    .backend
                    .replay
                    .meta()
                    .map(|m| (m.video_filename.clone(), m.video_start_elapsed_s))
                    .unwrap_or((None, 0.0));
                let candidate = video_name
                    .map(|f| session_dir.join(f))
                    .filter(|p| p.is_file())
                    .or_else(|| {
                        let mp4 = session_dir.join("camera.mp4");
                        mp4.is_file().then_some(mp4)
                    })
                    .or_else(|| {
                        let webm = session_dir.join("camera.webm");
                        webm.is_file().then_some(webm)
                    });
                if let Some(video_path) = candidate {
                    self.replay_video.open(&video_path, video_start);
                } else {
                    self.replay_video.close();
                }

                self.set_toast(format!("読込完了: {name}"));
            }
            Err(e) => self.set_toast(format!("読込エラー: {e}")),
        }
    }

    pub fn load_snapshot_preview(&mut self, path: &Path) {
        if self.replay_snap_path.as_deref() == Some(path) {
            return;
        }
        self.replay_snap_path = Some(path.to_path_buf());
        self.replay_snap_texture = None;
    }

    pub fn short_recordings_dir_label(&self) -> String {
        let dir = self.backend.recorder.output_dir();
        let parts: Vec<String> = dir
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .filter(|s| !s.is_empty() && s != "\\" && s != "/")
            .collect();
        if parts.len() >= 2 {
            format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
        } else {
            dir.display().to_string()
        }
    }

    pub fn pick_recordings_dir(&mut self) {
        if self.backend.recorder.status().active {
            self.set_toast("記録中はデータフォルダを変更できません");
            return;
        }
        let current = self.backend.recorder.output_dir();
        let Some(dir) = self
            .file_dialog()
            .set_title("データ保存・参照フォルダを選択")
            .set_directory(current)
            .pick_folder()
        else {
            return;
        };
        match self.backend.recorder.set_output_dir(&dir) {
            Ok(_) => {
                save_recordings_dir(&dir);
                self.sessions.clear();
                self.selected_session.clear();
                self.selected_event_idx = None;
                self.selected_frame_idx = None;
                self.replay_snap_texture = None;
                self.replay_snap_path = None;
                self.replay_video.close();
                self.refresh_sessions();
                self.set_toast(format!("データフォルダを変更: {}", dir.display()));
            }
            Err(e) => self.set_toast(format!("フォルダ変更エラー: {e}")),
        }
    }

    pub fn open_flash_modal(&mut self) {
        self.flash_modal_open = true;
        self.refresh_flash_info();
    }

    pub fn close_flash_modal(&mut self) {
        if self.flash_in_progress {
            return;
        }
        self.flash_modal_open = false;
        if self.flash_completed_needs_reconnect {
            self.flash_completed_needs_reconnect = false;
            self.reconnect_after_flash();
        }
    }

    fn reconnect_after_flash(&mut self) {
        self.set_toast("RP2350 へ再接続中...");
        let eng = Arc::clone(&self.backend.engine);
        let preferred = self.flash_prev_port.clone();
        let (tx, rx) = mpsc::channel();
        self.auto_connect_rx = Some(rx);
        thread::Builder::new()
            .name("cat_ears_flash_reconnect".to_string())
            .spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(6);
                let mut ports;
                let mut found: Option<String> = None;
                loop {
                    ports = cat_ears_core::list_serial_ports();
                    if let Some(pref) = preferred.as_deref() {
                        if ports.iter().any(|p| p.device == pref) {
                            found = Some(pref.to_string());
                        }
                    }
                    if found.is_none() {
                        found = ports
                            .iter()
                            .find(|p| p.recommended)
                            .map(|p| p.device.clone());
                    }
                    if found.is_some() || Instant::now() >= deadline {
                        break;
                    }
                    thread::sleep(Duration::from_millis(250));
                }

                let msg = if let Some(port) = found.as_deref() {
                    thread::sleep(Duration::from_millis(250));
                    match eng.connect_serial(port) {
                        Ok(ok_msg) => Some(ok_msg),
                        Err(_) => {
                            thread::sleep(Duration::from_millis(400));
                            match eng.connect_serial(port) {
                                Ok(ok_msg) => Some(ok_msg),
                                Err(e) => Some(format!("再接続失敗 ({port}): {e}")),
                            }
                        }
                    }
                } else {
                    Some("再接続失敗: RP2350 ポートが見つかりませんでした".to_string())
                };
                let _ = tx.send((ports, found, msg));
            })
            .ok();
    }

    pub fn refresh_flash_info(&mut self) {
        let info = if let Some(path) = self.flash_uf2_override.as_ref() {
            std::fs::read(path)
                .ok()
                .and_then(|b| cat_ears_core::inspect_uf2(&b).ok())
        } else {
            cat_ears_core::inspect_uf2(EMBEDDED_FIRMWARE_UF2).ok()
        };
        self.flash_uf2_info = info;
    }

    pub fn start_flash_firmware(&mut self) {
        if self.flash_in_progress {
            return;
        }
        let st = self.backend.engine.status();
        self.flash_prev_port = if st.mode == AcquisitionMode::Serial && !st.port.is_empty() {
            Some(st.port)
        } else if !self.selected_port.is_empty() {
            Some(self.selected_port.clone())
        } else {
            None
        };
        self.flash_completed_needs_reconnect = false;
        self.backend.engine.disconnect();
        self.flash_in_progress = true;
        self.flash_progress = 0.0;
        self.flash_status_text = "書き込み処理を開始しています...".to_string();

        let opts = FlashOptions {
            uf2_override: self.flash_uf2_override.clone(),
            preferred_port: (!self.selected_port.is_empty()).then(|| self.selected_port.clone()),
            preferred_drive: None,
            allow_1200bps_touch: true,
            wait_timeout: Duration::from_secs(25),
        };
        let (tx, rx) = mpsc::channel();
        self.flash_rx = Some(rx);

        thread::spawn(move || {
            let res = cat_ears_core::flash_rp2350(&opts, |ev| {
                let _ = tx.send(FlashWorkerMsg::Event(ev));
            });
            let done = match res {
                Ok(out) => Ok(format!(
                    "書き込み完了: {} ({} bytes)",
                    out.drive.display(),
                    out.bytes_written
                )),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(FlashWorkerMsg::Done(done));
        });
    }

    fn poll_background_tasks(&mut self, ctx: &egui::Context) {
        if let Some(msg) = self.camera.poll() {
            self.set_toast(msg);
        }

        // Async serial connect / reconnect result
        let mut recon_done = None;
        if let Some(rx) = &self.reconnect_rx {
            if let Ok(res) = rx.try_recv() {
                recon_done = Some(res);
            }
        }
        if let Some(res) = recon_done {
            self.reconnect_rx = None;
            match res {
                Ok(msg) => self.set_toast(msg),
                Err(e) => self.set_toast(format!("接続エラー: {e}")),
            }
        }

        // Initial async port scan & auto-connect
        let mut auto_done = None;
        if let Some(rx) = &self.auto_connect_rx {
            if let Ok(payload) = rx.try_recv() {
                auto_done = Some(payload);
            }
        }
        if let Some((ports, rec_port, msg)) = auto_done {
            self.ports = ports;
            if let Some(p) = rec_port {
                self.selected_port = p;
            } else if let Some(first) = self.ports.first() {
                self.selected_port = first.device.clone();
            }
            if let Some(m) = msg {
                self.set_toast(m);
            }
            self.auto_connect_rx = None;
        }

        // Background recordings directory scan
        let mut sess_done = None;
        if let Some(rx) = &self.sessions_rx {
            if let Ok(list) = rx.try_recv() {
                sess_done = Some(list);
            }
        }
        if let Some(list) = sess_done {
            if self.selected_session.is_empty() {
                if let Some(first) = list.first() {
                    self.selected_session = first.session_name.clone();
                }
            }
            self.sessions = list;
            self.sessions_rx = None;
        }

        // High-speed scope capture completion
        if let Some(rx) = &self.scope_rx {
            if let Ok(res) = rx.try_recv() {
                self.scope_busy = false;
                self.scope_rx = None;
                match res {
                    Ok(cap) => {
                        self.scope_last_error = None;
                        self.set_toast(format!(
                            "高速捕捉完了: CH{} / {:.0} kSPS / {}点",
                            cap.ch.as_u8(),
                            cap.fs as f64 / 1000.0,
                            cap.n
                        ));
                    }
                    Err(e) => {
                        self.scope_last_error = Some(e.clone());
                        self.set_toast(format!("捕捉エラー: {e}"));
                    }
                }
            }
        }

        // Load selected replay snapshot texture if requested
        if let (Some(path), true) = (self.replay_snap_path.clone(), self.replay_snap_texture.is_none()) {
            if let Ok(img) = image::open(&path) {
                let rgba = img.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                self.replay_snap_texture =
                    Some(ctx.load_texture("replay_snap", ci, egui::TextureOptions::LINEAR));
            }
        }

        // Flash progress messages
        let mut flash_msgs = Vec::new();
        if let Some(rx) = &self.flash_rx {
            while let Ok(msg) = rx.try_recv() {
                flash_msgs.push(msg);
            }
        }
        let mut flash_finished = false;
        for msg in flash_msgs {
            match msg {
                FlashWorkerMsg::Event(ev) => match ev {
                    FlashEvent::ValidatedUf2(i) => {
                        self.flash_status_text = format!(
                            "UF2 検証OK ({} bytes / {} blocks)",
                            i.byte_len, i.block_count
                        );
                    }
                    FlashEvent::TouchingSerialPort(port) => {
                        self.flash_status_text =
                            format!("{port} へ 1200bps BOOTSEL 切替信号を送信中...");
                    }
                    FlashEvent::WaitingForBootselDrive {
                        elapsed_secs,
                        timeout_secs,
                    } => {
                        self.flash_status_text = format!(
                            "RP2350 ドライブ待機中 ({elapsed_secs}/{timeout_secs}s) — BOOT ボタン接続可"
                        );
                    }
                    FlashEvent::FoundBootselDrive(d) => {
                        self.flash_status_text =
                            format!("ドライブ検出: {} — 書き込み中...", d.root.display());
                    }
                    FlashEvent::Writing {
                        bytes_written,
                        total_bytes,
                    } => {
                        self.flash_progress =
                            bytes_written as f32 / total_bytes.max(1) as f32;
                        self.flash_status_text =
                            format!("書き込み中: {bytes_written} / {total_bytes} bytes");
                    }
                    FlashEvent::Completed { .. } => {
                        self.flash_progress = 1.0;
                    }
                },
                FlashWorkerMsg::Done(res) => {
                    flash_finished = true;
                    match res {
                        Ok(msg) => {
                            self.flash_status_text = msg.clone();
                            self.flash_completed_needs_reconnect = true;
                            self.set_toast(msg);
                        }
                        Err(err) => {
                            self.flash_status_text = format!("エラー: {err}");
                            self.set_toast(format!("FW書込エラー: {err}"));
                        }
                    }
                }
            }
        }
        if flash_finished {
            self.flash_in_progress = false;
            self.flash_rx = None;
            self.refresh_ports();
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.camera_zoom.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.camera_zoom = None;
            }
            return;
        }
        if ctx.wants_keyboard_input() || self.flash_modal_open {
            return;
        }
        let (space, left, right, shift) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.modifiers.shift,
            )
        });
        if space {
            match self.main_tab {
                MainTab::Live => self.toggle_live_pause(),
                MainTab::Replay => self.backend.replay.toggle_play(),
                MainTab::Settings => {}
            }
        }
        if self.main_tab == MainTab::Replay {
            let step = if shift { 10.0 } else { 1.0 };
            if left {
                self.backend.replay.jump_relative(-step);
            }
            if right {
                self.backend.replay.jump_relative(step);
            }
        }
    }

    fn handle_borderless_resize(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let rect = ctx.screen_rect();
        let edge = 6.0;
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let Some(pos) = pointer else {
            return;
        };

        let left = pos.x < rect.left() + edge;
        let right = pos.x > rect.right() - edge;
        let top = pos.y < rect.top() + edge;
        let bottom = pos.y > rect.bottom() - edge;

        let dir = match (left, right, top, bottom) {
            (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest)),
            (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast)),
            (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest)),
            (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
            (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
            (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
            (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
            (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
            _ => None,
        };

        if let Some((resize_dir, cursor)) = dir {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(resize_dir));
            }
        }
    }
}

impl eframe::App for CatEarsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let eff_accent = self.effective_accent_rgb();
        let eff_accent_changed = self.applied_accent != Some(eff_accent);
        if self.applied_theme != Some(self.theme) || eff_accent_changed {
            apply_visuals(ctx, self.theme, eff_accent);
            self.applied_theme = Some(self.theme);
            self.applied_accent = Some(eff_accent);
        }
        self.view.theme = self.theme;
        self.view.accent_rgb = Some([eff_accent.0, eff_accent.1, eff_accent.2]);
        let custom_ch2 = self
            .settings
            .use_custom_ch2
            .then_some(self.settings.custom_ch2_rgb);
        let colors = UiColors::from_settings(
            self.theme,
            eff_accent,
            custom_ch2,
            self.settings.guide_opacity_scale,
        );

        self.poll_background_tasks(ctx);
        self.handle_shortcuts(ctx);

        // Integrated 44px borderless header
        header::draw_header(self, ctx, &colors);

        match self.main_tab {
            MainTab::Live => {
                live_side::draw_live_side(self, ctx, &colors);

                let main_frame = egui::Frame::new()
                    .fill(colors.l0)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 12,
                        top: 12,
                        bottom: 14,
                    });

                egui::CentralPanel::default()
                    .frame(main_frame)
                    .show(ctx, |ui| {
                        let bar_h = 50.0;
                        let wave_h = (ui.available_height() - bar_h).max(160.0);
                        let wave_w = ui.available_width();
                        self.view.max_plot_points = Some((wave_w as usize).max(200));

                        let (wave_area, _) = ui.allocate_exact_size(vec2(wave_w, wave_h), Sense::hover());

                        if self.live_side_tab == LiveSideTab::Scope {
                            let cap = self.backend.engine.last_capture();
                            draw_scope_canvas(
                                ui,
                                wave_area,
                                cap.as_ref(),
                                self.scope_auto_zoom,
                                self.settings.wave_stroke_width,
                                self.settings.show_voltage_guides,
                                &colors,
                            );
                        } else {
                            let frame = self.backend.engine.live_render_frame(&self.view);
                            let fft_h = if self.show_fft_strip { 128.0 } else { 0.0 };
                            let eeg_area = Rect::from_min_size(
                                wave_area.min,
                                vec2(wave_area.width(), (wave_area.height() - fft_h).max(120.0)),
                            );

                            let both = frame.ch1.is_some() && frame.ch2.is_some();
                            if both {
                                let top_h = eeg_area.height() * 0.48;
                                let top_rect = Rect::from_min_size(eeg_area.min, vec2(eeg_area.width(), top_h));
                                let bot_rect = Rect::from_min_size(
                                    Pos2::new(eeg_area.left(), eeg_area.top() + top_h + 6.0),
                                    vec2(eeg_area.width(), (eeg_area.height() - top_h - 6.0).max(40.0)),
                                );
                                if let Some(ch1) = &frame.ch1 {
                                    let sub = format_channel_sub(ch1);
                                    draw_eeg_channel(
                                        ui,
                                        top_rect,
                                        ch1,
                                        ChannelPlotOptions {
                                            label: "CH1",
                                            subtitle: Some(sub),
                                            color: colors.ch1,
                                            stroke_width: self.settings.wave_stroke_width,
                                            show_guides: self.settings.show_voltage_guides,
                                            show_time_axis: false,
                                            time_label_mode: TimeLabelMode::RelativeSeconds,
                                            playhead_frac: None,
                                            show_playhead_triangle: false,
                                        },
                                        &colors,
                                    );
                                }
                                if let Some(ch2) = &frame.ch2 {
                                    let sub = format_channel_sub(ch2);
                                    draw_eeg_channel(
                                        ui,
                                        bot_rect,
                                        ch2,
                                        ChannelPlotOptions {
                                            label: "CH2",
                                            subtitle: Some(sub),
                                            color: colors.ch2,
                                            stroke_width: self.settings.wave_stroke_width,
                                            show_guides: self.settings.show_voltage_guides,
                                            show_time_axis: true,
                                            time_label_mode: TimeLabelMode::RelativeSeconds,
                                            playhead_frac: None,
                                            show_playhead_triangle: false,
                                        },
                                        &colors,
                                    );
                                }
                            } else if let Some(ch) = frame.ch1.as_ref().or(frame.ch2.as_ref()) {
                                let is_ch1 = frame.ch1.is_some();
                                let sub = format_channel_sub(ch);
                                draw_eeg_channel(
                                    ui,
                                    eeg_area,
                                    ch,
                                    ChannelPlotOptions {
                                        label: if is_ch1 { "CH1" } else { "CH2" },
                                        subtitle: Some(sub),
                                        color: if is_ch1 { colors.ch1 } else { colors.ch2 },
                                        stroke_width: self.settings.wave_stroke_width,
                                        show_guides: self.settings.show_voltage_guides,
                                        show_time_axis: true,
                                        time_label_mode: TimeLabelMode::RelativeSeconds,
                                        playhead_frac: None,
                                        show_playhead_triangle: false,
                                    },
                                    &colors,
                                );
                            }

                            if self.show_fft_strip {
                                let fft_rect = Rect::from_min_size(
                                    Pos2::new(wave_area.left(), eeg_area.bottom() + 4.0),
                                    vec2(wave_area.width(), (fft_h - 4.0).max(60.0)),
                                );
                                draw_fft_strip(
                                    ui,
                                    fft_rect,
                                    FftStripOptions {
                                        fft1: frame.fft1.as_ref(),
                                        fft2: frame.fft2.as_ref(),
                                        y_max: frame.fft_y_max,
                                        show_ch1: self.view.ch_view.show_ch1(),
                                        show_ch2: self.view.ch_view.show_ch2(),
                                        stroke_width: self.settings.fft_stroke_width,
                                        show_guides: self.settings.show_voltage_guides,
                                    },
                                    &colors,
                                );
                            }
                        }

                        // Bottom 52px single-row control bar
                        live_bar::draw_live_bar(self, ui, &colors);
                    });
            }
            MainTab::Replay => {
                replay_view::draw_replay_view(self, ctx, &colors);
            }
            MainTab::Settings => {
                settings_view::draw_settings_view(self, ctx, &colors);
            }
        }

        flash_modal::draw_flash_modal(self, ctx, &colors);
        camera_zoom_modal::draw_camera_zoom_modal(self, ctx, &colors);
        self.handle_borderless_resize(ctx);

        // Windows 11 focus-aware accent border & rounded window edge
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
        let focus_changed = self.win_last_focused != Some(focused);
        let mut accent_changed = false;
        if focus_changed || self.win_accent_checked_at.elapsed() >= Duration::from_secs(2) {
            self.win_accent_checked_at = Instant::now();
            if let Some(rgb) = win11::read_system_accent_color() {
                if rgb != self.win_accent_rgb {
                    self.win_accent_rgb = rgb;
                    accent_changed = true;
                }
            }
        }
        let eff_border_accent = self.effective_accent_rgb();
        if focus_changed || accent_changed || eff_accent_changed {
            self.win_last_focused = Some(focused);
            if let Some(hwnd) = self.win_hwnd {
                win11::apply_border_color(hwnd, focused.then_some(eff_border_accent));
            }
        }
        if !maximized {
            let border_col = if focused {
                let (r, g, b) = eff_border_accent;
                egui::Color32::from_rgb(r, g, b)
            } else if colors.is_dark {
                egui::Color32::from_rgb(44, 44, 52)
            } else {
                egui::Color32::from_rgb(208, 208, 216)
            };
            let layer = egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("win_accent_border"),
            );
            ctx.layer_painter(layer).rect_stroke(
                ctx.screen_rect(),
                egui::CornerRadius::same(8),
                egui::Stroke::new(1.0_f32, border_col),
                egui::StrokeKind::Inside,
            );
        }

        // Smooth 60fps repaint cadence while keeping CPU usage low
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn format_channel_sub(ch: &cat_ears_core::ChannelRenderData) -> String {
    if ch.is_raw_mode {
        format!("{:.3} V", ch.stats.dc_v)
    } else {
        format!("{:.1} µV", ch.stats.rms)
    }
}

fn settings_file_path() -> Option<PathBuf> {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return Some(PathBuf::from(local).join("ExGView").join("recordings_dir.txt"));
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("recordings_dir.txt")))
}

fn load_saved_recordings_dir() -> Option<PathBuf> {
    let path = settings_file_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let dir = PathBuf::from(trimmed);
    dir.is_dir().then_some(dir)
}

fn save_recordings_dir(dir: &Path) {
    if let Some(cfg_path) = settings_file_path() {
        if let Some(parent) = cfg_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(cfg_path, dir.to_string_lossy().as_bytes());
    }
}

pub(crate) fn default_recordings_dir_for_exe() -> PathBuf {
    if let Some(env_default) = std::env::var_os("EXGVIEW_DEFAULT_DATA_DIR") {
        let p = PathBuf::from(env_default);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("recordings")))
        .unwrap_or_else(|| PathBuf::from("recordings"))
}

pub(crate) fn detect_recordings_dir() -> PathBuf {
    let dir = if let Some(env_dir) = std::env::var_os("EXGVIEW_RECORDINGS_DIR") {
        let p = PathBuf::from(env_dir);
        if !p.as_os_str().is_empty() {
            p
        } else {
            load_saved_recordings_dir().unwrap_or_else(default_recordings_dir_for_exe)
        }
    } else {
        load_saved_recordings_dir().unwrap_or_else(default_recordings_dir_for_exe)
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}
