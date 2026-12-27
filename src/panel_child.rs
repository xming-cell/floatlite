//! `--panel` 子进程：独立窗口、WebView2 生命周期（挂起/销毁）、自定义协议加载嵌入前端、stdin 命令分发与 IPC 回传。
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::ptr;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

use raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
use webview2_com::TrySuspendCompletedHandler;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetWindowRect,
    PostThreadMessageW, SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow,
    TranslateMessage, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, HWND_TOPMOST, MINMAXINFO, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE, WM_EXITSIZEMOVE,
    WM_GETMINMAXINFO, WM_NCCALCSIZE, WM_NCLBUTTONDOWN, WM_SIZE, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
};
use windows_core::Interface;
use wry::http::{Response, StatusCode};
use wry::{
    MemoryUsageLevel, PageLoadEvent, Theme, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

use crate::ai::history::{self, HistoryStore};
use crate::ai::protocol::{encode_event, AiEvent};
use crate::capture;
use crate::cli::Cli;
use crate::core::ipc::{parse_command, Command, PreviewSource, ResizeEdge};
use crate::core::layout::{self, Rect};
use crate::core::protocol::{decode_shell, encode_child, ChildToShell, ShellToChild};
use crate::imaging;
use crate::platform::win;

const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.ico");
/// 面板子进程顶层窗口类名；壳的划词捕获用它识别「点击落在面板内」，改名前要同步。
pub(crate) const PANEL_WINDOW_CLASS: &str = "FloatLitePanel";
const INDEX_HTML: &[u8] = include_bytes!("../frontend/dist/index.html");
const INDEX_URL: &str = "floatlite://localhost/index.html";
/// 保留 wry 默认关闭的特色功能，再关掉后台联网/更新/扩展/sync 等用不到的能力。
const BROWSER_ARGS: &str = concat!(
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection ",
    "--disable-background-networking --disable-component-update --disable-default-apps ",
    "--disable-sync --disable-extensions --disable-domain-reliability --disable-breakpad ",
    "--no-first-run --no-default-browser-check --disable-background-mode ",
    "--disable-client-side-phishing-detection --metrics-recording-only"
);

enum Incoming {
    Message(ShellToChild),
    Eof,
}

struct ChildState {
    hwnd: HWND,
    webview: WebView,
    ready: bool,
    visible: bool,
    pending_show: bool,
    frontend_ready: bool,
    pending_open_config: bool,
    /// 等待页面就绪后下发的划词追问（选区 + 问题，只留内存）。
    pending_ask: Option<(String, String, String)>,
    generation: u64,
    started: Instant,
    /// 当前预览原图（PNG）；token 只服务当前图，换图/关闭即失效。
    preview_cache: Arc<Mutex<Option<PreviewSlot>>>,
    preview_token: u64,
    /// 已向壳发出原图请求、等待回传的待发附件 id。
    preview_pending: Option<String>,
    /// dev 模式（--dev-url）下自定义协议不可用，预览改用 data URL。
    dev_mode: bool,
}

struct PreviewSlot {
    token: u64,
    bytes: Vec<u8>,
}

thread_local! {
    static STATE: RefCell<Option<ChildState>> = const { RefCell::new(None) };
    static PENDING: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
    static LATE_READY: Cell<bool> = const { Cell::new(false) };
}

struct HwndTarget(HWND);

impl HasWindowHandle for HwndTarget {
    fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
        let raw_handle = NonZeroIsize::new(self.0 .0 as isize)
            .ok_or(raw_window_handle::HandleError::Unavailable)?;
        let mut handle = Win32WindowHandle::new(raw_handle);
        handle.hinstance = NonZeroIsize::new(win::hinstance().0 as isize);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

/// `--panel` 子进程入口：自带隐藏面板窗口和 WebView2，经标准流受壳控制。
pub(crate) fn run(cli: Cli) -> Result<(), String> {
    match run_inner(&cli) {
        Ok(()) => Ok(()),
        Err(err) => {
            log::error!("panel: fatal: {err}");
            emit(ChildToShell::Failed {
                message: err.clone(),
            });
            Err(err)
        }
    }
}

fn run_inner(cli: &Cli) -> Result<(), String> {
    cli.check_runtime_support()?;
    let started = Instant::now();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let hinstance = win::hinstance();
    let icon = win::load_icon(ICON_BYTES).unwrap_or(HICON_NULL);
    win::register_class(PANEL_WINDOW_CLASS, Some(wndproc), icon, hinstance)?;

    let class = win::wide(PANEL_WINDOW_CLASS);
    let title = win::wide("FloatLite");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_CLIPCHILDREN | WS_THICKFRAME,
            0,
            0,
            layout::PANEL_WIDTH,
            layout::PANEL_HEIGHT,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| format!("创建面板窗口失败：{err}"))?;

    let target = HwndTarget(hwnd);
    let dev_url = cli.dev_url.clone();
    let devtools = cli.devtools;
    let preview_cache: Arc<Mutex<Option<PreviewSlot>>> = Arc::new(Mutex::new(None));
    let protocol_cache = Arc::clone(&preview_cache);
    let builder = WebViewBuilder::new()
        .with_custom_protocol("floatlite".to_string(), move |_id, request| {
            let path = request.uri().path();
            if path == "/" || path == "/index.html" {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .body(Cow::Borrowed(INDEX_HTML))
                    .unwrap()
            } else if let Some(token) = preview_token_from_path(path) {
                let bytes = protocol_cache.lock().ok().and_then(|cache| {
                    cache
                        .as_ref()
                        .filter(|slot| slot.token == token)
                        .map(|slot| slot.bytes.clone())
                });
                match bytes {
                    Some(bytes) => Response::builder()
                        .status(StatusCode::OK)
                        .header("Content-Type", "image/png")
                        .header("Cache-Control", "no-store")
                        .body(Cow::Owned(bytes))
                        .unwrap(),
                    None => Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .header("Content-Type", "text/plain; charset=utf-8")
                        .body(Cow::Borrowed(&b"not found"[..]))
                        .unwrap(),
                }
            } else {
                Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .body(Cow::Borrowed(&b"not found"[..]))
                    .unwrap()
            }
        })
        .with_ipc_handler(|request| {
            if let Some(command) = parse_command(request.body()) {
                PENDING.with(|queue| queue.borrow_mut().push(command));
            } else {
                log::warn!("ipc: 忽略未知或非法命令");
            }
        })
        .with_on_page_load_handler(|event, url| match event {
            PageLoadEvent::Started => on_page_started(&url),
            PageLoadEvent::Finished => on_page_finished(&url),
        })
        .with_devtools(devtools || dev_url.is_some())
        .with_visible(false)
        .with_focused(false)
        .with_hotkeys_zoom(false)
        .with_background_color((0xEE, 0xF1, 0xED, 0xFF))
        .with_additional_browser_args(BROWSER_ARGS)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_theme(Theme::Light);
    let builder = match &dev_url {
        Some(url) => {
            log::info!("panel: loading dev url {url}");
            builder.with_url(url)
        }
        None => builder.with_url(INDEX_URL),
    };
    let webview = match builder.build(&target) {
        Ok(webview) => webview,
        Err(err) => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(format!("创建 WebView2 失败：{err}"));
        }
    };
    log::info!(
        "panel: child initialized in {} ms",
        started.elapsed().as_millis()
    );
    #[cfg(debug_assertions)]
    if devtools {
        webview.open_devtools();
    }

    STATE.with(|cell| {
        let dev_mode = dev_url.is_some();
        *cell.borrow_mut() = Some(ChildState {
            hwnd,
            webview,
            ready: false,
            visible: false,
            pending_show: false,
            frontend_ready: false,
            pending_open_config: false,
            pending_ask: None,
            generation: 0,
            started,
            preview_cache,
            preview_token: 0,
            preview_pending: None,
            dev_mode,
        });
    });
    if LATE_READY.with(|flag| flag.replace(false)) {
        STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.on_page_finished();
            }
        });
    }

    let main_thread = unsafe { GetCurrentThreadId() };
    let (in_tx, in_rx) = mpsc::channel::<Incoming>();
    thread::Builder::new()
        .name("panel-stdin".to_string())
        .spawn(move || read_stdin(in_tx, main_thread))
        .map_err(|err| format!("启动面板输入线程失败：{err}"))?;

    let mut running = true;
    let mut msg = MSG::default();
    while running {
        let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if status.0 <= 0 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while let Ok(incoming) = in_rx.try_recv() {
            match incoming {
                Incoming::Message(message) => {
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            state.handle_shell(message, &mut running);
                        }
                    });
                }
                Incoming::Eof => {
                    log::info!("panel: stdin closed, exiting");
                    running = false;
                }
            }
        }
        let commands: Vec<Command> = PENDING.with(|queue| queue.borrow_mut().drain(..).collect());
        for command in commands {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.handle_command(command);
                }
            });
        }
    }

    let state = STATE.with(|cell| cell.borrow_mut().take());
    drop(state);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    log::info!("panel: exiting");
    Ok(())
}

