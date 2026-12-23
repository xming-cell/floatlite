//! 常驻壳主循环与 `State`：托盘菜单、全局热键、悬浮球、快窗/面板调度、单实例、失败兜底与退出。
use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::Ime::ImmDisableIME;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_SPACE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessageW, GetWindowThreadProcessId, KillTimer, PostMessageW, PostQuitMessage,
    SetForegroundWindow, SetTimer, ShowWindow, TrackPopupMenu, TranslateMessage, HICON, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_DESTROY, WM_HOTKEY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_TIMER, WS_OVERLAPPED,
};

use crate::ai::engine::AiService;
use crate::ai::protocol::AiEvent;
use crate::capture::{self, CapturedImage};
use crate::cli::Cli;
use crate::core::layout;
use crate::events::{pop_event, push_event, Event, RegionOutcome, SelectionAskRequest};
use crate::imaging;
use crate::logging;
use crate::panel_child;
use crate::panel_host::PanelHost;
use crate::panel_state::{self, PanelGeometry};
use crate::platform::{tray, win};
use crate::selection::{self, SelectionController};
use crate::ui::region::{self, RegionSelector};
use crate::ui::{orb, quick::QuickWindow};

const HOTKEY_ID: i32 = 1;
const TIMER_ID: usize = 1;
/// 截图前等待面板与悬浮球隐藏的延时定时器。
const TIMER_SHOT: usize = 2;
const CAPTURE_DELAY_MS: u32 = 120;
const MENU_OPEN: u32 = 1;
const MENU_QUIT: u32 = 2;
const MENU_SELECTION: u32 = 3;
const MUTEX_NAME: &str = "Local\\FloatLite.Shell";
const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.ico");
/// 子进程从启动到 WebView2 报 ready 的最长容忍时间；超过就按失败兜底处理，避免快窗无限转圈。
const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);

/// 进程入口：解析参数、初始化日志，然后进入壳的主流程或 `--panel` 子进程流程。
pub fn run_from_env() {
    let started = Instant::now();
    let cli = match Cli::parse_env() {
        Ok(cli) => cli,
        Err(err) => {
            win::error_box("FloatLite", &err);
            return;
        }
    };
    let panel_mode = cli.panel;
    let log_path = match logging::init(cli.log_file.clone(), started) {
        Ok(path) => {
            log::info!("shell: log file {}", path.display());
            Some(path)
        }
        Err(err) => {
            if panel_mode {
                log::warn!("panel: 初始化日志失败：{err}");
            } else {
                win::error_box("FloatLite", &format!("初始化日志失败：{err}"));
            }
            None
        }
    };
    if let Err(err) = run(cli, log_path) {
        log::error!("fatal: {err}");
        if !panel_mode {
            win::error_box("FloatLite", &err);
        }
    }
}

