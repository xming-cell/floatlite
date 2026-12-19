use std::fmt;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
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
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, KillTimer, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK,
    KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

use crate::core::layout::Rect;
use crate::core::selection::{
    ask_prompt, result_rect, toolbar_rect, SelectionAction, ToolbarButton, ASK_HEIGHT,
};
use crate::events::{push_event, push_event_wake, Event, SelectionAskRequest};
use crate::ui::selection::{ask_is_visible, ResultCard, SelectionUi, ToolbarMode};

pub(crate) mod ai;
pub(crate) mod capture;
pub(crate) mod settings;

/// 主线程 UI 定时器（工具条/结果窗可见期间的复制状态恢复与加载动画）。
pub(crate) const TIMER_SELECTION_UI: usize = 3;
/// 鼠标抬起后的去抖捕获定时器。
pub(crate) const TIMER_SELECTION_CAPTURE: usize = 4;
const UI_TICK_MS: u32 = 80;
const CAPTURE_DEBOUNCE_MS: u32 = 120;
const COPY_RESTORE: Duration = Duration::from_millis(1500);
const CF_UNICODETEXT: u32 = 13;

/// 一次选区快照：文本只在内存中存在，工具条关闭即释放。
#[derive(Clone)]
pub(crate) struct SelectionSnapshot {
    pub(crate) text: String,
    pub(crate) anchor: Rect,
}

impl fmt::Debug for SelectionSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SelectionSnapshot")
            .field("chars", &self.text.chars().count())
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

#[derive(Clone, Copy, Debug)]
pub(crate) enum SelectionResultClick {
    Close,
    Retry,
    OpenConfig,
}

pub(crate) fn timer_ui() -> usize {
    TIMER_SELECTION_UI
}

pub(crate) fn timer_capture() -> usize {
    TIMER_SELECTION_CAPTURE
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
            // 低层钩子回调在安装线程（主线程）执行；入队后显式唤醒消息循环，
            // 否则最长要等 1 秒的壳定时器才会处理。
            push_event_wake(
                Event::SelectionMouse(SelectionMouseEvent {
                    kind,
                    x: info.pt.x,
                    y: info.pt.y,
                }),
                unsafe { GetCurrentThreadId() },
            );
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let key_down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if key_down && info.vkCode == VK_ESCAPE.0 as u32 {
            // 只把“Esc 按下”这个事实入队；其它按键一概不处理、不记录。
            push_event_wake(Event::SelectionEscape, unsafe { GetCurrentThreadId() });
        } else if key_down
            && info.vkCode == VK_RETURN.0 as u32
            && ask_is_visible()
            && (unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } as u16 & 0x8000) != 0
        {
            push_event_wake(Event::SelectionAskSubmit, unsafe { GetCurrentThreadId() });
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
    mode: Mode,
    result_text: String,
    ask_open: bool,
    ask_error: Option<String>,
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
    fn card(&self) -> Option<ResultCard> {
        match &self.mode {
            Mode::Normal | Mode::TooLong => None,
            Mode::Busy { action } => Some(ResultCard::Loading(*action)),
            Mode::Answer { action, streaming } => Some(ResultCard::Answer {
                action: *action,
                text: self.result_text.clone(),
                streaming: *streaming,
            }),
            Mode::Error { action, message } => Some(ResultCard::Error {
                action: *action,
                message: message.clone(),
            }),
            Mode::Unconfigured { .. } => Some(ResultCard::Unconfigured),
            Mode::CopyError { message } => Some(ResultCard::CopyError {
                message: message.clone(),
            }),
        }
    }
}