const HICON_NULL: windows::Win32::UI::WindowsAndMessaging::HICON =
    windows::Win32::UI::WindowsAndMessaging::HICON(ptr::null_mut());

fn read_stdin(tx: mpsc::Sender<Incoming>, main_thread: u32) {
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => {
                let _ = tx.send(Incoming::Eof);
                wake(main_thread);
                break;
            }
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match decode_shell(trimmed) {
                    Some(message) => {
                        let _ = tx.send(Incoming::Message(message));
                        wake(main_thread);
                    }
                    None => log::warn!("panel: 忽略无法识别的壳命令"),
                }
            }
            Err(err) => {
                log::warn!("panel: 读取标准输入失败：{err}");
                let _ = tx.send(Incoming::Eof);
                wake(main_thread);
                break;
            }
        }
    }
}

fn wake(main_thread: u32) {
    unsafe {
        let _ = PostThreadMessageW(main_thread, win::WM_APP_WAKE, WPARAM(0), LPARAM(0));
    }
}

fn emit(message: ChildToShell) {
    let line = encode_child(&message);
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    if lock
        .write_all(line.as_bytes())
        .and_then(|_| lock.flush())
        .is_err()
    {
        log::warn!("panel: 写入标准输出失败");
    }
}

fn on_page_finished(url: &str) {
    log::info!("panel: page load finished {url}");
    let applied = STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        match borrow.as_mut() {
            Some(state) => {
                state.on_page_finished();
                true
            }
            None => false,
        }
    });
    if !applied {
        LATE_READY.with(|flag| flag.set(true));
    }
}