fn run(cli: Cli, log_path: Option<PathBuf>) -> Result<(), String> {
    cli.check_runtime_support()?;
    if cli.panel {
        return panel_child::run(cli);
    }
    if let Some(url) = &cli.dev_url {
        log::info!("shell: dev mode, url={url}");
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mutex_name = win::wide(MUTEX_NAME);
    let _mutex = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }
        .map_err(|err| format!("创建单实例互斥体失败：{err}"))?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let woke = wake_existing_instance();
        log::info!("shell: existing instance detected, wake_sent={woke}");
        return Ok(());
    }

    // 壳只画快窗、不承载聊天输入：禁用壳进程的输入法，避免第三方 IME（如搜狗 35 MB）注入常驻壳后永不卸载；
    // 面板子进程不受影响，IME 只在 WebView2 所在进程里加载。
    let ime_disabled = unsafe { ImmDisableIME(0) }.as_bool();
    log::info!("shell: ime disabled in shell, ok={ime_disabled}");

    let hinstance = win::hinstance();
    let icon = win::load_icon(ICON_BYTES).ok_or_else(|| "解析 assets/icon.ico 失败".to_string())?;

    win::register_class("FloatLiteControl", Some(ctrl_wndproc), icon, hinstance)?;
    win::register_class("FloatLiteOrb", Some(orb::wndproc), icon, hinstance)?;
    win::register_class("FloatLiteRegion", Some(region::wndproc), icon, hinstance)?;

    let class = win::wide("FloatLiteControl");
    let title = win::wide("FloatLite");
    let ctrl_hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| format!("创建控制窗口失败：{err}"))?;

    let orb_hwnd = match orb::create(hinstance) {
        Ok(hwnd) => hwnd,
        Err(err) => {
            unsafe {
                let _ = DestroyWindow(ctrl_hwnd);
                let _ = DestroyIcon(icon);
            }
            return Err(err);
        }
    };

    let tray_added = tray::add(ctrl_hwnd, icon);
    let hotkey_ok = unsafe {
        RegisterHotKey(
            None,
            HOTKEY_ID,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_SPACE.0 as u32,
        )
        .is_ok()
    };
    let timer_ok = unsafe { SetTimer(Some(ctrl_hwnd), TIMER_ID, 1000, None) != 0 };
    log::info!("shell: windows ready (tray={tray_added}, hotkey={hotkey_ok}, timer={timer_ok})");

    let idle_timeout = Duration::from_secs(cli.panel_idle_seconds);
    let panel_geometry_path = panel_state::default_path();
    let panel_geometry = panel_state::load(&panel_geometry_path);
    let main_thread = unsafe { GetCurrentThreadId() };
    let mut state = State {
        ctrl_hwnd,
        orb_hwnd,
        quick: None,
        host: None,
        open: false,
        hidden_at: None,
        icon,
        tray_added,
        hotkey_ok,
        timer_ok,
        hinstance,
        cli,
        main_thread,
        idle_timeout,
        opened_at: None,
        log_path,
        panel_geometry_path,
        panel_geometry,
        ai: AiService::new(),
        overlay: None,
        capturing: false,
        pending_capture: None,
        capture_started: None,
        selection: SelectionController::new(hinstance, ctrl_hwnd, main_thread),
        pending_open_config: false,
        pending_ask: None,
    };

    let mut msg = MSG::default();
    let mut running = true;
    while running {
        let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if status.0 <= 0 {
            break;
        }
        if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
            log::info!("hotkey: Ctrl+Shift+Space");
            push_event(Event::TogglePanel);
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while running {
            let Some(event) = pop_event() else {
                break;
            };
            state.handle(event, &mut running);
        }
    }
    state.shutdown();
    log::info!("shell: exiting");
    Ok(())
}

fn wake_existing_instance() -> bool {
    unsafe {
        let class = win::wide("FloatLiteControl");
        let title = win::wide("FloatLite");
        let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr())) else {
            return false;
        };
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        }
        PostMessageW(Some(hwnd), win::WM_APP_OPEN, WPARAM(0), LPARAM(0)).is_ok()
    }
}

fn monitor_work_area(monitor: HMONITOR) -> Option<layout::Rect> {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            Some(layout::Rect {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            })
        } else {
            None
        }
    }
}

fn work_area_for_window(hwnd: HWND) -> layout::Rect {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_work_area(monitor).unwrap_or(layout::Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    })
}

fn work_area_for_rect(rect: layout::Rect) -> layout::Rect {
    let native = RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    let monitor = unsafe { MonitorFromRect(&native, MONITOR_DEFAULTTONEAREST) };
    monitor_work_area(monitor).unwrap_or(layout::Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    })
}

#[derive(Clone, Copy, Debug)]
enum CaptureMode {
    Region,
    Fullscreen,
}

struct State {
    ctrl_hwnd: HWND,
    orb_hwnd: HWND,
    quick: Option<QuickWindow>,
    host: Option<PanelHost>,
    open: bool,
    hidden_at: Option<Instant>,
    opened_at: Option<Instant>,
    log_path: Option<PathBuf>,
    panel_geometry_path: PathBuf,
    panel_geometry: Option<PanelGeometry>,
    icon: HICON,
    tray_added: bool,
    hotkey_ok: bool,
    timer_ok: bool,
    hinstance: windows::Win32::Foundation::HINSTANCE,
    cli: Cli,
    main_thread: u32,
    idle_timeout: Duration,
    ai: AiService,
    overlay: Option<RegionSelector>,
    /// 正在截图/选区中：面板与悬浮球已隐藏，不响应面板开关与菜单。
    capturing: bool,
    pending_capture: Option<CaptureMode>,
    capture_started: Option<Instant>,
    selection: SelectionController,
    /// 面板就绪后要直接打开 AI 配置页（来自划词结果“去配置”）。
    pending_open_config: bool,
    /// 面板就绪后要下发的划词追问（选区 + 问题，只留内存，不写日志）。
    pending_ask: Option<SelectionAskRequest>,
}