pub(crate) struct SelectionController {
    settings_path: std::path::PathBuf,
    hinstance: HINSTANCE,
    ctrl_hwnd: HWND,
    main_thread: u32,
    enabled: bool,
    hook: Option<HHOOK>,
    keyboard_hook: Option<HHOOK>,
    ui: Option<SelectionUi>,
    active: Option<ActiveSelection>,
    pending_point: Option<POINT>,
    capture_seq: u64,
    ai_seq: u64,
    cancel: Option<Arc<AtomicBool>>,
    copy_until: Option<Instant>,
    pointer_down_in_ui: bool,
    ui_timer: bool,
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
            hook: None,
            keyboard_hook: None,
            ui,
            active: None,
            pending_point: None,
            capture_seq: 0,
            ai_seq: 0,
            cancel: None,
            copy_until: None,
            pointer_down_in_ui: false,
            ui_timer: false,
        };
        if settings::load(&controller.settings_path) {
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
                Ok((mouse_hook, keyboard_hook)) => {
                    self.hook = Some(mouse_hook);
                    self.keyboard_hook = Some(keyboard_hook);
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
            if let Some(hook) = self.hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
            if let Some(hook) = self.keyboard_hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
            log::info!("selection: disabled");
        }
        if let Err(err) = settings::save(&self.settings_path, self.enabled) {
            log::warn!("selection: 保存开关失败：{err}");
        }
    }

    pub(crate) fn shutdown(&mut self) {
        self.dismiss();
        self.enabled = false;
        if let Some(hook) = self.hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
        if let Some(hook) = self.keyboard_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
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
        match mouse.kind {
            SelectionMouseKind::LeftDown => {
                self.cancel_pending_capture();
                self.pointer_down_in_ui = in_ui;
                if !in_ui && self.active.is_some() {
                    self.dismiss();
                }
            }
            SelectionMouseKind::OtherDown => {
                self.pointer_down_in_ui = false;
                if !in_ui && self.active.is_some() {
                    self.dismiss();
                }
            }
            SelectionMouseKind::LeftUp => {
                if self.pointer_down_in_ui {
                    self.pointer_down_in_ui = false;
                    return;
                }
                if in_ui {
                    return;
                }
                self.schedule_capture(mouse.x, mouse.y);
            }
        }
    }

    pub(crate) fn handle_capture_now(&mut self) {
        if !self.enabled {
            return;
        }
        let Some(point) = self.pending_point.take() else {
            return;
        };
        let seq = self.capture_seq;
        capture::spawn_capture(seq, point, self.main_thread);
    }

    pub(crate) fn handle_worker(&mut self, event: SelectionWorkerEvent) {
        match event {
            SelectionWorkerEvent::Captured { seq, outcome } => self.on_captured(seq, outcome),
            SelectionWorkerEvent::AiDelta { seq, delta } => self.on_delta(seq, &delta),
            SelectionWorkerEvent::AiFinished { seq, outcome } => self.on_finished(seq, outcome),
        }
    }

    pub(crate) fn handle_toolbar_click(&mut self, button: ToolbarButton) {
        if !self.enabled || self.active.is_none() {
            return;
        }
        if let Some(action) = button.action() {
            self.start_action(action);
        } else if matches!(button, ToolbarButton::Ask) {
            self.open_ask();
        } else if matches!(button, ToolbarButton::Copy) {
            self.copy_selection();
        }
    }

    pub(crate) fn handle_ask_submit(&mut self) -> Option<SelectionAskRequest> {
        if !self.enabled {
            return None;
        }
        let active = self.active.as_ref()?;
        if !active.ask_open {
            return None;
        }
        let selection = active.text.clone()?;
        let question = self
            .ui
            .as_ref()
            .and_then(|ui| ui.ask_text())
            .unwrap_or_default();
        if let Err(message) = ask_prompt(&selection, &question) {
            let message = match message.as_str() {
                "问题过长" => "问题过长（上限 2000 字）".to_string(),
                "选区过长" => "选区过长（上限 8000 字）".to_string(),
                other => other.to_string(),
            };
            if let Some(active) = self.active.as_mut() {
                active.ask_error = Some(message);
            }
            self.render();
            return None;
        }
        let request = SelectionAskRequest {
            selection,
            question: question.trim().to_string(),
        };
        self.dismiss();
        Some(request)
    }

    pub(crate) fn handle_result_click(&mut self, click: SelectionResultClick) {
        if !self.enabled {
            return;
        }
        match click {
            SelectionResultClick::Close => self.dismiss(),
            SelectionResultClick::Retry => {
                if let Some(active) = self.active.as_ref() {
                    if let Mode::Error { action, .. } = &active.mode {
                        let action = *action;
                        self.start_action(action);
                    }
                }
            }
            SelectionResultClick::OpenConfig => {
                self.dismiss();
                push_event(Event::OpenConfig);
            }
        }
    }

    pub(crate) fn handle_tick(&mut self) {
        if !self.enabled || self.active.is_none() {
            self.stop_ui_timer();
            return;
        }
        let mut restore_copy = false;
        if self.copy_until.is_some_and(|until| Instant::now() >= until) {
            self.copy_until = None;
            restore_copy = true;
        }
        if let Some(ui) = self.ui.as_mut() {
            ui.tick();
        }
        if restore_copy {
            self.render();
        }
    }

    pub(crate) fn handle_escape(&mut self) {
        if self.enabled && self.active.is_some() {
            self.dismiss();
        }
    }

    fn install_hooks(&self) -> Result<(HHOOK, HHOOK), String> {
        unsafe {
            let mouse_hook =
                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), Some(self.hinstance), 0)
                    .map_err(|err| err.message().to_string())?;
            match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_hook_proc),
                Some(self.hinstance),
                0,
            ) {
                Ok(keyboard_hook) => Ok((mouse_hook, keyboard_hook)),
                Err(err) => {
                    let _ = UnhookWindowsHookEx(mouse_hook);
                    Err(err.message().to_string())
                }
            }
        }
    }

    fn cancel_pending_capture(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.ctrl_hwnd), TIMER_SELECTION_CAPTURE);
        }
        self.pending_point = None;
        self.capture_seq = self.capture_seq.wrapping_add(1);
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
        match outcome {
            CaptureOutcome::Captured(snapshot) => {
                self.begin_selection(Some(snapshot.text), snapshot.anchor, Mode::Normal);
            }
            CaptureOutcome::TooLong { anchor, .. } => {
                self.begin_selection(None, anchor, Mode::TooLong);
            }
            CaptureOutcome::Empty => {
                log::debug!("selection: 未读取到选区文本");
            }
            CaptureOutcome::Failed(message) => {
                log::warn!("selection: 读取选区失败：{message}");
            }
        }
    }

    fn begin_selection(&mut self, text: Option<String>, anchor: Rect, mode: Mode) {
        self.cancel_ai();
        self.cancel_pending_capture();
        self.copy_until = None;
        let (work, dpi) = monitor_metrics(anchor);
        let toolbar = toolbar_rect(anchor, work, dpi);
        self.active = Some(ActiveSelection {
            anchor,
            work,
            dpi,
            toolbar,
            text,
            mode,
            result_text: String::new(),
            ask_open: false,
            ask_error: None,
        });
        self.ensure_ui_timer();
        self.render();
    }

    fn start_action(&mut self, action: SelectionAction) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let Some(text) = active.text.clone() else {
            return;
        };
        active.mode = Mode::Busy { action };
        active.result_text.clear();
        active.ask_open = false;
        active.ask_error = None;
        self.cancel_ai();
        self.copy_until = None;
        let seq = self.ai_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        self.ensure_ui_timer();
        self.render();
        ai::spawn(action, text, seq, cancel, self.main_thread);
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
                    active.mode = Mode::CopyError { message };
                }
                self.copy_until = None;
                self.render();
            }
        }
    }

    fn open_ask(&mut self) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        if active.text.is_none() {
            return;
        }
        self.cancel_ai();
        self.copy_until = None;
        if let Some(active) = self.active.as_mut() {
            active.ask_open = true;
            active.ask_error = None;
            active.mode = Mode::Normal;
            active.result_text.clear();
        }
        self.ensure_ui_timer();
        self.render();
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
        self.render();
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
        self.stop_ui_timer();
        self.copy_until = None;
        self.active = None;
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
        let Some(active) = self.active.as_ref() else {
            if let Some(ui) = self.ui.as_mut() {
                ui.hide_all();
            }
            return;
        };
        if active.ask_open {
            let card_rect = result_rect(
                active.anchor,
                active.toolbar,
                active.work,
                active.dpi,
                ASK_HEIGHT,
            );
            let dpi = active.dpi;
            let preview = active.text.as_deref().map(preview_text).unwrap_or_default();
            let error = active.ask_error.clone();
            if let Some(ui) = self.ui.as_mut() {
                ui.hide_toolbar();
                ui.hide_result();
                ui.show_ask(card_rect, dpi, &preview, error.as_deref());
            }
            return;
        }
        let toolbar_mode = if self.copy_until.is_some() && active.text.is_some() {
            ToolbarMode::CopyDone
        } else {
            match &active.mode {
                Mode::TooLong => ToolbarMode::TooLong,
                Mode::Busy { action } => ToolbarMode::Busy(*action),
                _ => ToolbarMode::Normal,
            }
        };
        let card = active.card();
        let result_position = card.as_ref().map(|card| {
            result_rect(
                active.anchor,
                active.toolbar,
                active.work,
                active.dpi,
                card.height_logical(),
            )
        });
        let toolbar_rect = active.toolbar;
        let dpi = active.dpi;
        let Some(ui) = self.ui.as_mut() else {
            return;
        };
        ui.hide_ask();
        ui.show_toolbar(toolbar_rect, dpi, toolbar_mode);
        match (result_position, card) {
            (Some(rect), Some(card)) => ui.show_result(rect, dpi, card),
            _ => ui.hide_result(),
        }
    }
}

fn preview_text(text: &str) -> String {
    let mut preview: String = text.chars().take(200).collect();
    if text.chars().count() > 200 {
        preview.push('…');
    }
    preview
}

impl Drop for SelectionController {
    fn drop(&mut self) {
        self.shutdown();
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
}