fn on_page_started(url: &str) {
    log::info!("panel: page load started {url}");
    STATE.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.frontend_ready = false;
        }
    });
}

impl ChildState {
    fn on_page_finished(&mut self) {
        if self.ready {
            if self.visible {
                log::info!("panel: page finished while visible, re-notifying frontend");
                self.notify_frontend_shown();
            }
            return;
        }
        self.ready = true;
        log::info!(
            "panel: webview ready in {} ms",
            self.started.elapsed().as_millis()
        );
        emit(ChildToShell::Ready);
        if self.pending_show {
            self.do_show();
        }
    }

    fn handle_shell(&mut self, message: ShellToChild, running: &mut bool) {
        match message {
            ShellToChild::Prepare { rect, dpi } => self.prepare(rect, dpi),
            ShellToChild::Show => self.do_show(),
            ShellToChild::Hide => self.do_hide(),
            ShellToChild::Quit => {
                log::info!("panel: quit requested");
                *running = false;
            }
            ShellToChild::AiEvent(event) => self.deliver_ai_event(*event),
            ShellToChild::OpenConfig => self.request_open_config(),
            ShellToChild::StartAsk {
                prompt,
                answer,
                question,
            } => self.start_ask(&prompt, &answer, &question),
            ShellToChild::ImageData {
                attachment_id,
                data,
            } => self.receive_image_data(&attachment_id, data),
        }
    }

    fn start_ask(&mut self, prompt: &str, answer: &str, question: &str) {
        self.pending_ask = Some((prompt.to_string(), answer.to_string(), question.to_string()));
        self.try_start_ask();
    }