impl State {
    fn handle(&mut self, event: Event, running: &mut bool) {
        match event {
            Event::TogglePanel => {
                if self.capturing {
                    return;
                }
                log::debug!("event: TogglePanel");
                if self.open {
                    self.close_panel("toggle");
                } else {
                    self.open_panel();
                }
            }
            Event::OpenPanel => {
                if self.capturing {
                    return;
                }
                log::debug!("event: OpenPanel");
                self.open_panel();
            }
            Event::ClosePanel => {
                if self.capturing {
                    return;
                }
                log::debug!("event: ClosePanel");
                self.close_panel("request");
            }
            Event::RetryPanel => {
                if !self.capturing {
                    self.retry_panel();
                }
            }
            Event::OpenLog => self.open_log(),
            Event::ChildMessage { pid, message } => {
                if self.host.as_ref().is_some_and(|host| host.pid() == pid) {
                    self.handle_child(message);
                }
            }
            Event::ChildExited { pid } => {
                if self.host.as_ref().is_some_and(|host| host.pid() == pid) {
                    log::warn!("panel: child exited pid={pid}");
                    self.host = None;
                    self.pending_ask = None;
                    if self.open {
                        self.hidden_at = None;
                        self.opened_at = None;
                        if let Some(quick) = &self.quick {
                            quick.set_error();
                        }
                    }
                }
            }
            Event::AiWorker(event) => {
                let events = self.ai.handle_worker(event);
                self.dispatch_ai(events);
            }
            Event::Tick => self.tick(),
            Event::ShowMenu => {
                if !self.capturing {
                    self.show_menu();
                }
            }
            Event::Quit => *running = false,
            Event::CaptureNow => self.perform_capture(),
            Event::RegionFinished(outcome) => self.region_finished(outcome),
            Event::SelectionMouse(mouse) => {
                if !self.capturing {
                    self.selection.handle_mouse(mouse);
                }
            }
            Event::SelectionEscape => {
                if !self.capturing {
                    self.selection.handle_escape();
                }
            }
            Event::SelectionCaptureNow => {
                if !self.capturing {
                    self.selection.handle_capture_now();
                }
            }
            Event::SelectionTick => {
                if !self.capturing {
                    self.selection.handle_tick();
                }
            }
            Event::SelectionWorker(worker) => {
                if !self.capturing {
                    self.selection.handle_worker(worker);
                }
            }
            Event::SelectionToolbarClick(button) => {
                if !self.capturing {
                    self.selection.handle_toolbar_click(button);
                }
            }
            Event::SelectionToolbarVoiceMenu => {
                if !self.capturing {
                    self.selection.handle_toolbar_voice_menu();
                }
            }
            Event::SelectionResultClick(click) => {
                if !self.capturing {
                    self.selection.handle_result_click(click);
                }
            }
            Event::ToggleSelection => {
                if !self.capturing {
                    let next = !self.selection.enabled();
                    self.selection.set_enabled(next);
                }
            }
            Event::OpenConfig => {
                if !self.capturing {
                    self.open_config_panel();
                }
            }
            Event::SelectionAskSubmit => {
                if !self.capturing {
                    let ai_busy = self.ai.is_busy();
                    if let Some(request) = self.selection.handle_ask_submit(ai_busy) {
                        self.begin_ask(request);
                    }
                }
            }
        }
    }

