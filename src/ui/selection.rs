use std::cell::RefCell;
use std::f32::consts::PI;
use std::ptr;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    Arc, BeginPaint, BitBlt, CombineRgn, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreatePen, CreatePolygonRgn, CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, Ellipse, EndPaint, FillRect, GetStockObject, GetTextExtentExPointW, GetTextMetricsW,
    InvalidateRect, LineTo, MoveToEx, Polygon, RoundRect, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, ALTERNATE, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CALCRECT,
    DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, NULL_BRUSH, NULL_PEN, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, RGN_OR, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WindowFromPoint,
    GWL_EXSTYLE, HICON, HWND_TOPMOST, LWA_ALPHA, MA_NOACTIVATE, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_PAINT,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::core::layout::{scale, Rect};
use crate::core::selection::{
    hit_button, SelectionAction, ToolbarButton, RESULT_ANSWER_HEIGHT, RESULT_STATUS_HEIGHT,
    TOOLBAR_BODY_HEIGHT, TOOLBAR_CARET_HEIGHT,
};
use crate::events::{push_event, Event};
use crate::selection::SelectionResultClick;

const SURFACE: COLORREF = COLORREF(0xFFFFFF);
const TEXT: COLORREF = COLORREF(0x20231B);
const MUTED: COLORREF = COLORREF(0x72776B);
const ACCENT: COLORREF = COLORREF(0x6B7C0E);
const BORDER: COLORREF = COLORREF(0xD7DDD7);
const BORDER_STRONG: COLORREF = COLORREF(0xC5CBC3);
const SURFACE3: COLORREF = COLORREF(0xE9EEE8);
const DANGER_INK: COLORREF = COLORREF(0x23358E);
const WARN: COLORREF = COLORREF(0x166FA9);
const SUCCESS: COLORREF = COLORREF(0x5B8A1F);
const TITLE: COLORREF = COLORREF(0x20231B);

#[derive(Clone)]
pub(crate) enum ToolbarMode {
    Normal,
    Busy(SelectionAction),
    CopyDone,
    TooLong,
}