    fn try_start_ask(&mut self) {
        if !self.visible || !self.frontend_ready {
            return;
        }
        let Some((prompt, answer, question)) = self.pending_ask.take() else {
            return;
        };
        let script = format!(
            "window.__floatliteAsk && window.__floatliteAsk({}, {}, {})",
            serde_json::to_string(&prompt).unwrap_or_else(|_| "\"\"".to_string()),
            serde_json::to_string(&answer).unwrap_or_else(|_| "\"\"".to_string()),
            serde_json::to_string(&question).unwrap_or_else(|_| "\"\"".to_string())
        );
        if let Err(err) = self.webview.evaluate_script(&script) {
            log::warn!("panel: 发送划词追问失败：{err}");
        }
    }

    fn request_open_config(&mut self) {
        self.pending_open_config = true;
        self.try_open_config();
    }

    fn try_open_config(&mut self) {
        if !self.pending_open_config || !self.visible || !self.frontend_ready {
            return;
        }
        self.pending_open_config = false;
        if let Err(err) = self
            .webview
            .evaluate_script("window.__floatliteOpenConfig && window.__floatliteOpenConfig()")
        {
            log::warn!("panel: 打开 AI 配置页失败：{err}");
        }
    }

    fn prepare(&mut self, rect: Rect, dpi: u32) {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        log::info!(
            "panel: prepare {width}x{height} at {},{} dpi={dpi}",
            rect.left,
            rect.top
        );
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        apply_round_region(self.hwnd, width, height, dpi);
    }

    fn do_show(&mut self) {
        if !self.ready {
            self.pending_show = true;
            return;
        }
        self.pending_show = false;
        self.generation += 1;
        let started = Instant::now();
        if let Err(err) = self.webview.set_visible(true) {
            log::warn!("panel: set_visible(true) 失败：{err}");
        }
        if let Ok(view) = self.webview.webview().cast::<ICoreWebView2_3>() {
            unsafe {
                let _ = view.Resume();
            }
        }
        if let Err(err) = self
            .webview
            .set_memory_usage_level(MemoryUsageLevel::Normal)
        {
            log::warn!("panel: set_memory_usage_level(Normal) 失败：{err}");
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = SetForegroundWindow(self.hwnd);
        }
        if let Err(err) = self.webview.focus() {
            log::warn!("panel: webview focus 失败：{err}");
        }
        self.visible = true;
        log::info!("panel: shown in {} ms", started.elapsed().as_millis());
        emit(ChildToShell::Shown);
        self.notify_frontend_shown();
        self.try_open_config();
        self.try_start_ask();
    }

    /// 页面可能在 show 之后才重新加载/挂载；通知一次不够，需要页面就绪握手与加载完成时补发。
    fn notify_frontend_shown(&self) {
        if let Err(err) = self
            .webview
            .evaluate_script("window.__floatliteShown && window.__floatliteShown()")
        {
            log::warn!("panel: 通知前端已显示失败：{err}");
        }
    }

    fn do_hide(&mut self) {
        self.pending_show = false;
        self.visible = false;
        self.generation += 1;
        let generation = self.generation;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        if let Err(err) = self.webview.set_visible(false) {
            log::warn!("panel: set_visible(false) 失败：{err}");
        }
        if let Err(err) = self.webview.set_memory_usage_level(MemoryUsageLevel::Low) {
            log::warn!("panel: set_memory_usage_level(Low) 失败：{err}");
        }
        match self.webview.webview().cast::<ICoreWebView2_3>() {
            Ok(view) => {
                let handler =
                    TrySuspendCompletedHandler::create(Box::new(move |error, successful| {
                        error?;
                        let suspended = successful;
                        let current = STATE
                            .with(|cell| cell.borrow().as_ref().map(|state| state.generation))
                            == Some(generation);
                        if suspended && current {
                            unsafe {
                                let _ = EmptyWorkingSet(GetCurrentProcess());
                            }
                            log::info!("panel: suspended (generation {generation})");
                        } else if !current {
                            // 挂起完成时面板已被重新显示：再 Resume 一次，避免停在挂起状态。
                            STATE.with(|cell| {
                                if let Some(state) = cell.borrow().as_ref() {
                                    if let Ok(view) =
                                        state.webview.webview().cast::<ICoreWebView2_3>()
                                    {
                                        unsafe {
                                            let _ = view.Resume();
                                        }
                                    }
                                }
                            });
                        }
                        Ok(())
                    }));
                if let Err(err) = unsafe { view.TrySuspend(&handler) } {
                    log::warn!("panel: TrySuspend 请求失败：{err}");
                }
            }
            Err(err) => log::warn!("panel: 当前 WebView2 不支持 TrySuspend：{err}"),
        }
        unsafe {
            let _ = EmptyWorkingSet(GetCurrentProcess());
        }
        log::info!("panel: hidden");
    }