    fn handle_child(&mut self, message: crate::core::protocol::ChildToShell) {
        use crate::core::protocol::ChildToShell;
        match message {
            ChildToShell::Ready => {
                if let Some(host) = self.host.as_mut() {
                    host.ready = true;
                }
                log::info!("panel: child ready");
                if self.open {
                    if let Some(host) = self.host.as_mut() {
                        let pid = host.pid();
                        unsafe {
                            let _ = AllowSetForegroundWindow(pid);
                        }
                        host.show();
                    }
                    self.try_deliver_open_config();
                    self.try_deliver_pending_ask();
                } else if let Some(host) = self.host.as_mut() {
                    host.hide();
                    self.hidden_at = Some(Instant::now());
                }
            }
            ChildToShell::Shown => {
                if self.open {
                    if let Some(quick) = &self.quick {
                        quick.hide();
                    }
                    self.hidden_at = None;
                    self.opened_at = None;
                    log::info!("panel: shown");
                }
            }
            ChildToShell::CloseRequested => self.close_panel("panel"),
            ChildToShell::Geometry { rect, dpi } => {
                let geometry = PanelGeometry::from_rect(rect, dpi);
                log::info!(
                    "panel: geometry left={} top={} logical={}x{} dpi={dpi}",
                    geometry.left,
                    geometry.top,
                    geometry.width_logical,
                    geometry.height_logical
                );
                self.panel_geometry = Some(geometry);
                if let Err(err) = panel_state::save(&self.panel_geometry_path, &geometry) {
                    log::warn!("panel: 保存窗口几何失败：{err}");
                }
            }
            ChildToShell::Failed { message } => {
                log::error!("panel: child failed: {message}");
                self.fail_open("child failed");
            }
            ChildToShell::AiRequest(request) => {
                let events = self.ai.handle_request(request, self.main_thread);
                self.dispatch_ai(events);
            }
            ChildToShell::Capture => {
                if self.capturing {
                    log::warn!("capture: 已在截图中，忽略区域截图请求");
                } else {
                    self.begin_capture(CaptureMode::Region);
                }
            }
            ChildToShell::ShareScreen => {
                if self.capturing {
                    log::warn!("capture: 已在截图中，忽略共享屏幕请求");
                } else {
                    self.begin_capture(CaptureMode::Fullscreen);
                }
            }
            ChildToShell::UploadImage { data } => self.handle_upload(data),
            ChildToShell::ImageRequest { attachment_id } => {
                let data = self
                    .ai
                    .pending_png(&attachment_id)
                    .map(|png| crate::imaging::base64_encode(&png));
                if data.is_none() {
                    log::info!("panel: pending image not found for preview");
                }
                if let Some(host) = self.host.as_mut() {
                    host.image_data(&attachment_id, data);
                }
            }
        }
    }

    fn begin_capture(&mut self, mode: CaptureMode) {
        if self.capturing || self.overlay.is_some() {
            return;
        }
        self.selection.dismiss();
        self.pending_open_config = false;
        self.pending_ask = None;
        self.capture_started = Some(Instant::now());
        log::info!("capture: begin {mode:?}");
        self.capturing = true;
        self.pending_capture = Some(mode);
        self.hidden_at = None;
        if let Some(quick) = &self.quick {
            quick.hide();
        }
        if let Some(host) = self.host.as_mut() {
            host.hide();
        }
        unsafe {
            let _ = ShowWindow(self.orb_hwnd, SW_HIDE);
            let _ = SetTimer(Some(self.ctrl_hwnd), TIMER_SHOT, CAPTURE_DELAY_MS, None);
        }
    }

    fn perform_capture(&mut self) {
        let Some(mode) = self.pending_capture.take() else {
            return;
        };
        let grab_started = Instant::now();
        let image = match capture::capture_screen() {
            Ok(image) => image,
            Err(err) => {
                log::error!("capture: 截屏失败：{err}");
                self.restore_after_capture();
                self.dispatch_ai(vec![AiEvent::Notice {
                    level: "error".into(),
                    message: format!("截屏失败：{err}"),
                }]);
                return;
            }
        };
        log::info!(
            "capture: grabbed {}x{} at ({},{}) in {} ms (+{} ms)",
            image.width,
            image.height,
            image.origin_x,
            image.origin_y,
            grab_started.elapsed().as_millis(),
            self.capture_started
                .map_or(0, |started| started.elapsed().as_millis())
        );
        match mode {
            CaptureMode::Fullscreen => self.finish_capture_with_image(image),
            CaptureMode::Region => match region::create(self.hinstance, image) {
                Ok(selector) => self.overlay = Some(selector),
                Err(err) => {
                    log::error!("capture: 创建选区窗口失败：{err}");
                    self.restore_after_capture();
                    self.dispatch_ai(vec![AiEvent::Notice {
                        level: "error".into(),
                        message: format!("无法打开选区：{err}"),
                    }]);
                }
            },
        }
    }

    fn region_finished(&mut self, outcome: RegionOutcome) {
        self.overlay = None;
        match outcome {
            RegionOutcome::Confirm(image) => {
                log::info!("capture: confirmed {}x{}", image.width, image.height);
                self.finish_capture_with_image(image);
            }
            RegionOutcome::Copy => {
                log::info!("capture: copied to clipboard");
                self.restore_after_capture();
                self.dispatch_ai(vec![AiEvent::Notice {
                    level: "success".into(),
                    message: "已复制截图到剪贴板".into(),
                }]);
            }
            RegionOutcome::CopyFailed(err) => {
                log::warn!("capture: copy failed: {err}");
                self.restore_after_capture();
                self.dispatch_ai(vec![AiEvent::Notice {
                    level: "error".into(),
                    message: format!("复制截图失败：{err}"),
                }]);
            }
            RegionOutcome::Cancel => {
                log::info!("capture: cancelled");
                self.restore_after_capture();
            }
        }
    }