pub(crate) enum ResultCard {
    Loading(SelectionAction),
    Answer {
        action: SelectionAction,
        text: String,
        streaming: bool,
    },
    Error {
        action: SelectionAction,
        message: String,
    },
    Unconfigured,
    CopyError {
        message: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardKind {
    Loading,
    Answer,
    Error,
    Unconfigured,
    CopyError,
}

impl ResultCard {
    pub(crate) fn height_logical(&self) -> i32 {
        match self {
            ResultCard::Answer { .. } => RESULT_ANSWER_HEIGHT,
            _ => RESULT_STATUS_HEIGHT,
        }
    }

    fn kind(&self) -> CardKind {
        match self {
            ResultCard::Loading(_) => CardKind::Loading,
            ResultCard::Answer { .. } => CardKind::Answer,
            ResultCard::Error { .. } => CardKind::Error,
            ResultCard::Unconfigured => CardKind::Unconfigured,
            ResultCard::CopyError { .. } => CardKind::CopyError,
        }
    }

    fn link(&self) -> Option<(&'static str, SelectionResultClick)> {
        match self {
            ResultCard::Error { .. } => Some(("重试", SelectionResultClick::Retry)),
            ResultCard::Unconfigured => Some(("去配置", SelectionResultClick::OpenConfig)),
            _ => None,
        }
    }
}

struct Fonts {
    tool: HFONT,
    meta: HFONT,
    title: HFONT,
    body: HFONT,
    small: HFONT,
}

struct Pens {
    border: HPEN,
    accent: HPEN,
    accent_thick: HPEN,
    text: HPEN,
    muted: HPEN,
    danger: HPEN,
    success: HPEN,
    warn: HPEN,
}

struct Brushes {
    surface: HBRUSH,
    surface3: HBRUSH,
    accent: HBRUSH,
    success: HBRUSH,
    warn: HBRUSH,
    danger: HBRUSH,
    border: HBRUSH,
    thumb: HBRUSH,
    muted: HBRUSH,
}

struct Gdi {
    fonts: Fonts,
    pens: Pens,
    brushes: Brushes,
}

impl Brushes {
    fn all(&self) -> [HBRUSH; 9] {
        [
            self.surface,
            self.surface3,
            self.accent,
            self.success,
            self.warn,
            self.danger,
            self.border,
            self.thumb,
            self.muted,
        ]
    }
}

struct ToolbarState {
    hwnd: HWND,
    dpi: u32,
    mode: ToolbarMode,
    gdi: Option<Gdi>,
    spin: u32,
}

struct BodyLayout {
    utf16: Vec<u16>,
    lines: Vec<(usize, usize)>,
    line_height: i32,
}

struct ResultState {
    hwnd: HWND,
    dpi: u32,
    kind: Option<CardKind>,
    card: Option<ResultCard>,
    gdi: Option<Gdi>,
    layout: Option<BodyLayout>,
    scroll: usize,
    max_scroll: usize,
    spin: u32,
    close_rect: RECT,
    link_rect: Option<RECT>,
    link: Option<SelectionResultClick>,
}

thread_local! {
    static TOOLBAR: RefCell<Option<ToolbarState>> = const { RefCell::new(None) };
    static RESULT: RefCell<Option<ResultState>> = const { RefCell::new(None) };
}

pub(crate) struct SelectionUi {
    toolbar_hwnd: HWND,
    result_hwnd: HWND,
    alive: bool,
}

impl SelectionUi {
    pub(crate) fn create(hinstance: HINSTANCE) -> Result<Self, String> {
        unsafe {
            win::register_class(
                "FloatLiteSelectionToolbar",
                Some(toolbar_wndproc),
                HICON(ptr::null_mut()),
                hinstance,
            )?;
            win::register_class(
                "FloatLiteSelectionResult",
                Some(result_wndproc),
                HICON(ptr::null_mut()),
                hinstance,
            )?;
            let toolbar_hwnd = create_window(hinstance, "FloatLiteSelectionToolbar")?;
            let result_hwnd = create_window(hinstance, "FloatLiteSelectionResult")?;
            TOOLBAR.with(|cell| {
                *cell.borrow_mut() = Some(ToolbarState {
                    hwnd: toolbar_hwnd,
                    dpi: 96,
                    mode: ToolbarMode::Normal,
                    gdi: None,
                    spin: 0,
                });
            });
            RESULT.with(|cell| {
                *cell.borrow_mut() = Some(ResultState {
                    hwnd: result_hwnd,
                    dpi: 96,
                    kind: None,
                    card: None,
                    gdi: None,
                    layout: None,
                    scroll: 0,
                    max_scroll: 0,
                    spin: 0,
                    close_rect: RECT::default(),
                    link_rect: None,
                    link: None,
                });
            });
            Ok(Self {
                toolbar_hwnd,
                result_hwnd,
                alive: true,
            })
        }
    }

    pub(crate) fn show_toolbar(&mut self, rect: Rect, dpi: u32, mode: ToolbarMode) {
        if !self.alive {
            return;
        }
        let width = (rect.right - rect.left).max(1);
        let height = (rect.bottom - rect.top).max(1);
        TOOLBAR.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                ensure_toolbar_gdi(state, dpi);
                state.dpi = dpi;
                state.mode = mode;
            }
        });
        unsafe {
            let _ = SetWindowPos(
                self.toolbar_hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOACTIVATE,
            );
            apply_toolbar_region(self.toolbar_hwnd, width, height, dpi);
            let _ = ShowWindow(self.toolbar_hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(self.toolbar_hwnd), None, false);
        }
    }

    pub(crate) fn hide_toolbar(&mut self) {
        if !self.alive {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.toolbar_hwnd, SW_HIDE);
        }
        TOOLBAR.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                release_gdi(&mut state.gdi);
            }
        });
    }

    pub(crate) fn show_result(&mut self, rect: Rect, dpi: u32, card: ResultCard) {
        if !self.alive {
            return;
        }
        let width = (rect.right - rect.left).max(1);
        let height = (rect.bottom - rect.top).max(1);
        let kind = card.kind();
        RESULT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                ensure_result_gdi(state, dpi);
                if state.kind != Some(kind) || state.dpi != dpi {
                    state.scroll = 0;
                }
                state.kind = Some(kind);
                state.dpi = dpi;
                state.layout = None;
                state.max_scroll = 0;
                state.close_rect = RECT::default();
                state.link_rect = None;
                state.link = None;
                state.card = Some(card);
            }
        });
        unsafe {
            let _ = SetWindowPos(
                self.result_hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOACTIVATE,
            );
            apply_result_region(self.result_hwnd, width, height, dpi);
            let _ = ShowWindow(self.result_hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(self.result_hwnd), None, false);
        }
    }

    pub(crate) fn hide_result(&mut self) {
        if !self.alive {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.result_hwnd, SW_HIDE);
        }
        RESULT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.card = None;
                state.kind = None;
                state.layout = None;
                state.link_rect = None;
                state.link = None;
                state.close_rect = RECT::default();
                state.scroll = 0;
                state.max_scroll = 0;
                release_gdi(&mut state.gdi);
            }
        });
    }

    pub(crate) fn hide_all(&mut self) {
        self.hide_toolbar();
        self.hide_result();
    }

    pub(crate) fn contains_point(&self, point: POINT) -> bool {
        if !self.alive {
            return false;
        }
        let hit = unsafe { WindowFromPoint(point) };
        hit == self.toolbar_hwnd || hit == self.result_hwnd
    }

    pub(crate) fn tick(&mut self) {
        if !self.alive {
            return;
        }
        let mut toolbar_repaint = false;
        TOOLBAR.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                if matches!(&state.mode, ToolbarMode::Busy(_)) {
                    state.spin = state.spin.wrapping_add(1);
                    toolbar_repaint = true;
                }
            }
        });
        if toolbar_repaint {
            unsafe {
                let _ = InvalidateRect(Some(self.toolbar_hwnd), None, false);
            }
        }
        let mut result_repaint = false;
        RESULT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                let animate = match state.card.as_ref() {
                    Some(ResultCard::Loading(_)) => true,
                    Some(ResultCard::Answer { streaming, .. }) => *streaming,
                    _ => false,
                };
                if animate {
                    state.spin = state.spin.wrapping_add(1);
                    result_repaint = true;
                }
            }
        });
        if result_repaint {
            unsafe {
                let _ = InvalidateRect(Some(self.result_hwnd), None, false);
            }
        }
    }

    pub(crate) fn shutdown(&mut self) {
        if !self.alive {
            return;
        }
        self.alive = false;
        let toolbar = TOOLBAR.with(|cell| cell.borrow_mut().take());
        let result = RESULT.with(|cell| cell.borrow_mut().take());
        if let Some(mut state) = toolbar {
            unsafe {
                let _ = DestroyWindow(state.hwnd);
            }
            release_gdi(&mut state.gdi);
        }
        if let Some(mut state) = result {
            unsafe {
                let _ = DestroyWindow(state.hwnd);
            }
            release_gdi(&mut state.gdi);
        }
    }
}