    fn handle_command(&mut self, command: Command) {
        log::info!("ipc: {command:?}");
        match command {
            Command::Close => emit(ChildToShell::CloseRequested),
            Command::PageReady => {
                self.frontend_ready = true;
                if self.visible {
                    log::info!("panel: page ready while visible, notifying frontend");
                    self.notify_frontend_shown();
                }
                self.try_open_config();
                self.try_start_ask();
            }
            Command::Ping => {
                let _ = self.webview.evaluate_script(
                    "window.__floatliteReceive && window.__floatliteReceive('pong')",
                );
            }
            Command::Drag => unsafe {
                let _ = ReleaseCapture();
                SendMessageW(
                    self.hwnd,
                    WM_NCLBUTTONDOWN,
                    Some(WPARAM(HTCAPTION as usize)),
                    Some(LPARAM(0)),
                );
            },
            Command::Resize(edge) => self.begin_resize(edge),
            Command::Ai(request) => emit(ChildToShell::AiRequest(request)),
            Command::Capture => emit(ChildToShell::Capture),
            Command::ShareScreen => emit(ChildToShell::ShareScreen),
            Command::Upload => self.upload_image(),
            Command::SaveImage { session_id, index } => self.save_message_image(&session_id, index),
            Command::OpenUrl { url } => self.open_url(&url),
            Command::ImagePreview { source } => self.preview_image(source),
            Command::CloseImagePreview => self.close_image_preview(),
            Command::CopyPreviewImage => self.copy_preview_image(),
            Command::SavePreviewImage => self.save_preview_image(),
        }
    }

    fn preview_image(&mut self, source: PreviewSource) {
        self.preview_pending = None;
        if let Ok(mut cache) = self.preview_cache.lock() {
            *cache = None;
        }
        match source {
            PreviewSource::Message { session_id, index } => {
                let store = HistoryStore::new(history::default_dir());
                let bytes = store
                    .load(&session_id)
                    .and_then(|session| session.messages.get(index).and_then(|m| m.image.clone()))
                    .and_then(|meta| store.load_image(&session_id, &meta.file));
                match bytes {
                    Some(bytes) => match self.set_preview_bytes(bytes) {
                        Ok(src) => self.send_preview_result(Ok(src)),
                        Err(err) => self.send_preview_result(Err(err)),
                    },
                    None => self.send_preview_result(Err("图片不存在或无法读取".to_string())),
                }
            }
            PreviewSource::Pending { attachment_id } => {
                self.preview_pending = Some(attachment_id.clone());
                emit(ChildToShell::ImageRequest { attachment_id });
            }
        }
    }

    fn receive_image_data(&mut self, attachment_id: &str, data: Option<String>) {
        if self.preview_pending.as_deref() != Some(attachment_id) {
            log::info!("panel: ignore stale image data");
            return;
        }
        self.preview_pending = None;
        let result = match data {
            Some(text) => match imaging::base64_decode(&text) {
                Ok(bytes) => self.set_preview_bytes(bytes),
                Err(_) => Err("图片数据无效".to_string()),
            },
            None => Err("图片不存在或无法读取".to_string()),
        };
        match result {
            Ok(src) => self.send_preview_result(Ok(src)),
            Err(err) => {
                if let Ok(mut cache) = self.preview_cache.lock() {
                    *cache = None;
                }
                self.send_preview_result(Err(err));
            }
        }
    }