    fn finish_capture_with_image(&mut self, image: CapturedImage) {
        let encode_started = Instant::now();
        let encoded = match imaging::encode_bgra(image.width, image.height, &image.bgra) {
            Ok(encoded) => encoded,
            Err(err) => {
                log::error!("capture: 图片编码失败：{err}");
                self.restore_after_capture();
                self.dispatch_ai(vec![AiEvent::Notice {
                    level: "error".into(),
                    message: format!("图片处理失败：{err}"),
                }]);
                return;
            }
        };
        log::info!(
            "capture: encoded {}x{} png={} bytes thumb={} chars in {} ms",
            encoded.width,
            encoded.height,
            encoded.png.len(),
            encoded.thumbnail.len(),
            encode_started.elapsed().as_millis()
        );
        let events = self.ai.set_pending_image(
            encoded.png,
            encoded.width,
            encoded.height,
            encoded.thumbnail,
        );
        self.restore_after_capture();
        log::info!(
            "capture: restore requested (+{} ms)",
            self.capture_started
                .map_or(0, |started| started.elapsed().as_millis())
        );
        self.dispatch_ai(events);
        log::info!(
            "capture: attachment dispatched (+{} ms)",
            self.capture_started
                .map_or(0, |started| started.elapsed().as_millis())
        );
    }

    fn restore_after_capture(&mut self) {
        self.capturing = false;
        self.pending_capture = None;
        unsafe {
            let _ = ShowWindow(self.orb_hwnd, SW_SHOWNOACTIVATE);
        }
        if self.open {
            if let Some(host) = self.host.as_mut() {
                if host.ready {
                    let pid = host.pid();
                    unsafe {
                        let _ = AllowSetForegroundWindow(pid);
                    }
                    host.show();
                }
            }
        }
    }

    fn handle_upload(&mut self, data: String) {
        let result = imaging::base64_decode(&data).and_then(|bytes| imaging::decode_upload(&bytes));
        match result {
            Ok(image) => {
                log::info!("upload: image {}x{}", image.width, image.height);
                let events = self.ai.set_pending_image(
                    image.png,
                    image.width,
                    image.height,
                    image.thumbnail,
                );
                self.dispatch_ai(events);
            }
            Err(err) => {
                log::warn!("upload: 图片无效：{err}");
                self.dispatch_ai(vec![AiEvent::Notice {
                    level: "error".into(),
                    message: err,
                }]);
            }
        }
    }

    fn dispatch_ai(&mut self, events: Vec<AiEvent>) {
        let Some(host) = self.host.as_mut() else {
            return;
        };
        for event in events {
            host.ai(event);
        }
    }

    fn open_panel(&mut self) {
        self.selection.dismiss();
        if self.open {
            if self.host.is_some() {
                return;
            }
            // 失败兜底后 Quick 错误窗仍在（open=true 但 host 已丢弃）：重新拉起子进程。
            log::info!("panel: retrying child after failed state");
        }
        if self.quick.is_none() {
            match QuickWindow::create(self.hinstance) {
                Ok(quick) => self.quick = Some(quick),
                Err(err) => {
                    log::error!("quick: create failed: {err}");
                    win::error_box("FloatLite", &err);
                    return;
                }
            }
        }
        let started = Instant::now();
        let rect = self.panel_rect();
        let dpi = unsafe { GetDpiForWindow(self.orb_hwnd).max(96) };
        self.open = true;
        orb::set_open(self.orb_hwnd, true);
        self.hidden_at = None;
        self.opened_at = Some(started);
        if let Some(quick) = &self.quick {
            quick.set_loading();
            quick.show_at(rect, dpi);
        }
        log::info!(
            "panel: open begin rect=({},{} {}x{}) dpi={dpi}",
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top
        );
        if self.host.is_none() {
            match PanelHost::spawn(&self.cli, self.main_thread) {
                Ok(host) => self.host = Some(host),
                Err(err) => {
                    log::error!("panel: spawn failed: {err}");
                    self.opened_at = None;
                    self.pending_open_config = false;
                    self.pending_ask = None;
                    if let Some(quick) = &self.quick {
                        quick.set_error();
                    }
                    return;
                }
            }
        }
        if let Some(host) = self.host.as_mut() {
            host.prepare(rect, dpi);
            if host.ready {
                let pid = host.pid();
                unsafe {
                    let _ = AllowSetForegroundWindow(pid);
                }
                host.show();
            }
        }
        self.try_deliver_open_config();
        self.try_deliver_pending_ask();
        log::debug!(
            "panel: open dispatched in {} us",
            started.elapsed().as_micros()
        );
    }