impl Drop for SelectionUi {
    fn drop(&mut self) {
        self.shutdown();
    }
}

use crate::platform::win;

unsafe fn create_window(hinstance: HINSTANCE, class_name: &str) -> Result<HWND, String> {
    let class = win::wide(class_name);
    let title = win::wide("FloatLite");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_POPUP,
        0,
        0,
        16,
        16,
        None,
        None,
        Some(hinstance),
        None,
    )
    .map_err(|err| format!("创建划词窗口失败：{err}"))?;
    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 246, LWA_ALPHA);
    Ok(hwnd)
}

unsafe extern "system" fn toolbar_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_toolbar(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let clicked = TOOLBAR.with(|cell| {
                let borrow = cell.borrow();
                let state = borrow.as_ref()?;
                if !matches!(&state.mode, ToolbarMode::Normal) {
                    return None;
                }
                hit_button(x, y, state.dpi)
            });
            if let Some(button) = clicked {
                push_event(Event::SelectionToolbarClick(button));
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn result_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_result(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let click = RESULT.with(|cell| {
                let borrow = cell.borrow();
                let state = borrow.as_ref()?;
                if contains(&state.close_rect, x, y) {
                    return Some(SelectionResultClick::Close);
                }
                if let Some(rect) = state.link_rect.as_ref() {
                    if contains(rect, x, y) {
                        return state.link;
                    }
                }
                None
            });
            if let Some(click) = click {
                push_event(Event::SelectionResultClick(click));
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            let changed = RESULT.with(|cell| {
                let mut borrow = cell.borrow_mut();
                let Some(state) = borrow.as_mut() else {
                    return false;
                };
                if state.max_scroll == 0 {
                    return false;
                }
                let step: usize = 3;
                let next = if delta > 0 {
                    state.scroll.saturating_sub(step)
                } else {
                    (state.scroll + step).min(state.max_scroll)
                };
                if next != state.scroll {
                    state.scroll = next;
                    true
                } else {
                    false
                }
            });
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_toolbar_gdi(state: &mut ToolbarState, dpi: u32) {
    if state.gdi.is_some() && state.dpi == dpi {
        return;
    }
    release_gdi(&mut state.gdi);
    state.gdi = Some(build_gdi(dpi));
}

fn ensure_result_gdi(state: &mut ResultState, dpi: u32) {
    if state.gdi.is_some() && state.dpi == dpi {
        return;
    }
    release_gdi(&mut state.gdi);
    state.gdi = Some(build_gdi(dpi));
}

fn build_gdi(dpi: u32) -> Gdi {
    let body_face = win::wide("Microsoft YaHei UI");
    unsafe {
        let fonts = Fonts {
            tool: make_font(dpi, 10.5, 600, &body_face),
            meta: make_font(dpi, 10.5, 400, &body_face),
            title: make_font(dpi, 11.5, 600, &body_face),
            body: make_font(dpi, 12.0, 400, &body_face),
            small: make_font(dpi, 9.5, 400, &body_face),
        };
        let pens = Pens {
            border: CreatePen(PS_SOLID, 1, BORDER),
            accent: CreatePen(PS_SOLID, 1, ACCENT),
            accent_thick: CreatePen(PS_SOLID, px(dpi, 1.6).max(1), ACCENT),
            text: CreatePen(PS_SOLID, 1, TEXT),
            muted: CreatePen(PS_SOLID, 1, MUTED),
            danger: CreatePen(PS_SOLID, 1, DANGER_INK),
            success: CreatePen(PS_SOLID, 1, SUCCESS),
            warn: CreatePen(PS_SOLID, 1, WARN),
        };
        let brushes = Brushes {
            surface: CreateSolidBrush(SURFACE),
            surface3: CreateSolidBrush(SURFACE3),
            accent: CreateSolidBrush(ACCENT),
            success: CreateSolidBrush(SUCCESS),
            warn: CreateSolidBrush(WARN),
            danger: CreateSolidBrush(DANGER_INK),
            border: CreateSolidBrush(BORDER),
            thumb: CreateSolidBrush(BORDER_STRONG),
            muted: CreateSolidBrush(MUTED),
        };
        Gdi {
            fonts,
            pens,
            brushes,
        }
    }
}

fn release_gdi(slot: &mut Option<Gdi>) {
    let Some(gdi) = slot.take() else {
        return;
    };
    unsafe {
        for font in [
            gdi.fonts.tool,
            gdi.fonts.meta,
            gdi.fonts.title,
            gdi.fonts.body,
            gdi.fonts.small,
        ] {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        for pen in [
            gdi.pens.border,
            gdi.pens.accent,
            gdi.pens.accent_thick,
            gdi.pens.text,
            gdi.pens.muted,
            gdi.pens.danger,
            gdi.pens.success,
            gdi.pens.warn,
        ] {
            let _ = DeleteObject(HGDIOBJ(pen.0));
        }
        for brush in gdi.brushes.all() {
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }
}

fn px(dpi: u32, logical: f32) -> i32 {
    (logical * dpi.max(96) as f32 / 96.0).round() as i32
}

unsafe fn make_font(dpi: u32, size: f32, weight: i32, face: &[u16]) -> HFONT {
    CreateFontW(
        -px(dpi, size),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        0,
        PCWSTR(face.as_ptr()),
    )
}

unsafe fn fill_rect(hdc: HDC, rect: RECT, brush: HBRUSH) {
    FillRect(hdc, &rect, brush);
}

unsafe fn draw_round(hdc: HDC, rect: RECT, radius: i32, brush: HBRUSH, pen: Option<HPEN>) {
    let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
    let old_pen = match pen {
        Some(pen) => SelectObject(hdc, HGDIOBJ(pen.0)),
        None => SelectObject(hdc, GetStockObject(NULL_PEN)),
    };
    let _ = RoundRect(
        hdc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius * 2,
        radius * 2,
    );
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
}

unsafe fn draw_text(
    hdc: HDC,
    font: HFONT,
    color: COLORREF,
    text: &str,
    mut rect: RECT,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(hdc, &mut wide, &mut rect, flags);
    SelectObject(hdc, old);
}

fn text_width(hdc: HDC, font: HFONT, text: &str) -> i32 {
    unsafe {
        let old = SelectObject(hdc, HGDIOBJ(font.0));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT::default();
        DrawTextW(
            hdc,
            &mut wide,
            &mut rect,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
        rect.right - rect.left
    }
}

fn contains(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

unsafe fn draw_line(hdc: HDC, pen: HPEN, x1: i32, y1: i32, x2: i32, y2: i32) {
    let old = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = MoveToEx(hdc, x1, y1, None);
    let _ = LineTo(hdc, x2, y2);
    SelectObject(hdc, old);
}

unsafe fn stroke_ellipse(hdc: HDC, pen: HPEN, left: i32, top: i32, right: i32, bottom: i32) {
    let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = Ellipse(hdc, left, top, right, bottom);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
}

unsafe fn stroke_rect(hdc: HDC, pen: HPEN, rect: RECT) {
    let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = RoundRect(hdc, rect.left, rect.top, rect.right, rect.bottom, 2, 2);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
}

unsafe fn draw_spinner(hdc: HDC, pen: HPEN, cx: i32, cy: i32, radius: i32, phase: u32) {
    let old = SelectObject(hdc, HGDIOBJ(pen.0));
    let start = (phase as f32 * 0.85) % (2.0 * PI);
    let end = start + PI * 1.5;
    let x3 = cx + (start.cos() * radius as f32) as i32;
    let y3 = cy - (start.sin() * radius as f32) as i32;
    let x4 = cx + (end.cos() * radius as f32) as i32;
    let y4 = cy - (end.sin() * radius as f32) as i32;
    let _ = Arc(
        hdc,
        cx - radius,
        cy - radius,
        cx + radius,
        cy + radius,
        x3,
        y3,
        x4,
        y4,
    );
    SelectObject(hdc, old);
}

unsafe fn draw_check(hdc: HDC, pen: HPEN, x: i32, y: i32, s: i32) {
    let old = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = MoveToEx(hdc, x + s / 6, y + s / 2, None);
    let _ = LineTo(hdc, x + s * 2 / 5, y + s * 4 / 5);
    let _ = LineTo(hdc, x + s - 1, y + s / 5);
    SelectObject(hdc, old);
}

unsafe fn draw_toolbar_icon(hdc: HDC, button: ToolbarButton, x: i32, y: i32, s: i32, pen: HPEN) {
    match button {
        ToolbarButton::AiSearch => {
            let r = s * 6 / 10;
            stroke_ellipse(hdc, pen, x, y + s / 10, x + r, y + s / 10 + r);
            draw_line(
                hdc,
                pen,
                x + r - 2,
                y + s / 10 + r - 2,
                x + s - 1,
                y + s - 1,
            );
            let sx = x + s * 7 / 10;
            let sy = y + s / 8;
            draw_line(hdc, pen, sx, sy - s / 5, sx, sy + s / 5);
            draw_line(hdc, pen, sx - s / 5, sy, sx + s / 5, sy);
        }
        ToolbarButton::Translate => {
            let top = y + s * 3 / 10;
            let bottom = y + s * 7 / 10;
            draw_line(hdc, pen, x + 1, top, x + s - 1, top);
            draw_line(hdc, pen, x + s - 5, top - 3, x + s - 1, top);
            draw_line(hdc, pen, x + s - 5, top + 3, x + s - 1, top);
            draw_line(hdc, pen, x + 1, bottom, x + s - 1, bottom);
            draw_line(hdc, pen, x + 1, bottom, x + 5, bottom - 3);
            draw_line(hdc, pen, x + 1, bottom, x + 5, bottom + 3);
        }
        ToolbarButton::Summarize => {
            draw_line(hdc, pen, x + 1, y + s * 3 / 10, x + s - 1, y + s * 3 / 10);
            draw_line(hdc, pen, x + 1, y + s / 2, x + s - 1, y + s / 2);
            draw_line(hdc, pen, x + 1, y + s * 7 / 10, x + s - 4, y + s * 7 / 10);
        }
        ToolbarButton::Copy => {
            stroke_rect(
                hdc,
                pen,
                RECT {
                    left: x + s / 4,
                    top: y + 1,
                    right: x + s,
                    bottom: y + s - s / 4,
                },
            );
            stroke_rect(
                hdc,
                pen,
                RECT {
                    left: x + 1,
                    top: y + s / 4,
                    right: x + s - s / 4,
                    bottom: y + s,
                },
            );
        }
    }
}

unsafe fn paint_toolbar(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let width = client.right;
    let height = client.bottom;
    TOOLBAR.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let dpi = state.dpi;
        ensure_toolbar_gdi(state, dpi);
        let Some(gdi) = state.gdi.as_ref() else {
            return;
        };
        let mem = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, width.max(1), height.max(1));
        let old_bmp = SelectObject(mem, HGDIOBJ(bitmap.0));
        paint_toolbar_inner(mem, width, height, dpi, &state.mode, gdi, state.spin);
        let _ = BitBlt(hdc, 0, 0, width, height, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem);
    });
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn paint_toolbar_inner(
    hdc: HDC,
    width: i32,
    height: i32,
    dpi: u32,
    mode: &ToolbarMode,
    gdi: &Gdi,
    spin: u32,
) {
    fill_rect(
        hdc,
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        },
        gdi.brushes.surface,
    );
    let body_h = scale(dpi, TOOLBAR_BODY_HEIGHT);
    let radius = scale(dpi, 14);
    draw_round(
        hdc,
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: body_h,
        },
        radius,
        gdi.brushes.surface,
        Some(gdi.pens.border),
    );

    // 下方小三角：先白色填充盖住圆角底边，再画两条斜边。
    let caret_h = scale(dpi, TOOLBAR_CARET_HEIGHT);
    let half = scale(dpi, 5);
    let cx = width / 2;
    let points = [
        POINT {
            x: cx - half,
            y: body_h - 1,
        },
        POINT {
            x: cx + half,
            y: body_h - 1,
        },
        POINT {
            x: cx,
            y: body_h + caret_h - 1,
        },
    ];
    let old_brush = SelectObject(hdc, HGDIOBJ(gdi.brushes.surface.0));
    let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    let _ = Polygon(hdc, &points);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    draw_line(
        hdc,
        gdi.pens.border,
        points[0].x,
        points[0].y,
        points[2].x,
        points[2].y,
    );
    draw_line(
        hdc,
        gdi.pens.border,
        points[1].x,
        points[1].y,
        points[2].x,
        points[2].y,
    );

    match mode {
        ToolbarMode::Normal => {
            let rects = crate::core::selection::button_rects(dpi);
            let mut copy_left = 0;
            let mut summarize_right = 0;
            for (button, rect) in &rects {
                if *button == ToolbarButton::Summarize {
                    summarize_right = rect.right;
                }
                if *button == ToolbarButton::Copy {
                    copy_left = rect.left;
                }
                let accent = *button == ToolbarButton::AiSearch;
                let color = if accent { ACCENT } else { TEXT };
                let pen = if accent {
                    gdi.pens.accent
                } else {
                    gdi.pens.text
                };
                let s = scale(dpi, 13);
                let gap = scale(dpi, 5);
                let label = button.label();
                let lw = text_width(hdc, gdi.fonts.tool, label);
                let content_w = s + gap + lw;
                let x0 = rect.left + ((rect.right - rect.left - content_w) / 2).max(0);
                let y0 = rect.top + ((rect.bottom - rect.top - s) / 2).max(0);
                draw_toolbar_icon(hdc, *button, x0, y0, s, pen);
                draw_text(
                    hdc,
                    gdi.fonts.tool,
                    color,
                    label,
                    RECT {
                        left: x0 + s + gap,
                        top: rect.top,
                        right: rect.right,
                        bottom: rect.bottom,
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
            }
            if copy_left > 0 && summarize_right > 0 {
                let sep_x = (summarize_right + copy_left) / 2;
                let half_h = scale(dpi, 8);
                draw_line(
                    hdc,
                    gdi.pens.border,
                    sep_x,
                    body_h / 2 - half_h,
                    sep_x,
                    body_h / 2 + half_h,
                );
            }
        }
        ToolbarMode::Busy(action) => {
            let s = scale(dpi, 13);
            let pad = scale(dpi, 14);
            let gap = scale(dpi, 6);
            let cy = body_h / 2;
            draw_spinner(
                hdc,
                gdi.pens.accent_thick,
                pad + s / 2,
                cy,
                (s / 2 - 1).max(2),
                spin,
            );
            let label = action.busy_label();
            let lw = text_width(hdc, gdi.fonts.tool, &label);
            let mut x = pad + s + gap;
            draw_text(
                hdc,
                gdi.fonts.tool,
                ACCENT,
                &label,
                RECT {
                    left: x,
                    top: 0,
                    right: x + lw + 2,
                    bottom: body_h,
                },
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            x += lw + gap;
            let sep_half = scale(dpi, 7);
            draw_line(hdc, gdi.pens.border, x, cy - sep_half, x, cy + sep_half);
            x += gap;
            draw_text(
                hdc,
                gdi.fonts.meta,
                MUTED,
                "可继续操作，结果见下方",
                RECT {
                    left: x,
                    top: 0,
                    right: width - pad,
                    bottom: body_h,
                },
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        ToolbarMode::CopyDone => {
            let s = scale(dpi, 13);
            let pad = scale(dpi, 14);
            let gap = scale(dpi, 6);
            let cy = body_h / 2;
            draw_check(hdc, gdi.pens.success, pad, cy - s / 2, s);
            let label = "已复制";
            let lw = text_width(hdc, gdi.fonts.tool, label);
            let mut x = pad + s + gap;
            draw_text(
                hdc,
                gdi.fonts.tool,
                SUCCESS,
                label,
                RECT {
                    left: x,
                    top: 0,
                    right: x + lw + 2,
                    bottom: body_h,
                },
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            x += lw + gap;
            let sep_half = scale(dpi, 7);
            draw_line(hdc, gdi.pens.border, x, cy - sep_half, x, cy + sep_half);
            x += gap;
            draw_text(
                hdc,
                gdi.fonts.meta,
                MUTED,
                "已复制到剪贴板，1.5 秒后恢复",
                RECT {
                    left: x,
                    top: 0,
                    right: width - pad,
                    bottom: body_h,
                },
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        ToolbarMode::TooLong => {
            draw_text(
                hdc,
                gdi.fonts.tool,
                DANGER_INK,
                "选区过长（上限 8000 字）",
                RECT {
                    left: scale(dpi, 10),
                    top: 0,
                    right: width - scale(dpi, 10),
                    bottom: body_h,
                },
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
        }
    }
}

unsafe fn paint_result(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let width = client.right;
    let height = client.bottom;
    RESULT.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let dpi = state.dpi;
        ensure_result_gdi(state, dpi);
        let Some(gdi) = state.gdi.as_ref() else {
            return;
        };
        let Some(card) = state.card.as_ref() else {
            return;
        };
        let mem = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, width.max(1), height.max(1));
        let old_bmp = SelectObject(mem, HGDIOBJ(bitmap.0));
        fill_rect(
            mem,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            gdi.brushes.surface,
        );
        draw_round(
            mem,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            scale(dpi, 14),
            gdi.brushes.surface,
            Some(gdi.pens.border),
        );

        let pad = scale(dpi, 14);
        let close_size = scale(dpi, 18);
        let close_rect = RECT {
            left: width - pad - close_size,
            top: scale(dpi, 7),
            right: width - pad,
            bottom: scale(dpi, 7) + close_size,
        };
        state.close_rect = close_rect;
        let link = card.link();
        let link_rect = link.map(|(label, _)| {
            let lw = text_width(mem, gdi.fonts.tool, label);
            let right = close_rect.left - scale(dpi, 8);
            RECT {
                left: right - lw,
                top: scale(dpi, 7),
                right,
                bottom: scale(dpi, 7) + close_size,
            }
        });
        state.link_rect = link_rect;
        state.link = link.map(|(_, action)| action);

        if let ResultCard::Answer { text, .. } = card {
            if state.layout.is_none() {
                let line_width = (width - pad * 2 - scale(dpi, 10)).max(1);
                state.layout = Some(build_layout(mem, gdi, text, line_width, dpi));
            }
        }

        let title_right = match (link_rect, close_rect.left) {
            (Some(rect), _) => rect.left - scale(dpi, 8),
            (None, close_left) => close_left - scale(dpi, 8),
        };
        match card {
            ResultCard::Loading(action) => {
                let s = scale(dpi, 13);
                let title = action.busy_label();
                let cy = scale(dpi, 18);
                draw_spinner(
                    mem,
                    gdi.pens.accent_thick,
                    pad + s / 2,
                    cy,
                    (s / 2 - 1).max(2),
                    state.spin,
                );
                draw_text(
                    mem,
                    gdi.fonts.title,
                    ACCENT,
                    &title,
                    RECT {
                        left: pad + s + scale(dpi, 6),
                        top: scale(dpi, 6),
                        right: title_right,
                        bottom: scale(dpi, 32),
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                draw_text(
                    mem,
                    gdi.fonts.meta,
                    MUTED,
                    "可继续操作，结果见下方",
                    RECT {
                        left: pad,
                        top: scale(dpi, 38),
                        right: width - pad,
                        bottom: height - scale(dpi, 8),
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
            ResultCard::Answer {
                action, streaming, ..
            } => {
                draw_text(
                    mem,
                    gdi.fonts.title,
                    TITLE,
                    action.label(),
                    RECT {
                        left: pad,
                        top: scale(dpi, 6),
                        right: title_right,
                        bottom: scale(dpi, 32),
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                if *streaming {
                    draw_text(
                        mem,
                        gdi.fonts.small,
                        MUTED,
                        "生成中…",
                        RECT {
                            left: title_right.saturating_sub(scale(dpi, 62)),
                            top: scale(dpi, 6),
                            right: title_right,
                            bottom: scale(dpi, 32),
                        },
                        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                }
                if let Some(layout) = state.layout.as_ref() {
                    let body_top = scale(dpi, 36);
                    let body_bottom = height - scale(dpi, 10);
                    let visible =
                        (((body_bottom - body_top) / layout.line_height.max(1)).max(1)) as usize;
                    let max_scroll = layout.lines.len().saturating_sub(visible);
                    let scroll = state.scroll.min(max_scroll);
                    state.scroll = scroll;
                    state.max_scroll = max_scroll;
                    let old_font = SelectObject(mem, HGDIOBJ(gdi.fonts.body.0));
                    SetTextColor(mem, TEXT);
                    SetBkMode(mem, TRANSPARENT);
                    let end_line = (scroll + visible).min(layout.lines.len());
                    for (offset, (start, end)) in layout.lines[scroll..end_line].iter().enumerate()
                    {
                        if start == end {
                            continue;
                        }
                        let y = body_top + offset as i32 * layout.line_height;
                        let _ = windows::Win32::Graphics::Gdi::TextOutW(
                            mem,
                            pad,
                            y,
                            &layout.utf16[*start..*end],
                        );
                    }
                    SelectObject(mem, old_font);
                    if max_scroll > 0 {
                        let track_left = width - scale(dpi, 10);
                        let track_right = width - scale(dpi, 5);
                        let track_h = (body_bottom - body_top).max(1);
                        draw_round(
                            mem,
                            RECT {
                                left: track_left,
                                top: body_top,
                                right: track_right,
                                bottom: body_bottom,
                            },
                            scale(dpi, 2),
                            gdi.brushes.surface3,
                            None,
                        );
                        let thumb_h = ((track_h as usize * visible / layout.lines.len().max(1))
                            .max(scale(dpi, 18) as usize))
                            as i32;
                        let spill = (track_h - thumb_h).max(0);
                        let thumb_top =
                            body_top + (spill as usize * scroll / max_scroll.max(1)) as i32;
                        draw_round(
                            mem,
                            RECT {
                                left: track_left,
                                top: thumb_top,
                                right: track_right,
                                bottom: thumb_top + thumb_h,
                            },
                            scale(dpi, 2),
                            gdi.brushes.thumb,
                            None,
                        );
                    }
                }
            }
            ResultCard::Error { action, message } => {
                draw_text(
                    mem,
                    gdi.fonts.title,
                    DANGER_INK,
                    &action.error_title(),
                    RECT {
                        left: pad,
                        top: scale(dpi, 6),
                        right: title_right,
                        bottom: scale(dpi, 32),
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                draw_text(
                    mem,
                    gdi.fonts.meta,
                    MUTED,
                    message,
                    RECT {
                        left: pad,
                        top: scale(dpi, 36),
                        right: width - pad,
                        bottom: height - scale(dpi, 8),
                    },
                    DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
            ResultCard::Unconfigured => {
                draw_text(
                    mem,
                    gdi.fonts.title,
                    WARN,
                    "尚未配置 AI",
                    RECT {
                        left: pad,
                        top: scale(dpi, 6),
                        right: title_right,
                        bottom: scale(dpi, 32),
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                draw_text(
                    mem,
                    gdi.fonts.meta,
                    MUTED,
                    "填写接口地址、模型和密钥后可用",
                    RECT {
                        left: pad,
                        top: scale(dpi, 36),
                        right: width - pad,
                        bottom: height - scale(dpi, 8),
                    },
                    DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
            ResultCard::CopyError { message } => {
                draw_text(
                    mem,
                    gdi.fonts.title,
                    DANGER_INK,
                    "复制失败",
                    RECT {
                        left: pad,
                        top: scale(dpi, 6),
                        right: title_right,
                        bottom: scale(dpi, 32),
                    },
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                draw_text(
                    mem,
                    gdi.fonts.meta,
                    MUTED,
                    message,
                    RECT {
                        left: pad,
                        top: scale(dpi, 36),
                        right: width - pad,
                        bottom: height - scale(dpi, 8),
                    },
                    DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
        }

        if let Some((label, _)) = link {
            if let Some(rect) = link_rect {
                draw_text(
                    mem,
                    gdi.fonts.tool,
                    ACCENT,
                    label,
                    rect,
                    DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_NOPREFIX,
                );
            }
        }

        // 关闭 ×
        let inset = scale(dpi, 5);
        let cross = RECT {
            left: close_rect.left + inset,
            top: close_rect.top + inset,
            right: close_rect.right - inset,
            bottom: close_rect.bottom - inset,
        };
        draw_line(
            mem,
            gdi.pens.muted,
            cross.left,
            cross.top,
            cross.right,
            cross.bottom,
        );
        draw_line(
            mem,
            gdi.pens.muted,
            cross.right,
            cross.top,
            cross.left,
            cross.bottom,
        );

        let _ = BitBlt(hdc, 0, 0, width, height, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem);
    });
    let _ = EndPaint(hwnd, &ps);
}

fn build_layout(hdc: HDC, gdi: &Gdi, text: &str, width: i32, dpi: u32) -> BodyLayout {
    let line_height = unsafe {
        let old = SelectObject(hdc, HGDIOBJ(gdi.fonts.body.0));
        let mut tm = TEXTMETRICW::default();
        let _ = GetTextMetricsW(hdc, &mut tm);
        SelectObject(hdc, old);
        (tm.tmHeight + scale(dpi, 3)).max(1)
    };
    let cleaned = text.replace('\r', "");
    let mut utf16: Vec<u16> = cleaned.encode_utf16().collect();
    if utf16.is_empty() {
        utf16.push(' ' as u16);
    }
    let mut lines: Vec<(usize, usize)> = Vec::new();
    unsafe {
        let old = SelectObject(hdc, HGDIOBJ(gdi.fonts.body.0));
        let mut para_start = 0usize;
        let mut i = 0usize;
        while i <= utf16.len() {
            if i == utf16.len() || utf16[i] == 10 {
                if i == para_start {
                    lines.push((para_start, para_start));
                } else {
                    wrap_paragraph(hdc, &utf16, para_start, i, width, &mut lines);
                }
                para_start = i + 1;
            }
            i += 1;
        }
        SelectObject(hdc, old);
    }
    BodyLayout {
        utf16,
        lines,
        line_height,
    }
}

unsafe fn wrap_paragraph(
    hdc: HDC,
    utf16: &[u16],
    start: usize,
    end: usize,
    width: i32,
    lines: &mut Vec<(usize, usize)>,
) {
    let mut pos = start;
    while pos < end {
        let remaining = end - pos;
        let mut fit = 0i32;
        let mut size = SIZE::default();
        let _ = GetTextExtentExPointW(
            hdc,
            PCWSTR(utf16[pos..end].as_ptr()),
            remaining as i32,
            width,
            Some(&mut fit),
            None,
            &mut size,
        );
        let mut take = if fit <= 0 { 1 } else { fit as usize };
        take = take.min(remaining);
        if take < remaining {
            if let Some(space) = utf16[pos..pos + take].iter().rposition(|&c| c == 32u16) {
                if space > 0 && space + 1 > take / 3 {
                    take = space + 1;
                }
            }
            if take > 0 && (0xD800..=0xDBFF).contains(&utf16[pos + take - 1]) {
                take = take.saturating_sub(1).max(1);
            }
        }
        lines.push((pos, pos + take));
        pos += take;
    }
}

fn apply_toolbar_region(hwnd: HWND, width: i32, height: i32, dpi: u32) {
    if width <= 0 || height <= 0 {
        return;
    }
    unsafe {
        let radius = scale(dpi, 14);
        let body_h = scale(dpi, TOOLBAR_BODY_HEIGHT);
        let body = CreateRoundRectRgn(0, 0, width + 1, body_h + 1, radius * 2, radius * 2);
        if body.0.is_null() {
            return;
        }
        let half = scale(dpi, 5);
        let cx = width / 2;
        let points = [
            POINT {
                x: cx - half,
                y: body_h - 1,
            },
            POINT {
                x: cx + half,
                y: body_h - 1,
            },
            POINT {
                x: cx,
                y: body_h + scale(dpi, TOOLBAR_CARET_HEIGHT) - 1,
            },
        ];
        let caret = CreatePolygonRgn(&points, ALTERNATE);
        if !caret.0.is_null() {
            let _ = CombineRgn(Some(body), Some(body), Some(caret), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(caret.0));
        }
        let result = SetWindowRgn(hwnd, Some(body), true);
        if result == 0 {
            let _ = DeleteObject(HGDIOBJ(body.0));
        }
    }
}

fn apply_result_region(hwnd: HWND, width: i32, height: i32, dpi: u32) {
    if width <= 0 || height <= 0 {
        return;
    }
    unsafe {
        let radius = scale(dpi, 14);
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2);
        if region.0.is_null() {
            return;
        }
        let result = SetWindowRgn(hwnd, Some(region), true);
        if result == 0 {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
    }
}