    fn set_preview_bytes(&mut self, bytes: Vec<u8>) -> Result<String, String> {
        if bytes.is_empty() {
            return Err("图片不存在或无法读取".to_string());
        }
        self.preview_token = self.preview_token.wrapping_add(1);
        if self.preview_token == 0 {
            self.preview_token = 1;
        }
        let token = self.preview_token;
        let src = if self.dev_mode {
            format!("data:image/png;base64,{}", imaging::base64_encode(&bytes))
        } else {
            format!("http://floatlite.localhost/image/{token}")
        };
        let mut cache = self
            .preview_cache
            .lock()
            .map_err(|_| "图片预览不可用".to_string())?;
        *cache = Some(PreviewSlot { token, bytes });
        Ok(src)
    }

    fn close_image_preview(&mut self) {
        self.preview_pending = None;
        if let Ok(mut cache) = self.preview_cache.lock() {
            *cache = None;
        }
    }

    fn cached_preview_bytes(&self) -> Option<Vec<u8>> {
        self.preview_cache
            .lock()
            .ok()
            .and_then(|cache| cache.as_ref().map(|slot| slot.bytes.clone()))
    }

    fn copy_preview_image(&self) {
        let Some(bytes) = self.cached_preview_bytes() else {
            self.notice("error", "没有可复制的图片".to_string());
            return;
        };
        match imaging::decode_png_bgra(&bytes) {
            Ok((width, height, bgra)) => {
                let image = capture::CapturedImage {
                    width,
                    height,
                    bgra,
                    origin_x: 0,
                    origin_y: 0,
                };
                match capture::copy_to_clipboard(self.hwnd, &image) {
                    Ok(()) => self.notice("success", "已复制图片".to_string()),
                    Err(err) => self.notice("error", err),
                }
            }
            Err(err) => self.notice("error", err),
        }
    }

    fn save_preview_image(&self) {
        let Some(bytes) = self.cached_preview_bytes() else {
            self.notice("error", "没有可保存的图片".to_string());
            return;
        };
        self.save_png_bytes(&bytes);
    }

    fn send_preview_result(&self, result: Result<String, String>) {
        let value = match result {
            Ok(src) => serde_json::json!({ "ok": true, "src": src }),
            Err(error) => serde_json::json!({ "ok": false, "error": error }),
        };
        let script =
            format!("window.__floatliteImagePreview && window.__floatliteImagePreview({value})");
        if let Err(err) = self.webview.evaluate_script(&script) {
            log::warn!("panel: 发送图片预览结果失败：{err}");
        }
    }

    /// 用系统浏览器打开引用链接。URL 已由 `core::ipc::validate_open_url` 限制为
    /// `http` / `https`；这里只记 scheme 与主机，不记完整地址。
    fn open_url(&self, url: &str) {
        let op = crate::platform::win::wide("open");
        let target = crate::platform::win::wide(url);
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        let ok = result.0 as isize > 32;
        if ok {
            let host = url
                .split_once("://")
                .map(|(_, rest)| rest.split('/').next().unwrap_or(""))
                .unwrap_or("");
            log::info!("panel: open url host={host} ok=true");
        } else {
            log::warn!("panel: open url failed code={}", result.0 as isize);
            self.notice("error", "无法打开链接，请手动复制".to_string());
        }
    }

    fn upload_image(&self) {
        match pick_open_image(self.hwnd) {
            Ok(Some(path)) => {
                let meta = match std::fs::metadata(&path) {
                    Ok(meta) => meta,
                    Err(err) => {
                        self.notice("error", format!("无法读取图片：{err}"));
                        return;
                    }
                };
                if meta.len() > imaging::MAX_UPLOAD_BYTES {
                    self.notice("error", "图片不能超过 16MB".to_string());
                    return;
                }
                match std::fs::read(&path) {
                    Ok(bytes) => emit(ChildToShell::UploadImage {
                        data: imaging::base64_encode(&bytes),
                    }),
                    Err(err) => self.notice("error", format!("无法读取图片：{err}")),
                }
            }
            Ok(None) => {}
            Err(err) => {
                log::warn!("upload: {err}");
                self.notice("error", err);
            }
        }
    }