    /// 划词结果“去配置”：打开面板并切到 AI 配置页；面板未就绪时等 Ready/首次 show 后补发。
    fn open_config_panel(&mut self) {
        self.selection.dismiss();
        self.pending_open_config = true;
        self.open_panel();
        if !self.open {
            self.pending_open_config = false;
            return;
        }
        self.try_deliver_open_config();
    }

    fn try_deliver_open_config(&mut self) {
        if !self.pending_open_config || !self.open {
            return;
        }
        let Some(host) = self.host.as_mut() else {
            return;
        };
        if !host.ready {
            return;
        }
        host.open_config();
        self.pending_open_config = false;
    }

    /// 划词追问：把首次任务、沿用回答与追问交给面板，由前端新建“划词追问”会话并写入历史。
    fn begin_ask(&mut self, request: SelectionAskRequest) {
        self.pending_ask = Some(request);
        self.open_panel();
        self.try_deliver_pending_ask();
    }

    fn try_deliver_pending_ask(&mut self) {
        if self.pending_ask.is_none() || !self.open {
            return;
        }
        let Some(host) = self.host.as_mut() else {
            return;
        };
        if !host.ready {
            return;
        }
        let Some(request) = self.pending_ask.take() else {
            return;
        };
        host.start_ask(&request.prompt, &request.answer, &request.question);
        log::info!("selection: ask dispatched");
    }

    fn panel_rect(&self) -> crate::core::layout::Rect {
        let dpi = unsafe { GetDpiForWindow(self.orb_hwnd).max(96) };
        if let Some(geometry) = self.panel_geometry {
            let rect = geometry.to_rect(dpi);
            let work = work_area_for_rect(rect);
            let clamped = layout::clamp_panel_rect(rect, work, dpi);
            if clamped != rect {
                log::info!("panel: saved geometry clamped to work area");
            }
            return clamped;
        }
        let orb_rect = orb::visual_rect(self.orb_hwnd);
        let (width, height) = layout::panel_size(dpi);
        let gap = layout::scale(dpi, layout::PANEL_GAP);
        let work = work_area_for_window(self.orb_hwnd);
        let (x, y) = layout::panel_position(
            layout::Rect {
                left: orb_rect.left,
                top: orb_rect.top,
                right: orb_rect.right,
                bottom: orb_rect.bottom,
            },
            work,
            width,
            height,
            gap,
        );
        layout::clamp_panel_rect(
            layout::Rect {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            },
            work,
            dpi,
        )
    }

    fn close_panel(&mut self, reason: &str) {
        self.selection.dismiss();
        self.pending_open_config = false;
        self.pending_ask = None;
        if !self.open {
            return;
        }
        self.open = false;
        orb::set_open(self.orb_hwnd, false);
        self.opened_at = None;
        if let Some(quick) = &self.quick {
            quick.hide();
        }
        if let Some(host) = self.host.as_mut() {
            host.hide();
        }
        self.hidden_at = Some(Instant::now());
        log::info!(
            "panel: closed ({reason}), idle timeout={}s",
            self.idle_timeout.as_secs()
        );
        if self.idle_timeout.is_zero() {
            self.destroy_host("idle timeout 0");
        }
    }

    fn tick(&mut self) {
        if self.open
            && self
                .opened_at
                .is_some_and(|opened| opened.elapsed() >= STARTUP_TIMEOUT)
        {
            log::error!(
                "panel: child startup timed out after {} ms",
                STARTUP_TIMEOUT.as_millis()
            );
            self.fail_open("startup timeout");
        }
        if !self.open && self.host.is_some() {
            if let Some(hidden_at) = self.hidden_at {
                if hidden_at.elapsed() >= self.idle_timeout {
                    self.destroy_host("idle timeout");
                }
            }
        }
    }

