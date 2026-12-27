//! 全系统划词控制器：低层鼠标/键盘钩子、选区捕获与释放、工具条/结果卡状态机、复制与进面板。
use std::fmt;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    GlobalFree, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, GetClassNameW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer,
    SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, KBDLLHOOKSTRUCT, MSG,
    MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

use crate::core::layout::{scale, Rect};
use crate::core::selection::{
    build_user_prompt, result_rect, toolbar_rect, ContextMode, ContextSnippet, SelectionAction,
    SelectionRequest, ToolbarButton, TranslationTarget,
};
use crate::core::selection_cards::{
    ask_handoff, display_answer, parse_translation, TranslationCard,
};
use crate::events::{push_event, push_event_wake, Event, SelectionAskRequest};
use crate::panel_child::PANEL_WINDOW_CLASS;
use crate::tts::{
    self, SpeakError, SpeakInfo, Speaker, SpeechLanguage, SpeechMark, SpeechPart, Voice,
};
use crate::ui::selection::{
    card_height_logical, voice_menu_height, CardStatus, CardView, ResultMenu, SelectionUi,
    ToolbarMode, VoiceMenuView, VoiceRow,
};

pub(crate) mod ai;
pub(crate) mod capture;
pub(crate) mod settings;

/// 主线程 UI 定时器（工具条/结果窗可见期间的复制状态恢复与加载动画）。
pub(crate) const TIMER_SELECTION_UI: usize = 3;
/// 鼠标抬起后的去抖捕获定时器。
pub(crate) const TIMER_SELECTION_CAPTURE: usize = 4;
const UI_TICK_MS: u32 = 80;
const CAPTURE_DEBOUNCE_MS: u32 = 120;
const SELECTION_VERIFY_MS: u64 = 400;
const COPY_RESTORE: Duration = Duration::from_millis(1500);
const SPEECH_NOTICE: Duration = Duration::from_millis(2400);
const CF_UNICODETEXT: u32 = 13;

/// 一次选区快照：文本只在内存中存在，工具条关闭即释放。
#[derive(Clone)]
pub(crate) struct SelectionSnapshot {
    pub(crate) text: String,
    pub(crate) anchor: Rect,
    pub(crate) context: ContextSnippet,
}

impl fmt::Debug for SelectionSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SelectionSnapshot")
            .field("chars", &self.text.chars().count())
            .field("context_before", &self.context.before.chars().count())
            .field("context_after", &self.context.after.chars().count())
            .field("anchor", &self.anchor)
            .finish()
    }
}

pub(crate) enum CaptureOutcome {
    Captured(SelectionSnapshot),
    TooLong { chars: usize, anchor: Rect },
    Empty,
    Failed(String),
}

impl fmt::Debug for CaptureOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaptureOutcome::Captured(snapshot) => f
                .debug_struct("Captured")
                .field("chars", &snapshot.text.chars().count())
                .field("anchor", &snapshot.anchor)
                .finish(),
            CaptureOutcome::TooLong { chars, anchor } => f
                .debug_struct("TooLong")
                .field("chars", chars)
                .field("anchor", anchor)
                .finish(),
            CaptureOutcome::Empty => f.write_str("Empty"),
            CaptureOutcome::Failed(message) => f.debug_tuple("Failed").field(message).finish(),
        }
    }
}

pub(crate) enum SelectionAiOutcome {
    Done,
    Unconfigured,
    Failed(String),
}

impl fmt::Debug for SelectionAiOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectionAiOutcome::Done => f.write_str("Done"),
            SelectionAiOutcome::Unconfigured => f.write_str("Unconfigured"),
            SelectionAiOutcome::Failed(message) => f.debug_tuple("Failed").field(message).finish(),
        }
    }
}

pub(crate) enum SelectionWorkerEvent {
    Captured {
        seq: u64,
        outcome: CaptureOutcome,
    },
    AiDelta {
        seq: u64,
        delta: String,
    },
    AiFinished {
        seq: u64,
        outcome: SelectionAiOutcome,
    },
    SelectionCheck {
        seq: u64,
        present: Option<bool>,
    },
}