    fn save_message_image(&self, session_id: &str, index: usize) {
        let store = HistoryStore::new(history::default_dir());
        let file = store
            .load(session_id)
            .and_then(|session| session.messages.get(index).and_then(|m| m.image.clone()))
            .map(|meta| meta.file);
        let Some(file) = file else {
            self.notice("error", "图片不存在或无法读取".to_string());
            return;
        };
        let Some(bytes) = store.load_image(session_id, &file) else {
            self.notice("error", "图片不存在或无法读取".to_string());
            return;
        };
        self.save_png_bytes(&bytes);
    }

    fn save_png_bytes(&self, bytes: &[u8]) {
        match pick_save_png(self.hwnd) {
            Ok(Some(mut path)) => {
                if path.extension().is_none() {
                    path.set_extension("png");
                }
                match std::fs::write(&path, bytes) {
                    Ok(()) => {
                        log::info!("panel: saved image to {}", path.display());
                        self.notice("success", "已保存图片".to_string());
                    }
                    Err(err) => self.notice("error", format!("保存图片失败：{err}")),
                }
            }
            Ok(None) => {}
            Err(err) => {
                log::warn!("save_image: {err}");
                self.notice("error", err);
            }
        }
    }

    fn notice(&self, level: &str, message: String) {
        let message: String = message.chars().take(300).collect();
        self.deliver_ai_event(AiEvent::Notice {
            level: level.to_string(),
            message,
        });
    }

    fn begin_resize(&mut self, edge: ResizeEdge) {
        let hit = match edge {
            ResizeEdge::North => HTTOP,
            ResizeEdge::South => HTBOTTOM,
            ResizeEdge::East => HTRIGHT,
            ResizeEdge::West => HTLEFT,
            ResizeEdge::NorthEast => HTTOPRIGHT,
            ResizeEdge::NorthWest => HTTOPLEFT,
            ResizeEdge::SouthEast => HTBOTTOMRIGHT,
            ResizeEdge::SouthWest => HTBOTTOMLEFT,
        };
        log::info!("panel: resize begin ({edge:?})");
        unsafe {
            let _ = ReleaseCapture();
            SendMessageW(
                self.hwnd,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(hit as usize)),
                Some(LPARAM(0)),
            );
        }
    }

    fn deliver_ai_event(&self, event: AiEvent) {
        let pending_attachment = matches!(
            &event,
            AiEvent::Attachment {
                attachment: Some(_)
            }
        );
        let value = encode_event(&event);
        let script = format!("window.__floatliteReceive && window.__floatliteReceive({value})");
        if let Err(err) = self.webview.evaluate_script(&script) {
            log::warn!("panel: 转发 AI 事件失败：{err}");
        } else if pending_attachment {
            log::info!("panel: pending attachment delivered");
        }
    }
}

fn preview_token_from_path(path: &str) -> Option<u64> {
    let raw = path.strip_prefix("/image/")?;
    if raw.is_empty() || raw.len() > 20 || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>().ok().filter(|token| *token != 0)
}