    fn destroy_host(&mut self, reason: &str) {
        self.pending_ask = None;
        if let Some(mut host) = self.host.take() {
            log::info!("panel: destroying child pid={} ({reason})", host.pid());
            host.shutdown();
        }
        self.hidden_at = None;
    }

    /// 失败兜底：立刻丢弃 host（Drop 强杀子进程及其 WebView2），原生快窗切到可重试的错误态。
    fn fail_open(&mut self, reason: &str) {
        self.pending_ask = None;
        if let Some(host) = self.host.take() {
            log::warn!("panel: aborting child pid={} ({reason})", host.pid());
            drop(host);
        }
        self.hidden_at = None;
        self.opened_at = None;
        if self.open {
            if let Some(quick) = &self.quick {
                quick.set_error();
            }
        }
    }

    fn retry_panel(&mut self) {
        if !self.open {
            return;
        }
        log::info!("panel: retry requested");
        if let Some(host) = self.host.take() {
            log::warn!("panel: aborting child pid={} (retry)", host.pid());
            drop(host);
        }
        self.open = false;
        self.hidden_at = None;
        self.open_panel();
    }

    fn open_log(&mut self) {
        let path = self
            .log_path
            .clone()
            .unwrap_or_else(logging::default_log_path);
        let op = win::wide("open");
        let file = win::wide(&path.to_string_lossy());
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        let ok = result.0 as isize > 32;
        log::info!("shell: open log {} ok={ok}", path.display());
    }

    fn show_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let open = win::wide("打开面板");
            let selection_label = win::wide("划词助手");
            let quit = win::wide("退出 FloatLite");
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN as usize, PCWSTR(open.as_ptr()));
            let flags = MF_STRING
                | if self.selection.enabled() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let _ = AppendMenuW(
                menu,
                flags,
                MENU_SELECTION as usize,
                PCWSTR(selection_label.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, PCWSTR(quit.as_ptr()));
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(self.orb_hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                point.x,
                point.y,
                Some(0),
                self.orb_hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.orb_hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            match chosen.0 as u32 {
                MENU_OPEN => push_event(Event::OpenPanel),
                MENU_SELECTION => push_event(Event::ToggleSelection),
                MENU_QUIT => push_event(Event::Quit),
                _ => {}
            }
        }
    }

    fn shutdown(&mut self) {
        self.open = false;
        self.selection.shutdown();
        self.pending_open_config = false;
        self.pending_ask = None;
        self.ai.shutdown();
        self.capturing = false;
        self.pending_capture = None;
        self.overlay = None;
        if let Some(quick) = &self.quick {
            quick.hide();
        }
        self.destroy_host("shutdown");
        self.quick = None;
        if self.tray_added {
            tray::remove(self.ctrl_hwnd, self.icon);
            self.tray_added = false;
        }
        if self.hotkey_ok {
            unsafe {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            }
            self.hotkey_ok = false;
        }
        if self.timer_ok {
            unsafe {
                let _ = KillTimer(Some(self.ctrl_hwnd), TIMER_ID);
            }
            self.timer_ok = false;
        }
        unsafe {
            let _ = KillTimer(Some(self.ctrl_hwnd), TIMER_SHOT);
        }
        unsafe {
            let _ = DestroyWindow(self.orb_hwnd);
            let _ = DestroyWindow(self.ctrl_hwnd);
            if !self.icon.0.is_null() {
                let _ = DestroyIcon(self.icon);
                self.icon = HICON(ptr::null_mut());
            }
        }
        log::info!("shell: shutdown complete");
    }
}

unsafe extern "system" fn ctrl_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        win::WM_APP_TRAY => {
            match lparam.0 as u32 {
                WM_LBUTTONUP => push_event(Event::TogglePanel),
                WM_RBUTTONUP => push_event(Event::ShowMenu),
                _ => {}
            }
            LRESULT(0)
        }
        win::WM_APP_OPEN => {
            log::info!("shell: wake requested by another instance");
            push_event(Event::OpenPanel);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_ID => {
            push_event(Event::Tick);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_SHOT => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_SHOT);
            }
            push_event(Event::CaptureNow);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == selection::timer_capture() => {
            unsafe {
                let _ = KillTimer(Some(hwnd), selection::TIMER_SELECTION_CAPTURE);
            }
            push_event(Event::SelectionCaptureNow);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == selection::timer_ui() => {
            push_event(Event::SelectionTick);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