impl fmt::Debug for SelectionWorkerEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectionWorkerEvent::Captured { seq, outcome } => f
                .debug_struct("Captured")
                .field("seq", seq)
                .field("outcome", outcome)
                .finish(),
            SelectionWorkerEvent::AiDelta { seq, delta } => f
                .debug_struct("AiDelta")
                .field("seq", seq)
                .field("chars", &delta.chars().count())
                .finish(),
            SelectionWorkerEvent::AiFinished { seq, outcome } => f
                .debug_struct("AiFinished")
                .field("seq", seq)
                .field("outcome", outcome)
                .finish(),
            SelectionWorkerEvent::SelectionCheck { seq, present } => f
                .debug_struct("SelectionCheck")
                .field("seq", seq)
                .field("present", present)
                .finish(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SelectionMouseEvent {
    pub(crate) kind: SelectionMouseKind,
    pub(crate) x: i32,
    pub(crate) y: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum SelectionMouseKind {
    LeftDown,
    LeftUp,
    OtherDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionResultClick {
    Close,
    TogglePin,
    Retry,
    OpenConfig,
    Copy,
    Stop,
    ToggleContextMenu,
    ToggleLanguageMenu,
    CloseMenu,
    SetContext(ContextMode),
    SetTarget(TranslationTarget),
    Speak(SpeechMark),
    OpenVoiceMenu,
    PickVoice(Option<usize>),
    CloseVoiceMenu,
}

pub(crate) fn timer_ui() -> usize {
    TIMER_SELECTION_UI
}

pub(crate) fn timer_capture() -> usize {
    TIMER_SELECTION_CAPTURE
}

/// 低层钩子回调运行在独立的钩子线程；回调只入队事件，并唤醒这个主线程。
static HOOK_WAKE_THREAD: AtomicU32 = AtomicU32::new(0);

/// 安装 WH_MOUSE_LL / WH_KEYBOARD_LL 的专用线程（自带消息循环）。
/// 放到独立线程后，钩子回调不会再被主线程的绘制阻塞，整机鼠标/键盘不会卡。
struct HookThread {
    thread_id: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

impl HookThread {
    fn spawn(hinstance: HINSTANCE) -> Result<Self, String> {
        let (tx, rx) = std::sync::mpsc::channel::<Result<u32, String>>();
        let raw_instance = hinstance.0 as usize;
        let handle = std::thread::Builder::new()
            .name("fl-hooks".to_string())
            .spawn(move || unsafe {
                let hinstance = HINSTANCE(raw_instance as *mut core::ffi::c_void);
                let mouse =
                    match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), Some(hinstance), 0)
                    {
                        Ok(hook) => hook,
                        Err(err) => {
                            let _ = tx.send(Err(err.message().to_string()));
                            return;
                        }
                    };
                let keyboard = match SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(keyboard_hook_proc),
                    Some(hinstance),
                    0,
                ) {
                    Ok(hook) => hook,
                    Err(err) => {
                        let _ = UnhookWindowsHookEx(mouse);
                        let _ = tx.send(Err(err.message().to_string()));
                        return;
                    }
                };
                let thread_id = GetCurrentThreadId();
                // 先建立线程消息队列，主线程才会拿到有效的线程 ID 用于投递 WM_QUIT。
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                if tx.send(Ok(thread_id)).is_err() {
                    let _ = UnhookWindowsHookEx(mouse);
                    let _ = UnhookWindowsHookEx(keyboard);
                    return;
                }
                loop {
                    let result = GetMessageW(&mut msg, None, 0, 0);
                    if result.0 <= 0 {
                        break;
                    }
                }
                let _ = UnhookWindowsHookEx(mouse);
                let _ = UnhookWindowsHookEx(keyboard);
            })
            .map_err(|err| err.to_string())?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                join: Some(handle),
            }),
            Ok(Err(message)) => {
                let _ = handle.join();
                Err(message)
            }
            Err(_) => {
                let _ = handle.join();
                Err("钩子线程未就绪".to_string())
            }
        }
    }

    fn stop(&mut self) {
        if let Some(handle) = self.join.take() {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            let _ = handle.join();
        }
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let kind = match wparam.0 as u32 {
            WM_LBUTTONDOWN => Some(SelectionMouseKind::LeftDown),
            WM_LBUTTONUP => Some(SelectionMouseKind::LeftUp),
            WM_RBUTTONDOWN | WM_MBUTTONDOWN => Some(SelectionMouseKind::OtherDown),
            _ => None,
        };
        if let Some(kind) = kind {
            // 回调在钩子线程执行：只入队并唤醒主线程，回调本身立即返回。
            push_event_wake(
                Event::SelectionMouse(SelectionMouseEvent {
                    kind,
                    x: info.pt.x,
                    y: info.pt.y,
                }),
                HOOK_WAKE_THREAD.load(Ordering::Relaxed),
            );
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// 只按根窗口判断：壳进程自己的窗口用 PID 识别；面板子进程的顶层窗口用固定的
/// `PANEL_WINDOW_CLASS` 识别（点击落到的通常是 msedgewebview2 子窗口，需先取 root）。
/// 抽成纯函数便于单测。
fn is_own_root_window(pid: u32, class_name: &str, own_pid: u32) -> bool {
    pid == own_pid || class_name == PANEL_WINDOW_CLASS
}

/// 点击是否落在 FloatLite 自己的窗口内（壳的窗口或面板子进程的 `FloatLitePanel`）。
/// 自身窗口里的点击不能触发外部划词捕获：WebView2 的焦点 Document 覆盖整个面板，
/// 其 TextPattern 可能残留选区，曾导致点历史入口/历史对话就自动弹出工具条（017）。
fn point_in_own_window(point: POINT) -> bool {
    unsafe {
        let leaf = WindowFromPoint(point);
        if leaf.0.is_null() {
            return false;
        }
        let root = GetAncestor(leaf, GA_ROOT);
        let root = if root.0.is_null() { leaf } else { root };
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(root, Some(&mut pid));
        let mut class = [0u16; 64];
        let len = GetClassNameW(root, &mut class);
        let class_name = if len > 0 {
            String::from_utf16_lossy(&class[..len as usize])
        } else {
            String::new()
        };
        is_own_root_window(pid, &class_name, GetCurrentProcessId())
    }
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let key_down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if key_down && info.vkCode == VK_ESCAPE.0 as u32 {
            // 只把“Esc 按下”这个事实入队；其它按键一概不处理、不记录。
            push_event_wake(
                Event::SelectionEscape,
                HOOK_WAKE_THREAD.load(Ordering::Relaxed),
            );
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

struct ActiveSelection {
    anchor: Rect,
    work: Rect,
    dpi: u32,
    toolbar: Rect,
    text: Option<String>,
    context: ContextSnippet,
    context_mode: ContextMode,
    target: TranslationTarget,
    mode: Mode,
    result_text: String,
    pinned: bool,
    toolbar_hidden: bool,
    menu: Option<ResultMenu>,
    ask_error: Option<String>,
    action_started: Option<Instant>,
    result_copy_until: Option<Instant>,
}

enum Mode {
    Normal,
    TooLong,
    Busy {
        action: SelectionAction,
    },
    Answer {
        action: SelectionAction,
        streaming: bool,
    },
    Error {
        action: SelectionAction,
        message: String,
    },
    Unconfigured {
        action: SelectionAction,
    },
    CopyError {
        message: String,
    },
}

impl Mode {
    fn action(&self) -> Option<SelectionAction> {
        match self {
            Mode::Busy { action }
            | Mode::Answer { action, .. }
            | Mode::Error { action, .. }
            | Mode::Unconfigured { action } => Some(*action),
            _ => None,
        }
    }
}

impl ActiveSelection {
    fn has_card(&self) -> bool {
        !matches!(self.mode, Mode::Normal | Mode::TooLong)
    }

    fn toggle_pin(&mut self) {
        if self.has_card() {
            self.pinned = !self.pinned;
        }
    }

    /// 外部按下：未固定的卡结束整组；固定的卡只收起工具条，保留结果卡。
    fn outside_click(&mut self) -> bool {
        if self.pinned && self.has_card() {
            self.toolbar_hidden = true;
            true
        } else {
            false
        }
    }

    /// 选区消失或切换窗口：有结果卡时收起工具条并保留卡；只有工具条时结束本次划词。
    fn selection_lost(&mut self) -> bool {
        if self.has_card() {
            self.toolbar_hidden = true;
            true
        } else {
            false
        }
    }

    fn effective_context(&self) -> ContextSnippet {
        if self.context_mode == ContextMode::Smart && self.context.is_applied() {
            self.context.clone()
        } else {
            ContextSnippet::default()
        }
    }

    fn card(&self, speaking: Option<SpeechMark>, notice: Option<String>) -> Option<CardView> {
        match &self.mode {
            Mode::Normal | Mode::TooLong => None,
            Mode::Busy { action } => {
                Some(self.view(CardStatus::Loading, *action, speaking, notice))
            }
            Mode::Answer { action, streaming } => Some(self.view(
                CardStatus::Answer {
                    text: self.result_text.clone(),
                    streaming: *streaming,
                },
                *action,
                speaking,
                notice,
            )),
            Mode::Error { action, message } => Some(self.view(
                CardStatus::Error {
                    message: message.clone(),
                },
                *action,
                speaking,
                notice,
            )),
            Mode::Unconfigured { action } => {
                Some(self.view(CardStatus::Unconfigured, *action, speaking, notice))
            }
            Mode::CopyError { message } => Some(self.view(
                CardStatus::CopyError {
                    message: message.clone(),
                },
                SelectionAction::AiSearch,
                speaking,
                notice,
            )),
        }
    }

    fn view(
        &self,
        status: CardStatus,
        action: SelectionAction,
        speaking: Option<SpeechMark>,
        notice: Option<String>,
    ) -> CardView {
        CardView {
            action,
            context_mode: self.context_mode,
            context_applied: self.context_mode == ContextMode::Smart && self.context.is_applied(),
            target: self.target,
            status,
            menu: self.menu,
            elapsed_ms: self
                .action_started
                .map(|started| started.elapsed().as_millis() as u64)
                .unwrap_or(0),
            ask_error: self.ask_error.clone(),
            copied: self.result_copy_until.is_some(),
            source: self
                .text
                .as_deref()
                .map(|text| text.chars().take(160).collect())
                .unwrap_or_default(),
            speaking,
            notice,
            pinned: self.pinned,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpeechTarget {
    Selection,
    Result,
    Part(SpeechPart),
}

impl SpeechTarget {
    fn mark(self) -> Option<SpeechMark> {
        match self {
            SpeechTarget::Selection => None,
            SpeechTarget::Result => Some(SpeechMark::Result),
            SpeechTarget::Part(part) => Some(SpeechMark::Part(part)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoiceMenuAnchor {
    Toolbar,
    Result,
}

pub(crate) struct SelectionController {
    settings_path: std::path::PathBuf,
    hinstance: HINSTANCE,
    ctrl_hwnd: HWND,
    main_thread: u32,
    enabled: bool,
    context_mode: ContextMode,
    voice_id: Option<String>,
    hooks: Option<HookThread>,
    ui: Option<SelectionUi>,
    active: Option<ActiveSelection>,
    speaker: Speaker,
    speech: Option<SpeechTarget>,
    voice_menu: Option<VoiceMenuAnchor>,
    voices: Vec<Voice>,
    notice: Option<(String, Instant)>,
    pending_point: Option<POINT>,
    capture_seq: u64,
    context_refresh_seq: u64,
    ai_seq: u64,
    cancel: Option<Arc<AtomicBool>>,
    flow_click: Option<Instant>,
    capture_ms: Option<u64>,
    copy_until: Option<Instant>,
    pointer_down_in_ui: bool,
    /// LeftDown 发生在 FloatLite 自身窗口（面板/壳）内；本次 LeftUp 不触发外部划词捕获。
    pointer_down_in_own: bool,
    ui_timer: bool,
    result_dirty: bool,
    target_window: Option<HWND>,
    last_verify: Option<Instant>,
    verify_inflight: bool,
}

impl SelectionController {
    pub(crate) fn new(hinstance: HINSTANCE, ctrl_hwnd: HWND, main_thread: u32) -> Self {
        let settings_path = settings::default_path();
        let ui = match SelectionUi::create(hinstance) {
            Ok(ui) => Some(ui),
            Err(err) => {
                log::warn!("selection: 创建工具条窗口失败：{err}");
                None
            }
        };
        let mut controller = Self {
            settings_path,
            hinstance,
            ctrl_hwnd,
            main_thread,
            enabled: false,
            context_mode: ContextMode::Smart,
            voice_id: None,
            hooks: None,
            ui,
            active: None,
            speaker: Speaker::new(),
            speech: None,
            voice_menu: None,
            voices: Vec::new(),
            notice: None,
            pending_point: None,
            capture_seq: 0,
            context_refresh_seq: 0,
            ai_seq: 0,
            cancel: None,
            flow_click: None,
            capture_ms: None,
            copy_until: None,
            pointer_down_in_ui: false,
            pointer_down_in_own: false,
            ui_timer: false,
            result_dirty: false,
            target_window: None,
            last_verify: None,
            verify_inflight: false,
        };
        let saved = settings::load(&controller.settings_path);
        controller.context_mode = saved.context_mode;
        controller.voice_id = saved.voice_id;
        if saved.enabled {
            controller.set_enabled(true);
        }
        controller
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if enabled == self.enabled {
            return;
        }
        if enabled {
            if self.ui.is_none() {
                log::warn!("selection: 工具条窗口不可用，无法开启划词助手");
                return;
            }
            match self.install_hooks() {
                Ok(hooks) => {
                    self.hooks = Some(hooks);
                    self.enabled = true;
                    log::info!("selection: enabled");
                }
                Err(err) => {
                    log::warn!("selection: 安装全局钩子失败：{err}");
                    return;
                }
            }
        } else {
            self.enabled = false;
            self.dismiss();
            if let Some(mut hooks) = self.hooks.take() {
                hooks.stop();
            }
            log::info!("selection: disabled");
        }
        self.save_settings();
    }

    fn save_settings(&self) {
        let settings = settings::SelectionSettings {
            enabled: self.enabled,
            context_mode: self.context_mode,
            voice_id: self.voice_id.clone(),
        };
        if let Err(err) = settings::save(&self.settings_path, &settings) {
            log::warn!("selection: 保存设置失败：{err}");
        }
    }

    fn set_context_mode(&mut self, mode: ContextMode) {
        if self.context_mode != mode {
            self.context_mode = mode;
            self.save_settings();
        }
        if let Some(active) = self.active.as_mut() {
            active.context_mode = mode;
            active.menu = None;
            active.ask_error = None;
        }
    }

    pub(crate) fn shutdown(&mut self) {
        self.dismiss();
        self.enabled = false;
        if let Some(mut hooks) = self.hooks.take() {
            hooks.stop();
        }
        if let Some(ui) = self.ui.as_mut() {
            ui.shutdown();
        }
    }

    pub(crate) fn handle_mouse(&mut self, mouse: SelectionMouseEvent) {
        if !self.enabled {
            return;
        }
        let point = POINT {
            x: mouse.x,
            y: mouse.y,
        };
        let in_ui = self.ui.as_ref().is_some_and(|ui| ui.contains_point(point));
        let in_own = !in_ui && point_in_own_window(point);
        match mouse.kind {
            SelectionMouseKind::LeftDown => {
                self.cancel_pending_capture();
                self.pointer_down_in_ui = in_ui;
                self.pointer_down_in_own = in_own;
                if !in_ui {
                    self.outside_press();
                }
            }
            SelectionMouseKind::OtherDown => {
                self.pointer_down_in_ui = false;
                self.pointer_down_in_own = false;
                if !in_ui {
                    self.outside_press();
                }
            }
            SelectionMouseKind::LeftUp => {
                let started_in_own = std::mem::take(&mut self.pointer_down_in_own);
                if self.pointer_down_in_ui {
                    self.pointer_down_in_ui = false;
                    return;
                }
                if in_ui || started_in_own || in_own {
                    return;
                }
                self.flow_click = Some(Instant::now());
                self.capture_ms = None;
                self.schedule_capture(mouse.x, mouse.y);
            }
        }
    }

    fn outside_press(&mut self) {
        let keep = self.active.as_mut().map(|active| active.outside_click());
        match keep {
            Some(true) => self.render(),
            Some(false) => self.dismiss(),
            None => {}
        }
    }

    /// 前台窗口切换时收起工具条；同一窗口前台时定期核对 UIA 选区是否仍在。
    fn check_selection_alive(&mut self) {
        let Some(active) = self.active.as_ref() else {
            return;
        };
        if active.toolbar_hidden {
            return;
        }
        let target = self.target_window;
        let foreground = unsafe { GetForegroundWindow() };
        let own_ui = self
            .ui
            .as_ref()
            .is_some_and(|ui| ui.owns_window(foreground));
        if own_ui {
            return;
        }
        if target.is_some() && target != Some(foreground) {
            self.on_selection_lost();
            return;
        }
        if self.verify_inflight {
            return;
        }
        let now = Instant::now();
        if self.last_verify.is_some_and(|last| {
            now.duration_since(last) < Duration::from_millis(SELECTION_VERIFY_MS)
        }) {
            return;
        }
        let Some(text) = self.active.as_ref().and_then(|active| active.text.clone()) else {
            return;
        };
        self.last_verify = Some(now);
        self.verify_inflight = true;
        capture::spawn_selection_check(self.capture_seq, text, self.main_thread);
    }

    fn on_selection_lost(&mut self) {
        let keep = if let Some(active) = self.active.as_mut() {
            if active.toolbar_hidden {
                return;
            }
            active.selection_lost()
        } else {
            return;
        };
        if keep {
            self.render();
        } else {
            self.dismiss();
        }
    }

    fn on_selection_check(&mut self, seq: u64, present: Option<bool>) {
        if !self.enabled || seq != self.capture_seq {
            return;
        }
        self.verify_inflight = false;
        if present != Some(false) {
            return;
        }
        self.on_selection_lost();
    }

    pub(crate) fn handle_capture_now(&mut self) {
        if !self.enabled {
            return;
        }
        let Some(point) = self.pending_point.take() else {
            return;
        };
        let seq = self.capture_seq;
        capture::spawn_capture(seq, point, self.context_mode, self.main_thread);
    }

    pub(crate) fn handle_worker(&mut self, event: SelectionWorkerEvent) {
        match event {
            SelectionWorkerEvent::Captured { seq, outcome } => self.on_captured(seq, outcome),
            SelectionWorkerEvent::AiDelta { seq, delta } => self.on_delta(seq, &delta),
            SelectionWorkerEvent::AiFinished { seq, outcome } => self.on_finished(seq, outcome),
            SelectionWorkerEvent::SelectionCheck { seq, present } => {
                self.on_selection_check(seq, present)
            }
        }
    }

    pub(crate) fn handle_toolbar_click(&mut self, button: ToolbarButton) {
        if !self.enabled || self.active.is_none() {
            return;
        }
        self.voice_menu = None;
        if let Some(action) = button.action() {
            self.start_action(action);
        } else if matches!(button, ToolbarButton::Copy) {
            self.copy_selection();
        } else if matches!(button, ToolbarButton::Speak) {
            if self.speech == Some(SpeechTarget::Selection) {
                self.stop_speaking();
                self.render();
            } else {
                self.start_speaking(SpeechTarget::Selection);
            }
        }
    }

    pub(crate) fn handle_toolbar_voice_menu(&mut self) {
        if !self.enabled || self.active.is_none() {
            return;
        }
        if self.voice_menu == Some(VoiceMenuAnchor::Toolbar) {
            self.voice_menu = None;
            self.render();
        } else {
            self.open_voice_menu(VoiceMenuAnchor::Toolbar);
        }
    }

    pub(crate) fn handle_ask_submit(&mut self, ai_busy: bool) -> Option<SelectionAskRequest> {
        if !self.enabled {
            return None;
        }
        let active = self.active.as_ref()?;
        let action = match &active.mode {
            Mode::Answer {
                action,
                streaming: false,
            } => *action,
            _ => return None,
        };
        let selection = active.text.clone()?;
        if active.result_text.trim().is_empty() {
            self.set_ask_error(Some("暂无可沿用的回答".to_string()));
            return None;
        }
        let question = self
            .ui
            .as_ref()
            .and_then(|ui| ui.composer_text())
            .unwrap_or_default();
        let request = SelectionRequest {
            action,
            selection,
            context: active.effective_context(),
            target: active.target,
        };
        let prompt = match build_user_prompt(&request) {
            Ok(prompt) => prompt,
            Err(message) => {
                self.set_ask_error(Some(message));
                return None;
            }
        };
        let answer = display_answer(action, &active.result_text);
        let handoff = match ask_handoff(&prompt, &answer, &question) {
            Ok(handoff) => handoff,
            Err(message) => {
                self.set_ask_error(Some(message));
                return None;
            }
        };
        if ai_busy {
            self.set_ask_error(Some("正在生成中，请先停止当前回复".to_string()));
            return None;
        }
        let request = SelectionAskRequest {
            prompt: handoff.prompt,
            answer: handoff.answer,
            question: handoff.question,
        };
        self.set_ask_error(None);
        self.dismiss();
        Some(request)
    }

    fn set_ask_error(&mut self, message: Option<String>) {
        if let Some(active) = self.active.as_mut() {
            active.ask_error = message;
        }
        if self.active.is_some() {
            self.render();
        }
    }

    pub(crate) fn handle_result_click(&mut self, click: SelectionResultClick) {
        if !self.enabled {
            return;
        }
        if !matches!(
            click,
            SelectionResultClick::OpenVoiceMenu
                | SelectionResultClick::PickVoice(_)
                | SelectionResultClick::CloseVoiceMenu
        ) {
            self.voice_menu = None;
        }
        match click {
            SelectionResultClick::Close => self.dismiss(),
            SelectionResultClick::TogglePin => {
                if let Some(active) = self.active.as_mut() {
                    active.toggle_pin();
                }
                self.render();
            }
            SelectionResultClick::Retry => {
                if let Some(action) = self.active.as_ref().and_then(|active| {
                    if matches!(active.mode, Mode::Error { .. } | Mode::Answer { .. }) {
                        active.mode.action()
                    } else {
                        None
                    }
                }) {
                    self.start_action(action);
                }
            }
            SelectionResultClick::OpenConfig => {
                self.dismiss();
                push_event(Event::OpenConfig);
            }
            SelectionResultClick::Copy => self.copy_result(),
            SelectionResultClick::Stop => self.stop_result(),
            SelectionResultClick::ToggleContextMenu => {
                if let Some(active) = self.active.as_mut() {
                    active.menu = if active.menu == Some(ResultMenu::Context) {
                        None
                    } else {
                        Some(ResultMenu::Context)
                    };
                }
                self.render();
            }
            SelectionResultClick::ToggleLanguageMenu => {
                if let Some(active) = self.active.as_mut() {
                    if active.mode.action() == Some(SelectionAction::Translate) {
                        active.menu = if active.menu == Some(ResultMenu::Language) {
                            None
                        } else {
                            Some(ResultMenu::Language)
                        };
                    }
                }
                self.render();
            }
            SelectionResultClick::CloseMenu => {
                if let Some(active) = self.active.as_mut() {
                    active.menu = None;
                }
                self.render();
            }
            SelectionResultClick::SetContext(mode) => {
                self.set_context_mode(mode);
                let refresh = mode == ContextMode::Smart
                    && self
                        .active
                        .as_ref()
                        .is_some_and(|active| !active.context.is_applied());
                if refresh {
                    let seq = self.capture_seq.wrapping_add(1);
                    self.capture_seq = seq;
                    self.context_refresh_seq = seq;
                    self.verify_inflight = false;
                    if let Some(active) = self.active.as_mut() {
                        if let Some(action) = active.mode.action() {
                            active.mode = Mode::Busy { action };
                            active.result_text.clear();
                            active.menu = None;
                            active.ask_error = None;
                        }
                        let point = POINT {
                            x: (active.anchor.left + active.anchor.right) / 2,
                            y: (active.anchor.top + active.anchor.bottom) / 2,
                        };
                        capture::spawn_capture(seq, point, ContextMode::Smart, self.main_thread);
                    }
                    self.render();
                } else if let Some(action) =
                    self.active.as_ref().and_then(|active| active.mode.action())
                {
                    self.start_action(action);
                } else {
                    self.render();
                }
            }
            SelectionResultClick::SetTarget(target) => {
                if let Some(active) = self.active.as_mut() {
                    active.target = target;
                    active.menu = None;
                    active.ask_error = None;
                }
                self.start_action(SelectionAction::Translate);
            }
            SelectionResultClick::Speak(mark) => {
                let target = match mark {
                    SpeechMark::Result => SpeechTarget::Result,
                    SpeechMark::Part(part) => SpeechTarget::Part(part),
                };
                if self.speech == Some(target) {
                    self.stop_speaking();
                    self.render();
                } else {
                    self.start_speaking(target);
                }
            }
            SelectionResultClick::OpenVoiceMenu => {
                if self.voice_menu == Some(VoiceMenuAnchor::Result) {
                    self.voice_menu = None;
                    self.render();
                } else {
                    self.open_voice_menu(VoiceMenuAnchor::Result);
                }
            }
            SelectionResultClick::PickVoice(index) => self.pick_voice(index),
            SelectionResultClick::CloseVoiceMenu => {
                self.voice_menu = None;
                self.render();
            }
        }
    }

    pub(crate) fn handle_tick(&mut self) {
        if !self.enabled || self.active.is_none() {
            self.stop_ui_timer();
            return;
        }
        self.check_selection_alive();
        let mut restore_copy = false;
        if self.copy_until.is_some_and(|until| Instant::now() >= until) {
            self.copy_until = None;
            restore_copy = true;
        }
        if let Some(active) = self.active.as_mut() {
            if active
                .result_copy_until
                .is_some_and(|until| Instant::now() >= until)
            {
                active.result_copy_until = None;
                restore_copy = true;
            }
        }
        let loading = self
            .active
            .as_ref()
            .is_some_and(|active| matches!(active.mode, Mode::Busy { .. }));
        let toolbar_busy = self.ui.as_mut().is_some_and(SelectionUi::tick);
        let dirty = self.result_dirty;
        if restore_copy || loading || dirty {
            self.render();
        }
        let mut speech_changed = false;
        if self.speaker.poll() {
            self.speech = None;
            speech_changed = true;
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            self.notice = None;
            speech_changed = true;
        }
        if speech_changed {
            self.render();
        }
        if toolbar_busy {
            if let Some(ui) = self.ui.as_mut() {
                ui.repaint_toolbar_now();
            }
        }
    }

    pub(crate) fn handle_escape(&mut self) {
        if self.enabled && self.active.is_some() {
            self.dismiss();
        }
    }

    fn install_hooks(&self) -> Result<HookThread, String> {
        HOOK_WAKE_THREAD.store(self.main_thread, Ordering::Relaxed);
        HookThread::spawn(self.hinstance)
    }

    fn cancel_pending_capture(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.ctrl_hwnd), TIMER_SELECTION_CAPTURE);
        }
        self.pending_point = None;
        self.capture_seq = self.capture_seq.wrapping_add(1);
        self.verify_inflight = false;
    }

    fn schedule_capture(&mut self, x: i32, y: i32) {
        if self.ui.is_none() {
            return;
        }
        self.capture_seq = self.capture_seq.wrapping_add(1);
        self.pending_point = Some(POINT { x, y });
        unsafe {
            let _ = SetTimer(
                Some(self.ctrl_hwnd),
                TIMER_SELECTION_CAPTURE,
                CAPTURE_DEBOUNCE_MS,
                None,
            );
        }
    }

    fn on_captured(&mut self, seq: u64, outcome: CaptureOutcome) {
        if !self.enabled || seq != self.capture_seq {
            return;
        }
        if self.context_refresh_seq == seq {
            self.context_refresh_seq = 0;
            let Some(active) = self.active.as_mut() else {
                return;
            };
            if let CaptureOutcome::Captured(snapshot) = outcome {
                if active.text.as_deref() == Some(snapshot.text.as_str()) {
                    active.context = snapshot.context;
                }
            }
            if let Some(action) = active.mode.action() {
                self.start_action(action);
            } else {
                self.render();
            }
            return;
        }
        match outcome {
            CaptureOutcome::Captured(snapshot) => {
                self.capture_ms = self
                    .flow_click
                    .map(|clicked| clicked.elapsed().as_millis() as u64);
                self.begin_selection(
                    Some(snapshot.text),
                    snapshot.anchor,
                    snapshot.context,
                    Mode::Normal,
                );
            }
            CaptureOutcome::TooLong { anchor, .. } => {
                self.begin_selection(None, anchor, ContextSnippet::default(), Mode::TooLong);
            }
            CaptureOutcome::Empty => {
                self.flow_click = None;
                log::debug!("selection: 未读取到选区文本");
            }
            CaptureOutcome::Failed(message) => {
                self.flow_click = None;
                log::warn!("selection: 读取选区失败：{message}");
            }
        }
    }

    fn begin_selection(
        &mut self,
        text: Option<String>,
        anchor: Rect,
        context: ContextSnippet,
        mode: Mode,
    ) {
        self.cancel_ai();
        self.cancel_pending_capture();
        self.stop_speaking();
        self.voice_menu = None;
        self.notice = None;
        self.copy_until = None;
        let target = TranslationTarget::default_for(text.as_deref().unwrap_or(""));
        let (work, dpi) = monitor_metrics(anchor);
        let toolbar = toolbar_rect(anchor, work, dpi);
        let target_window = unsafe { GetForegroundWindow() };
        self.active = Some(ActiveSelection {
            anchor,
            work,
            dpi,
            toolbar,
            text,
            context,
            context_mode: self.context_mode,
            target,
            mode,
            result_text: String::new(),
            pinned: false,
            toolbar_hidden: false,
            menu: None,
            ask_error: None,
            action_started: None,
            result_copy_until: None,
        });
        self.target_window = Some(target_window);
        self.last_verify = Some(Instant::now());
        self.verify_inflight = false;
        self.result_dirty = false;
        self.ensure_ui_timer();
        self.render();
    }

    fn start_action(&mut self, action: SelectionAction) {
        self.stop_speaking();
        self.voice_menu = None;
        self.notice = None;
        let click_ms = self
            .flow_click
            .map(|clicked| clicked.elapsed().as_millis() as u64);
        let capture_ms = self.capture_ms;
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let Some(text) = active.text.clone() else {
            return;
        };
        let request = SelectionRequest {
            action,
            selection: text,
            context: active.effective_context(),
            target: active.target,
        };
        active.mode = Mode::Busy { action };
        active.result_text.clear();
        active.menu = None;
        active.ask_error = None;
        active.action_started = Some(Instant::now());
        active.result_copy_until = None;
        self.cancel_ai();
        self.copy_until = None;
        let seq = self.ai_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        self.ensure_ui_timer();
        self.render();
        ai::spawn(request, seq, cancel, click_ms, capture_ms, self.main_thread);
    }

    fn copy_result(&mut self) {
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let Some(action) = active.mode.action() else {
            return;
        };
        if active.result_text.trim().is_empty() {
            return;
        }
        let text = display_answer(action, &active.result_text);
        if text.is_empty() {
            return;
        }
        match set_clipboard_text(self.ctrl_hwnd, &text) {
            Ok(()) => {
                if let Some(active) = self.active.as_mut() {
                    active.result_copy_until = Some(Instant::now() + COPY_RESTORE);
                    active.ask_error = None;
                }
                self.ensure_ui_timer();
                self.render();
            }
            Err(message) => self.set_ask_error(Some(message)),
        }
    }

    fn stop_result(&mut self) {
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let streaming = matches!(
            active.mode,
            Mode::Busy { .. }
                | Mode::Answer {
                    streaming: true,
                    ..
                }
        );
        if !streaming {
            return;
        }
        let action = active.mode.action().unwrap_or(SelectionAction::AiSearch);
        self.cancel_ai();
        self.cancel = None;
        if let Some(active) = self.active.as_mut() {
            active.menu = None;
            if active.result_text.is_empty() {
                active.mode = Mode::Error {
                    action,
                    message: "已停止生成".to_string(),
                };
            } else {
                active.mode = Mode::Answer {
                    action,
                    streaming: false,
                };
            }
        }
        self.render();
    }

    fn stop_speaking(&mut self) {
        self.speaker.stop();
        self.speech = None;
    }

    fn set_notice(&mut self, text: &str) {
        self.notice = Some((text.to_string(), Instant::now() + SPEECH_NOTICE));
        self.ensure_ui_timer();
    }

    fn voice_view(&self) -> VoiceMenuView {
        let rows = self
            .voices
            .iter()
            .map(|voice| VoiceRow {
                name: voice.name.clone(),
                desc: format!("{} · 系统声音", voice.language_label()),
            })
            .collect();
        let selected = self
            .voice_id
            .as_ref()
            .and_then(|id| self.voices.iter().position(|voice| &voice.id == id));
        VoiceMenuView { rows, selected }
    }

    fn open_voice_menu(&mut self, anchor: VoiceMenuAnchor) {
        self.voices = tts::list_voices();
        self.voice_menu = Some(anchor);
        if let Some(active) = self.active.as_mut() {
            active.menu = None;
            active.ask_error = None;
        }
        self.render();
    }

    fn pick_voice(&mut self, index: Option<usize>) {
        let voice_id = match index {
            Some(index) => match self.voices.get(index) {
                Some(voice) => Some(voice.id.clone()),
                None => return,
            },
            None => None,
        };
        let changed = self.voice_id != voice_id;
        self.voice_id = voice_id;
        if changed {
            self.save_settings();
            self.notice = None;
        }
        self.voice_menu = None;
        match self.speech {
            Some(target) if changed => self.start_speaking(target),
            _ => self.render(),
        }
    }

    fn start_speaking(&mut self, target: SpeechTarget) {
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let Some((text, forced)) = speech_text(active, target) else {
            return;
        };
        let result = self
            .speaker
            .speak_with(text.trim(), self.voice_id.as_deref(), forced);
        if result.is_ok() {
            self.speech = Some(target);
        } else {
            self.speech = None;
        }
        if let Some(text) = speech_result_notice(&result) {
            self.set_notice(text);
        } else {
            self.notice = None;
        }
        self.ensure_ui_timer();
        self.render();
    }

    fn copy_selection(&mut self) {
        let Some(text) = self.active.as_ref().and_then(|active| active.text.clone()) else {
            return;
        };
        match set_clipboard_text(self.ctrl_hwnd, &text) {
            Ok(()) => {
                self.copy_until = Some(Instant::now() + COPY_RESTORE);
                self.ensure_ui_timer();
                self.render();
            }
            Err(message) => {
                self.cancel_ai();
                if let Some(active) = self.active.as_mut() {
                    active.result_text.clear();
                    active.menu = None;
                    active.ask_error = None;
                    active.mode = Mode::CopyError { message };
                }
                self.copy_until = None;
                self.render();
            }
        }
    }

    fn on_delta(&mut self, seq: u64, delta: &str) {
        if seq != self.ai_seq {
            return;
        }
        let Some(active) = self.active.as_mut() else {
            return;
        };
        if let Mode::Busy { action } = &active.mode {
            let action = *action;
            active.mode = Mode::Answer {
                action,
                streaming: true,
            };
            active.ask_error = None;
        }
        if let Mode::Answer { streaming, .. } = &active.mode {
            if *streaming {
                active.result_text.push_str(delta);
            } else {
                return;
            }
        } else {
            return;
        }
        // 流式 delta 只打脏标记，由 80ms UI 定时器合帧重绘，避免每个 token 全量排版绘制。
        self.result_dirty = true;
        self.ensure_ui_timer();
    }

    fn on_finished(&mut self, seq: u64, outcome: SelectionAiOutcome) {
        if seq != self.ai_seq {
            return;
        }
        self.cancel = None;
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let action = active.mode.action().unwrap_or(SelectionAction::AiSearch);
        active.menu = None;
        active.ask_error = None;
        active.action_started = None;
        match outcome {
            SelectionAiOutcome::Done => {
                if active.result_text.is_empty() {
                    active.mode = Mode::Error {
                        action,
                        message: "服务返回了空响应".to_string(),
                    };
                } else {
                    active.mode = Mode::Answer {
                        action,
                        streaming: false,
                    };
                }
            }
            SelectionAiOutcome::Unconfigured => {
                active.mode = Mode::Unconfigured { action };
            }
            SelectionAiOutcome::Failed(message) => {
                active.mode = Mode::Error { action, message };
            }
        }
        self.render();
    }

    fn cancel_ai(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.ai_seq = self.ai_seq.wrapping_add(1);
    }

    pub(crate) fn dismiss(&mut self) {
        self.cancel_ai();
        self.cancel_pending_capture();
        self.stop_speaking();
        self.stop_ui_timer();
        self.voice_menu = None;
        self.notice = None;
        self.copy_until = None;
        self.flow_click = None;
        self.capture_ms = None;
        self.context_refresh_seq = 0;
        self.result_dirty = false;
        self.active = None;
        self.target_window = None;
        self.last_verify = None;
        self.verify_inflight = false;
        if let Some(ui) = self.ui.as_mut() {
            ui.hide_all();
        }
    }

    fn ensure_ui_timer(&mut self) {
        if self.ui_timer {
            return;
        }
        unsafe {
            let _ = SetTimer(Some(self.ctrl_hwnd), TIMER_SELECTION_UI, UI_TICK_MS, None);
        }
        self.ui_timer = true;
    }

    fn stop_ui_timer(&mut self) {
        if !self.ui_timer {
            return;
        }
        unsafe {
            let _ = KillTimer(Some(self.ctrl_hwnd), TIMER_SELECTION_UI);
        }
        self.ui_timer = false;
    }

    fn render(&mut self) {
        self.result_dirty = false;
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            self.notice = None;
        }
        let Some(active) = self.active.as_ref() else {
            if let Some(ui) = self.ui.as_mut() {
                ui.hide_all();
            }
            return;
        };
        let toolbar_mode = if self.copy_until.is_some() && active.text.is_some() {
            ToolbarMode::CopyDone
        } else {
            match &active.mode {
                Mode::TooLong => ToolbarMode::TooLong,
                Mode::Busy { action } => ToolbarMode::Busy(*action),
                _ => ToolbarMode::Normal,
            }
        };
        let notice = self.notice.as_ref().map(|(text, _)| text.clone());
        let card = active.card(self.speech.and_then(SpeechTarget::mark), notice.clone());
        let result_position = card.as_ref().map(|card| {
            result_rect(
                active.anchor,
                active.toolbar,
                active.work,
                active.dpi,
                card_height_logical(card, active.dpi),
            )
        });
        let toolbar_rect = active.toolbar;
        let dpi = active.dpi;
        let work = active.work;
        let voice_menu = self.voice_menu.filter(|anchor| {
            (*anchor == VoiceMenuAnchor::Toolbar && !active.toolbar_hidden)
                || (*anchor == VoiceMenuAnchor::Result && card.is_some())
        });
        let voice_view = self.voice_view();
        let voice_position = voice_menu.map(|anchor| {
            voice_menu_rect(
                anchor,
                toolbar_rect,
                result_position,
                work,
                dpi,
                self.voices.len(),
            )
        });
        let toolbar_speaking = self.speech == Some(SpeechTarget::Selection);
        let toolbar_notice = if card.is_some() { None } else { notice };
        let Some(ui) = self.ui.as_mut() else {
            return;
        };
        if active.toolbar_hidden {
            ui.hide_toolbar();
        } else {
            ui.show_toolbar(
                toolbar_rect,
                dpi,
                toolbar_mode,
                toolbar_speaking,
                toolbar_notice,
            );
        }
        match (result_position, card) {
            (Some(rect), Some(card)) => ui.show_result(rect, dpi, card),
            _ => ui.hide_result(),
        }
        match (voice_position, voice_menu) {
            (Some(rect), Some(_)) => ui.show_voice_menu(rect, dpi, voice_view),
            _ => ui.hide_voice_menu(),
        }
    }
}

impl Drop for SelectionController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn voice_menu_rect(
    anchor: VoiceMenuAnchor,
    toolbar: Rect,
    card: Option<Rect>,
    work: Rect,
    dpi: u32,
    rows: usize,
) -> Rect {
    let width = scale(dpi, crate::ui::selection::VOICE_MENU_WIDTH as i32)
        .min((work.right - work.left).max(1));
    let height = scale(dpi, voice_menu_height(rows).ceil() as i32);
    let gap = scale(dpi, 8);
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    let (x, mut y) = match (anchor, card) {
        (VoiceMenuAnchor::Result, Some(card)) => (card.left, card.bottom + gap),
        _ => (toolbar.left, toolbar.bottom + gap),
    };
    if anchor == VoiceMenuAnchor::Result {
        if let Some(card) = card {
            if y + height > work.bottom {
                let above = card.top - gap - height;
                if above >= work.top {
                    y = above;
                }
            }
        }
    }
    let x = x.clamp(work.left, max_x);
    let y = y.clamp(work.top, max_y);
    Rect {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

/// 朗读目标对应的文本与（可选）强制自动选声语言；不含正文日志。
fn speech_text(
    active: &ActiveSelection,
    target: SpeechTarget,
) -> Option<(String, Option<SpeechLanguage>)> {
    match target {
        SpeechTarget::Selection => active.text.as_ref().map(|text| (text.clone(), None)),
        SpeechTarget::Result => match &active.mode {
            Mode::Answer {
                action,
                streaming: false,
            } => Some((display_answer(*action, &active.result_text), None)),
            _ => None,
        },
        SpeechTarget::Part(part) => match parse_translation(&active.result_text) {
            TranslationCard::Dictionary(card) => match part {
                SpeechPart::Headword => Some((card.headword.clone(), None)),
                SpeechPart::Phonetic => {
                    Some((card.headword.clone(), Some(SpeechLanguage::English)))
                }
                SpeechPart::Meaning => {
                    let text = card
                        .meanings
                        .iter()
                        .map(|meaning| meaning.trim())
                        .filter(|meaning| !meaning.is_empty())
                        .collect::<Vec<_>>()
                        .join("；");
                    Some((text, None))
                }
            },
            TranslationCard::Sentence(_) => None,
        },
    }
}

fn speech_result_notice(result: &Result<SpeakInfo, SpeakError>) -> Option<&'static str> {
    match result {
        Ok(info) if info.fallback => Some("所选声音不可用，已回退自动选择"),
        Ok(_) => None,
        Err(SpeakError::NoVoices) => Some("系统没有可用的朗读声音"),
        Err(SpeakError::Failed) => Some("朗读失败，请稍后重试"),
    }
}

fn monitor_metrics(anchor: Rect) -> (Rect, u32) {
    let native = RECT {
        left: anchor.left,
        top: anchor.top,
        right: anchor.right,
        bottom: anchor.bottom,
    };
    let monitor = unsafe { MonitorFromRect(&native, MONITOR_DEFAULTTONEAREST) };
    let work = unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            Rect {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            }
        } else {
            Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    };
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let dpi = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
        .ok()
        .map(|_| dpi_x.max(96))
        .unwrap_or(96);
    (work, dpi)
}

fn set_clipboard_text(owner: HWND, text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        OpenClipboard(Some(owner)).map_err(|err| format!("无法打开剪贴板（{err}）"))?;
        let result = (|| {
            EmptyClipboard().map_err(|err| format!("无法清空剪贴板（{err}）"))?;
            let handle =
                GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|err| format!("内存不足（{err}）"))?;
            let target = GlobalLock(handle);
            if target.is_null() {
                let _ = GlobalFree(Some(handle));
                return Err("无法锁定剪贴板内存".to_string());
            }
            ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, target as *mut u8, bytes);
            let _ = GlobalUnlock(handle);
            if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(handle.0))).is_err() {
                let _ = GlobalFree(Some(handle));
                return Err("无法写入剪贴板".to_string());
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_selection_text_and_delta() {
        let snapshot = SelectionSnapshot {
            text: "非常机密的选中文本".to_string(),
            anchor: Rect {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
            context: ContextSnippet::default(),
        };
        let capture = CaptureOutcome::Captured(snapshot);
        let event = SelectionWorkerEvent::Captured {
            seq: 7,
            outcome: capture,
        };
        let text = format!("{event:?}");
        assert!(!text.contains("机密"));
        let delta = SelectionWorkerEvent::AiDelta {
            seq: 1,
            delta: "模型回答片段".to_string(),
        };
        assert!(!format!("{delta:?}").contains("模型回答"));
    }

    fn active_selection(mode: Mode, result_text: &str) -> ActiveSelection {
        ActiveSelection {
            anchor: Rect {
                left: 100,
                top: 100,
                right: 200,
                bottom: 120,
            },
            work: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            dpi: 96,
            toolbar: Rect {
                left: 100,
                top: 44,
                right: 468,
                bottom: 92,
            },
            text: Some("选中的文字".to_string()),
            context: ContextSnippet::default(),
            context_mode: ContextMode::Smart,
            target: TranslationTarget::ChineseSimplified,
            mode,
            result_text: result_text.to_string(),
            pinned: false,
            toolbar_hidden: false,
            menu: None,
            ask_error: None,
            action_started: None,
            result_copy_until: None,
        }
    }

    #[test]
    fn speech_text_covers_selection_card_and_dictionary_parts() {
        let active = active_selection(Mode::Normal, "");
        assert_eq!(
            speech_text(&active, SpeechTarget::Selection),
            Some(("选中的文字".to_string(), None))
        );
        assert_eq!(speech_text(&active, SpeechTarget::Result), None);

        let raw = "WORD: apple\nPHON: 英 /ˈæpl/ | 美 /ˈæpəl/\nPOS: n. 苹果\nPOS: v. 摘苹果\nCOLLOC: apple pie = 苹果派\nEXAMPLE: I ate an apple. || 我吃了一个苹果。\n";
        let active = active_selection(
            Mode::Answer {
                action: SelectionAction::Translate,
                streaming: false,
            },
            raw,
        );
        assert_eq!(
            speech_text(&active, SpeechTarget::Part(SpeechPart::Headword)),
            Some(("apple".to_string(), None))
        );
        assert_eq!(
            speech_text(&active, SpeechTarget::Part(SpeechPart::Phonetic)),
            Some(("apple".to_string(), Some(SpeechLanguage::English)))
        );
        assert_eq!(
            speech_text(&active, SpeechTarget::Part(SpeechPart::Meaning)),
            Some(("苹果；摘苹果".to_string(), None))
        );
        assert_eq!(
            speech_text(&active, SpeechTarget::Result),
            Some((display_answer(SelectionAction::Translate, raw), None))
        );

        let streaming = active_selection(
            Mode::Answer {
                action: SelectionAction::Translate,
                streaming: true,
            },
            raw,
        );
        assert_eq!(speech_text(&streaming, SpeechTarget::Result), None);

        let sentence = active_selection(
            Mode::Answer {
                action: SelectionAction::Translate,
                streaming: false,
            },
            "TEXT: 你好，世界。",
        );
        assert_eq!(
            speech_text(&sentence, SpeechTarget::Part(SpeechPart::Headword)),
            None
        );
    }

    #[test]
    fn speech_result_notice_covers_fallback_and_failures() {
        let ok = Ok(SpeakInfo {
            voice_id: "v".to_string(),
            fallback: false,
        });
        assert_eq!(speech_result_notice(&ok), None);
        let fallback = Ok(SpeakInfo {
            voice_id: "v".to_string(),
            fallback: true,
        });
        assert_eq!(
            speech_result_notice(&fallback),
            Some("所选声音不可用，已回退自动选择")
        );
        assert_eq!(
            speech_result_notice(&Err(SpeakError::NoVoices)),
            Some("系统没有可用的朗读声音")
        );
        assert_eq!(
            speech_result_notice(&Err(SpeakError::Failed)),
            Some("朗读失败，请稍后重试")
        );
    }

    #[test]
    fn voice_menu_sits_below_anchor_and_clamps_to_work_area() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let toolbar = Rect {
            left: 100,
            top: 100,
            right: 468,
            bottom: 140,
        };
        let height = voice_menu_height(2).ceil() as i32;
        let rect = voice_menu_rect(VoiceMenuAnchor::Toolbar, toolbar, None, work, 96, 2);
        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (100, 148, 400, 148 + height)
        );

        let edge_toolbar = Rect {
            left: 1800,
            top: 1024,
            right: 1920,
            bottom: 1064,
        };
        let rect = voice_menu_rect(VoiceMenuAnchor::Toolbar, edge_toolbar, None, work, 96, 2);
        assert_eq!(rect.left, 1620);
        assert_eq!(rect.bottom, 1080);

        let card = Rect {
            left: 1700,
            top: 800,
            right: 1920,
            bottom: 1000,
        };
        let rect = voice_menu_rect(VoiceMenuAnchor::Result, toolbar, Some(card), work, 96, 2);
        assert_eq!(rect.left, 1620);
        assert_eq!(rect.top, 800 - 8 - height);
        assert_eq!(rect.bottom, 800 - 8);
    }

    #[test]
    fn outside_click_closes_unpinned_and_keeps_pinned_card() {
        let answer = Mode::Answer {
            action: SelectionAction::Translate,
            streaming: false,
        };
        let mut active = active_selection(answer, "结果");
        assert!(active.has_card());
        assert!(!active.outside_click());
        assert!(!active.pinned);
        assert!(!active.toolbar_hidden);

        active.toggle_pin();
        assert!(active.pinned);
        assert!(active.outside_click());
        assert!(active.toolbar_hidden);
        assert!(active.has_card());
        assert!(active.card(None, None).is_some());

        active.toggle_pin();
        assert!(!active.pinned);
        assert!(!active.outside_click());
    }

    #[test]
    fn selection_loss_hides_toolbar_and_keeps_only_existing_card() {
        let mut bare = active_selection(Mode::Normal, "");
        assert!(!bare.selection_lost());
        assert!(!bare.toolbar_hidden);

        let mut too_long = active_selection(Mode::TooLong, "");
        assert!(!too_long.selection_lost());
        assert!(!too_long.toolbar_hidden);

        let mut card = active_selection(
            Mode::Busy {
                action: SelectionAction::Summarize,
            },
            "",
        );
        assert!(card.selection_lost());
        assert!(card.toolbar_hidden);
        assert!(card.has_card());
        assert!(card.card(None, None).is_some());
    }

    #[test]
    fn pin_toggle_keeps_streaming_and_card_content() {
        let mut active = active_selection(
            Mode::Answer {
                action: SelectionAction::Translate,
                streaming: true,
            },
            "部分结果",
        );
        active.toggle_pin();
        let view = active.card(None, None).expect("card");
        assert!(view.pinned);
        assert!(matches!(
            active.mode,
            Mode::Answer {
                streaming: true,
                ..
            }
        ));
        assert_eq!(active.result_text, "部分结果");
    }

    #[test]
    fn selection_check_debug_hides_text() {
        let check = SelectionWorkerEvent::SelectionCheck {
            seq: 4,
            present: Some(false),
        };
        let debug = format!("{check:?}");
        assert!(!debug.contains("机密"));
        assert!(debug.contains("present"));
    }

    #[test]
    fn own_root_windows_cover_shell_pid_and_panel_class_only() {
        assert!(is_own_root_window(1234, "AnyClass", 1234));
        assert!(is_own_root_window(4321, "FloatLitePanel", 1234));
        assert!(is_own_root_window(1234, "FloatLitePanel", 1234));
        assert!(!is_own_root_window(4321, "Notepad", 1234));
        assert!(!is_own_root_window(4321, "Chrome_WidgetWin_1", 1234));
        assert_eq!(PANEL_WINDOW_CLASS, "FloatLitePanel");
    }
}