fn dialog_filter(pairs: &[(&str, &str)]) -> Vec<u16> {
    let mut out = Vec::new();
    for (label, pattern) in pairs {
        out.extend(label.encode_utf16());
        out.push(0);
        out.extend(pattern.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

fn pick_open_image(owner: HWND) -> Result<Option<PathBuf>, String> {
    let filter = dialog_filter(&[(
        "图片 (*.png;*.jpg;*.jpeg;*.webp;*.bmp)",
        "*.png;*.jpg;*.jpeg;*.webp;*.bmp",
    )]);
    let title = win::wide("选择图片");
    let mut buffer = vec![0u16; 32768];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok.as_bool() {
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            return Ok(None);
        }
        return Ok(Some(PathBuf::from(String::from_utf16_lossy(
            &buffer[..len],
        ))));
    }
    let err = unsafe { CommDlgExtendedError() };
    if err.0 == 0 {
        Ok(None)
    } else {
        Err(format!("打开文件对话框失败（错误码 {}）", err.0))
    }
}

fn pick_save_png(owner: HWND) -> Result<Option<PathBuf>, String> {
    let filter = dialog_filter(&[("PNG 图片 (*.png)", "*.png")]);
    let title = win::wide("保存图片");
    let def_ext = win::wide("png");
    let mut buffer = vec![0u16; 32768];
    let default_name = "floatlite.png";
    for (i, c) in default_name.encode_utf16().enumerate() {
        buffer[i] = c;
    }
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_OVERWRITEPROMPT
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok.as_bool() {
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            return Ok(None);
        }
        return Ok(Some(PathBuf::from(String::from_utf16_lossy(
            &buffer[..len],
        ))));
    }
    let err = unsafe { CommDlgExtendedError() };
    if err.0 == 0 {
        Ok(None)
    } else {
        Err(format!("保存文件对话框失败（错误码 {}）", err.0))
    }
}

/// 与原生快窗共用 20px 逻辑圆角，避免面板窗口是直角而快窗是圆角。
fn apply_round_region(hwnd: HWND, width: i32, height: i32, dpi: u32) {
    let radius = ((20 * dpi.max(96) + 48) / 96) as i32;
    let region = unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2) };
    if region.0.is_null() {
        return;
    }
    unsafe {
        let _ = SetWindowRgn(hwnd, Some(region), true);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0),
        WM_GETMINMAXINFO => {
            apply_min_max_info(hwnd, lparam);
            LRESULT(0)
        }
        WM_SIZE => {
            apply_window_round_region(hwnd);
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            finish_move_or_resize(hwnd);
            LRESULT(0)
        }
        WM_CLOSE => {
            emit(ChildToShell::CloseRequested);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// WS_THICKFRAME 让系统尺寸循环可用；去掉非客户区，确保 WebView2 仍铺满整个面板。
unsafe fn apply_min_max_info(hwnd: HWND, lparam: LPARAM) {
    let info = lparam.0 as *mut MINMAXINFO;
    if info.is_null() {
        return;
    }
    let dpi = GetDpiForWindow(hwnd).max(96);
    let (min_w, min_h) = layout::min_panel_size(dpi);
    (*info).ptMinTrackSize.x = min_w;
    (*info).ptMinTrackSize.y = min_h;
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut monitor_info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut monitor_info).as_bool() {
        (*info).ptMaxTrackSize.x = monitor_info.rcWork.right - monitor_info.rcWork.left;
        (*info).ptMaxTrackSize.y = monitor_info.rcWork.bottom - monitor_info.rcWork.top;
    }
}

unsafe fn apply_window_round_region(hwnd: HWND) {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_ok() {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let dpi = GetDpiForWindow(hwnd).max(96);
        apply_round_region(hwnd, width, height, dpi);
    }
}

/// 用户手动移动/缩放结束后，把窗口整体夹回当前显示器工作区，再上报最终几何。
unsafe fn finish_move_or_resize(hwnd: HWND) {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return;
    }
    let dpi = GetDpiForWindow(hwnd).max(96);
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut monitor_info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut monitor_info).as_bool() {
        let current = Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        let work = Rect {
            left: monitor_info.rcWork.left,
            top: monitor_info.rcWork.top,
            right: monitor_info.rcWork.right,
            bottom: monitor_info.rcWork.bottom,
        };
        let clamped = layout::clamp_panel_rect(current, work, dpi);
        if clamped != current {
            let width = clamped.right - clamped.left;
            let height = clamped.bottom - clamped.top;
            log::info!(
                "panel: geometry clamped live to ({},{} {}x{})",
                clamped.left,
                clamped.top,
                width,
                height
            );
            let _ = SetWindowPos(
                hwnd,
                None,
                clamped.left,
                clamped.top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    report_geometry(hwnd);
}

unsafe fn report_geometry(hwnd: HWND) {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_ok() {
        emit(ChildToShell::Geometry {
            rect: Rect {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            },
            dpi: GetDpiForWindow(hwnd).max(96),
        });
    }
}
