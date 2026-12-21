//! 原生快窗（GDI 自绘，20px 圆角）：QW-1 加载动画与 QW-3 失败兜底（重试 / 查看日志 / 退出）。
use std::cell::RefCell;
use std::ptr;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint,
    FillRect, GetDC, GetStockObject, InvalidateRect, LineTo, MoveToEx, Polygon, ReleaseDC,
    RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, NULL_BRUSH,
    NULL_PEN, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, KillTimer, SendMessageW,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, HTCAPTION, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WM_CLOSE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_NCLBUTTONDOWN, WM_PAINT, WM_SIZE, WM_TIMER,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::core::layout::{self, Rect};
use crate::events::{push_event, Event};
use crate::platform::win;

const ICON_BYTES: &[u8] = include_bytes!("../../assets/icon.ico");
const KEYS: [&str; 3] = ["Ctrl", "Shift", "Space"];
const LOADING_TITLE: &str = "正在唤醒面板";
const LOADING_HINT: &str = "首帧由原生壳绘制，内容随后接续";
const ERROR_TITLE: &str = "面板内容未能加载";
const ERROR_BODY: &str = "WebView2 子进程超时或初始化失败。托盘与热键仍然可用。";
const LINK_LOG: &str = "查看日志";
const BUTTON_RETRY: &str = "重试";
const BUTTON_QUIT: &str = "退出 FloatLite";
const STATUS_UNAVAILABLE: &str = "面板不可用";
const STATUS_TRAY: &str = "托盘菜单可用";

const SPINNER_MS: u32 = 70;
const TIMER_SPIN: usize = 1;

/// COLORREF 为 0x00BBGGRR，数值与 frontend/design/tokens.css 的瓷白松石保持一致。
const CANVAS: COLORREF = COLORREF(0xEDF1EE);
const SURFACE: COLORREF = COLORREF(0xFFFFFF);
const TITLEBAR: COLORREF = COLORREF(0xFBFCFB);
const SURFACE3: COLORREF = COLORREF(0xE9EEE8);
const TEXT: COLORREF = COLORREF(0x20231B);
const MUTED: COLORREF = COLORREF(0x72776B);
const ACCENT: COLORREF = COLORREF(0x6B7C0E);
const BORDER: COLORREF = COLORREF(0xD7DDD7);
const BORDER_STRONG: COLORREF = COLORREF(0xC5CBC3);
const DANGER: COLORREF = COLORREF(0x2D45C2);
const DANGER_INK: COLORREF = COLORREF(0x23358E);
const DANGER_MUTED: COLORREF = COLORREF(0x606A8B);
const DANGER_ALERT: COLORREF = COLORREF(0xE9EEFB);

fn px(dpi: u32, logical: f32) -> i32 {
    (logical * dpi.max(96) as f32 / 96.0).round() as i32
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Loading,
    Error,
}

struct Fonts {
    heading: HFONT,
    wordmark: HFONT,
    body: HFONT,
    strong: HFONT,
    button: HFONT,
    small: HFONT,
    link: HFONT,
    kbd: HFONT,
}

impl Fonts {
    fn all(&self) -> [HFONT; 8] {
        [
            self.heading,
            self.wordmark,
            self.body,
            self.strong,
            self.button,
            self.small,
            self.link,
            self.kbd,
        ]
    }
}

struct Pens {
    border: HPEN,
    border_strong: HPEN,
    accent: HPEN,
    muted: HPEN,
    danger: HPEN,
}

struct Brushes {
    canvas: HBRUSH,
    surface: HBRUSH,
    titlebar: HBRUSH,
    surface3: HBRUSH,
    accent: HBRUSH,
    white: HBRUSH,
    border: HBRUSH,
    danger: HBRUSH,
    danger_alert: HBRUSH,
}

impl Brushes {
    fn all(&self) -> [HBRUSH; 9] {
        [
            self.canvas,
            self.surface,
            self.titlebar,
            self.surface3,
            self.accent,
            self.white,
            self.border,
            self.danger,
            self.danger_alert,
        ]
    }
}

struct QuickState {
    hwnd: HWND,
    dpi: u32,
    status: Status,
    phase: f32,
    /// 只在快窗显示期间持有 GDI 字体/画笔/画刷；隐藏即释放，避免常驻壳残留字体缓存。
    gdi: Option<Gdi>,
}

struct Gdi {
    fonts: Fonts,
    pens: Pens,
    brushes: Brushes,
}

thread_local! {
    static QUICK: RefCell<Option<QuickState>> = const { RefCell::new(None) };
}

/// 壳持有的原生快窗：首帧由 Rust 直接绘制（QW-1），失败态也在原生层兜底（QW-3）。
/// 不承载聊天输入；输入随 WebView2 内容层接入（002 补充设计的 QW-1/QW-2）。
pub(crate) struct QuickWindow {
    hwnd: HWND,
}

impl QuickWindow {
    pub(crate) fn create(hinstance: HINSTANCE) -> Result<Self, String> {
        unsafe { create_inner(hinstance) }
    }

    /// 按物理像素矩形定位、置顶并显示；同一矩形与 WebView 面板接续，避免跳动。
    pub(crate) fn show_at(&self, rect: Rect, dpi: u32) {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        unsafe {
            QUICK.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    ensure_gdi(state, dpi);
                    state.phase = 0.0;
                }
            });
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            apply_round_region(self.hwnd, width, height, dpi);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let loading = QUICK.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|state| state.status == Status::Loading)
                    .unwrap_or(false)
            });
            if loading {
                let _ = SetTimer(Some(self.hwnd), TIMER_SPIN, SPINNER_MS, None);
            }
            invalidate_all(self.hwnd);
        }
    }

    pub(crate) fn hide(&self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_SPIN);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        QUICK.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                release_gdi(state);
            }
        });
    }

    pub(crate) fn set_loading(&self) {
        set_status(self.hwnd, Status::Loading);
    }

    pub(crate) fn set_error(&self) {
        set_status(self.hwnd, Status::Error);
    }
}

impl Drop for QuickWindow {
    fn drop(&mut self) {
        let state = QUICK.with(|cell| cell.borrow_mut().take());
        if let Some(state) = state {
            unsafe {
                let _ = KillTimer(Some(state.hwnd), TIMER_SPIN);
                let _ = DestroyWindow(state.hwnd);
            }
            if let Some(gdi) = state.gdi {
                unsafe { delete_gdi(&gdi) };
            }
        }
    }
}

unsafe fn create_inner(hinstance: HINSTANCE) -> Result<QuickWindow, String> {
    let icon = win::load_icon(ICON_BYTES);
    win::register_class(
        "FloatLiteQuick",
        Some(wndproc),
        icon.unwrap_or(windows::Win32::UI::WindowsAndMessaging::HICON(
            ptr::null_mut(),
        )),
        hinstance,
    )?;
    let class = win::wide("FloatLiteQuick");
    let title = win::wide("FloatLite");
    let dpi = GetDpiForSystem().max(96);
    let width = px(dpi, layout::PANEL_WIDTH as f32);
    let height = px(dpi, layout::PANEL_HEIGHT as f32);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_POPUP,
        0,
        0,
        width,
        height,
        None,
        None,
        Some(hinstance),
        None,
    )
    .map_err(|err| format!("创建快窗失败：{err}"))?;

    let state = QuickState {
        hwnd,
        dpi,
        status: Status::Loading,
        phase: 0.0,
        gdi: None,
    };
    QUICK.with(|cell| *cell.borrow_mut() = Some(state));
    Ok(QuickWindow { hwnd })
}

fn build_fonts(dpi: u32) -> Fonts {
    let body_face = win::wide("Microsoft YaHei UI");
    let display_face = win::wide("SimSun");
    let mono_face = win::wide("Consolas");
    unsafe {
        Fonts {
            heading: make_font(dpi, 16.0, 700, &display_face),
            wordmark: make_font(dpi, 14.0, 700, &display_face),
            body: make_font(dpi, 11.0, 400, &body_face),
            strong: make_font(dpi, 11.5, 600, &body_face),
            button: make_font(dpi, 13.0, 600, &body_face),
            small: make_font(dpi, 10.5, 400, &body_face),
            link: make_font(dpi, 10.5, 600, &body_face),
            kbd: make_font(dpi, 9.5, 400, &mono_face),
        }
    }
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

fn build_pens(dpi: u32) -> Pens {
    let width = px(dpi, 1.0).max(1);
    unsafe {
        Pens {
            border: CreatePen(PS_SOLID, width, BORDER),
            border_strong: CreatePen(PS_SOLID, width, BORDER_STRONG),
            accent: CreatePen(PS_SOLID, width, ACCENT),
            muted: CreatePen(PS_SOLID, width, MUTED),
            danger: CreatePen(PS_SOLID, width, DANGER),
        }
    }
}

fn build_brushes() -> Brushes {
    unsafe {
        Brushes {
            canvas: CreateSolidBrush(CANVAS),
            surface: CreateSolidBrush(SURFACE),
            titlebar: CreateSolidBrush(TITLEBAR),
            surface3: CreateSolidBrush(SURFACE3),
            accent: CreateSolidBrush(ACCENT),
            white: CreateSolidBrush(COLORREF(0xFFFFFF)),
            border: CreateSolidBrush(BORDER),
            danger: CreateSolidBrush(DANGER),
            danger_alert: CreateSolidBrush(DANGER_ALERT),
        }
    }
}

unsafe fn delete_gdi(gdi: &Gdi) {
    for font in gdi.fonts.all() {
        let _ = DeleteObject(HGDIOBJ(font.0));
    }
    for pen in [
        gdi.pens.border,
        gdi.pens.border_strong,
        gdi.pens.accent,
        gdi.pens.muted,
        gdi.pens.danger,
    ] {
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
    for brush in gdi.brushes.all() {
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn release_gdi(state: &mut QuickState) {
    if let Some(gdi) = state.gdi.take() {
        unsafe {
            delete_gdi(&gdi);
        }
    }
}

fn ensure_gdi(state: &mut QuickState, dpi: u32) {
    let dpi = dpi.max(96);
    if state.dpi == dpi && state.gdi.is_some() {
        return;
    }
    release_gdi(state);
    state.dpi = dpi;
    state.gdi = Some(Gdi {
        fonts: build_fonts(dpi),
        pens: build_pens(dpi),
        brushes: build_brushes(),
    });
}

fn set_status(hwnd: HWND, status: Status) {
    QUICK.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.status = status;
            if status == Status::Loading {
                state.phase = 0.0;
            }
        }
    });
    unsafe {
        match status {
            Status::Loading => {
                let _ = SetTimer(Some(hwnd), TIMER_SPIN, SPINNER_MS, None);
            }
            Status::Error => {
                let _ = KillTimer(Some(hwnd), TIMER_SPIN);
            }
        }
        invalidate_all(hwnd);
    }
}

unsafe fn invalidate_all(hwnd: HWND) {
    let _ = InvalidateRect(Some(hwnd), None, true);
}

fn apply_round_region(hwnd: HWND, width: i32, height: i32, dpi: u32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let radius = px(dpi, 20.0);
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2);
        if !region.0.is_null() {
            let _ = SetWindowRgn(hwnd, Some(region), true);
        }
    }
}

fn state_label(status: Status) -> &'static str {
    match status {
        Status::Loading => "唤醒中",
        Status::Error => "不可用",
    }
}

fn status_label(status: Status) -> &'static str {
    match status {
        Status::Loading => "原生快窗",
        Status::Error => STATUS_UNAVAILABLE,
    }
}

struct Layout {
    titlebar_h: i32,
    statusbar_h: i32,
    close: RECT,
    mark: RECT,
    wordmark: RECT,
    state_dot: RECT,
    state_text: RECT,
    mark_lg: RECT,
    heading: RECT,
    hint: RECT,
    spinner: RECT,
    alert: RECT,
    alert_icon: RECT,
    alert_title: RECT,
    alert_body: RECT,
    link_retry: RECT,
    link_log: RECT,
    btn_quit: RECT,
    btn_retry: RECT,
    status_dot: RECT,
    status_text: RECT,
    status_right: RECT,
    kbd: [RECT; 4],
}

unsafe fn layout(hdc: HDC, status: Status, dpi: u32, gdi: &Gdi, width: i32, height: i32) -> Layout {
    let titlebar_h = px(dpi, 44.0);
    let statusbar_h = px(dpi, 28.0);
    let pad14 = px(dpi, 14.0);
    let pad8 = px(dpi, 8.0);

    let mark_size = px(dpi, 22.0);
    let mark = RECT {
        left: pad14,
        top: (titlebar_h - mark_size) / 2,
        right: pad14 + mark_size,
        bottom: (titlebar_h - mark_size) / 2 + mark_size,
    };
    let wordmark_w = text_width(hdc, gdi.fonts.wordmark, "FloatLite");
    let wordmark = RECT {
        left: mark.right + pad8,
        top: 0,
        right: mark.right + pad8 + wordmark_w + 1,
        bottom: titlebar_h,
    };
    let dot_s = px(dpi, 6.0);
    let state_left = wordmark.right + pad8 + px(dpi, 1.0);
    let state_dot = RECT {
        left: state_left,
        top: (titlebar_h - dot_s) / 2,
        right: state_left + dot_s,
        bottom: (titlebar_h - dot_s) / 2 + dot_s,
    };
    let state_w = text_width(hdc, gdi.fonts.small, state_label(status));
    let state_text = RECT {
        left: state_dot.right + px(dpi, 5.0),
        top: 0,
        right: state_dot.right + px(dpi, 5.0) + state_w + 1,
        bottom: titlebar_h,
    };
    let close_size = px(dpi, 30.0);
    let close_right = width - pad8;
    let close = RECT {
        left: close_right - close_size,
        top: (titlebar_h - close_size) / 2,
        right: close_right,
        bottom: (titlebar_h - close_size) / 2 + close_size,
    };

    let view_top = titlebar_h;
    let view_bottom = height - statusbar_h;
    let view_h = view_bottom - view_top;
    let center_x = width / 2;
    let gap12 = px(dpi, 12.0);
    let gap16 = px(dpi, 16.0);

    let mark_lg_size = px(dpi, 56.0);
    let heading_h = px(dpi, 23.0);
    let hint_h = px(dpi, 18.0);
    let spinner_s = px(dpi, 14.0);
    let loading_total = mark_lg_size + gap12 + heading_h + gap12 + hint_h + gap16 + spinner_s;
    let loading_y = view_top + (view_h - loading_total) / 2;
    let mark_lg = RECT {
        left: center_x - mark_lg_size / 2,
        top: loading_y,
        right: center_x - mark_lg_size / 2 + mark_lg_size,
        bottom: loading_y + mark_lg_size,
    };
    let heading = RECT {
        left: 0,
        top: mark_lg.bottom + gap12,
        right: width,
        bottom: mark_lg.bottom + gap12 + heading_h,
    };
    let hint = RECT {
        left: 0,
        top: heading.bottom + gap12,
        right: width,
        bottom: heading.bottom + gap12 + hint_h,
    };
    let spinner = RECT {
        left: center_x - spinner_s / 2,
        top: hint.bottom + gap16,
        right: center_x - spinner_s / 2 + spinner_s,
        bottom: hint.bottom + gap16 + spinner_s,
    };

    // QW-3 失败兜底：alert + 右对齐按钮，全部留在原生层。
    let alert_x = px(dpi, 22.0);
    let alert_w = width - alert_x * 2;
    let pad_h = px(dpi, 12.0);
    let pad_v = px(dpi, 10.0);
    let icon_s = px(dpi, 15.0);
    let gap9 = px(dpi, 9.0);
    let main_x = alert_x + pad_h + icon_s + gap9;
    let main_w = alert_x + alert_w - pad_h - main_x;
    let title_h = px(dpi, 17.0);
    let body_h = wrap_height(hdc, gdi.fonts.body, ERROR_BODY, main_w);
    let link_h = px(dpi, 15.0);
    let content_h = title_h + px(dpi, 1.0) + body_h + px(dpi, 4.0) + link_h;
    let alert_h = pad_v * 2 + content_h.max(icon_s);
    let btn_h = px(dpi, 38.0);
    let gap14 = px(dpi, 14.0);
    let total = alert_h + gap14 + btn_h;
    let y0 = view_top + (view_h - total) / 2;
    let alert = RECT {
        left: alert_x,
        top: y0,
        right: alert_x + alert_w,
        bottom: y0 + alert_h,
    };
    let alert_icon = RECT {
        left: alert_x + pad_h,
        top: y0 + pad_v + px(dpi, 1.0),
        right: alert_x + pad_h + icon_s,
        bottom: y0 + pad_v + px(dpi, 1.0) + icon_s,
    };
    let alert_title = RECT {
        left: main_x,
        top: y0 + pad_v,
        right: main_x + main_w,
        bottom: y0 + pad_v + title_h,
    };
    let alert_body = RECT {
        left: main_x,
        top: alert_title.bottom + px(dpi, 1.0),
        right: main_x + main_w,
        bottom: alert_title.bottom + px(dpi, 1.0) + body_h,
    };
    let link_top = alert_body.bottom + px(dpi, 4.0);
    let link_retry_w = text_width(hdc, gdi.fonts.link, BUTTON_RETRY);
    let link_log_w = text_width(hdc, gdi.fonts.link, LINK_LOG);
    let link_retry = RECT {
        left: main_x,
        top: link_top,
        right: main_x + link_retry_w,
        bottom: link_top + link_h,
    };
    let link_log = RECT {
        left: link_retry.right + px(dpi, 10.0),
        top: link_top,
        right: link_retry.right + px(dpi, 10.0) + link_log_w,
        bottom: link_top + link_h,
    };
    let btn_y = alert.bottom + gap14;
    let btn_pad = px(dpi, 16.0);
    let min_btn = px(dpi, 88.0);
    let retry_w = min_btn.max(text_width(hdc, gdi.fonts.button, BUTTON_RETRY) + btn_pad * 2);
    let quit_w = min_btn.max(text_width(hdc, gdi.fonts.button, BUTTON_QUIT) + btn_pad * 2);
    let btn_right = width - alert_x;
    let btn_retry = RECT {
        left: btn_right - retry_w,
        top: btn_y,
        right: btn_right,
        bottom: btn_y + btn_h,
    };
    let btn_quit = RECT {
        left: btn_retry.left - px(dpi, 8.0) - quit_w,
        top: btn_y,
        right: btn_retry.left - px(dpi, 8.0),
        bottom: btn_y + btn_h,
    };

    let status_top = height - statusbar_h;
    let status_dot = RECT {
        left: pad14,
        top: status_top + (statusbar_h - dot_s) / 2,
        right: pad14 + dot_s,
        bottom: status_top + (statusbar_h - dot_s) / 2 + dot_s,
    };
    let status_w = text_width(hdc, gdi.fonts.small, status_label(status));
    let status_text = RECT {
        left: status_dot.right + px(dpi, 6.0),
        top: status_top,
        right: status_dot.right + px(dpi, 6.0) + status_w + 1,
        bottom: height,
    };
    let mut kbd = [RECT::default(); 4];
    let status_right = match status {
        Status::Loading => {
            let h = px(dpi, 20.0);
            let gap = px(dpi, 4.0);
            let mut widths = [0i32; 3];
            let mut total = 0;
            for (index, key) in KEYS.iter().enumerate() {
                widths[index] =
                    px(dpi, 20.0).max(text_width(hdc, gdi.fonts.kbd, key) + px(dpi, 12.0));
                total += widths[index];
                if index > 0 {
                    total += gap;
                }
            }
            let mut x = width - pad14 - total;
            let y = status_top + (statusbar_h - h) / 2;
            for index in 0..3 {
                kbd[index] = RECT {
                    left: x,
                    top: y,
                    right: x + widths[index],
                    bottom: y + h,
                };
                x += widths[index] + gap;
            }
            RECT {
                left: width - pad14 - total,
                top: status_top,
                right: width - pad14,
                bottom: height,
            }
        }
        Status::Error => {
            let w = text_width(hdc, gdi.fonts.small, STATUS_TRAY);
            RECT {
                left: width - pad14 - w,
                top: status_top,
                right: width - pad14,
                bottom: height,
            }
        }
    };

    Layout {
        titlebar_h,
        statusbar_h,
        close,
        mark,
        wordmark,
        state_dot,
        state_text,
        mark_lg,
        heading,
        hint,
        spinner,
        alert,
        alert_icon,
        alert_title,
        alert_body,
        link_retry,
        link_log,
        btn_quit,
        btn_retry,
        status_dot,
        status_text,
        status_right,
        kbd,
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let width = client.right;
    let height = client.bottom;
    QUICK.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let fallback_dpi = GetDpiForWindow(hwnd).max(96);
        ensure_gdi(state, fallback_dpi);
        let status = state.status;
        let phase = state.phase;
        let dpi = state.dpi;
        let Some(gdi) = state.gdi.as_ref() else {
            return;
        };
        let mem = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, width, height);
        let old_bmp = SelectObject(mem, HGDIOBJ(bitmap.0));

        fill_rect(
            mem,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            gdi.brushes.canvas,
        );
        let l = layout(mem, status, dpi, gdi, width, height);

        // 标题栏（44 逻辑像素，与 WebView 标题栏同高）。
        fill_rect(
            mem,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: l.titlebar_h,
            },
            gdi.brushes.titlebar,
        );
        fill_rect(
            mem,
            RECT {
                left: 0,
                top: l.titlebar_h - 1,
                right: width,
                bottom: l.titlebar_h,
            },
            gdi.brushes.border,
        );
        draw_mark(mem, l.mark, px(dpi, 8.0), gdi);
        draw_text(
            mem,
            gdi.fonts.wordmark,
            TEXT,
            "FloatLite",
            l.wordmark,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let dot_brush = match status {
            Status::Loading => gdi.brushes.accent,
            Status::Error => gdi.brushes.danger,
        };
        fill_ellipse(mem, l.state_dot, dot_brush, GetStockObject(NULL_PEN));
        draw_text(
            mem,
            gdi.fonts.small,
            MUTED,
            state_label(status),
            l.state_text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        draw_close(mem, l.close, gdi, dpi);

        match status {
            Status::Loading => draw_loading(mem, &l, gdi, dpi, phase),
            Status::Error => draw_error(mem, &l, gdi, dpi),
        }

        // 状态栏。
        let status_top = height - l.statusbar_h;
        fill_rect(
            mem,
            RECT {
                left: 0,
                top: status_top,
                right: width,
                bottom: height,
            },
            gdi.brushes.surface,
        );
        fill_rect(
            mem,
            RECT {
                left: 0,
                top: status_top,
                right: width,
                bottom: status_top + 1,
            },
            gdi.brushes.border,
        );
        fill_ellipse(mem, l.status_dot, dot_brush, GetStockObject(NULL_PEN));
        draw_text(
            mem,
            gdi.fonts.small,
            MUTED,
            status_label(status),
            l.status_text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if status == Status::Loading {
            for (index, key) in KEYS.iter().enumerate() {
                draw_round(
                    mem,
                    l.kbd[index],
                    px(dpi, 6.0),
                    gdi.brushes.surface,
                    Some(gdi.pens.border),
                );
                draw_text(
                    mem,
                    gdi.fonts.kbd,
                    MUTED,
                    key,
                    l.kbd[index],
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        } else {
            draw_text(
                mem,
                gdi.fonts.small,
                MUTED,
                STATUS_TRAY,
                l.status_right,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        draw_round_outline(
            mem,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            px(dpi, 20.0),
            gdi.pens.border,
        );

        let _ = BitBlt(hdc, 0, 0, width, height, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem);
    });
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn draw_loading(hdc: HDC, l: &Layout, gdi: &Gdi, dpi: u32, phase: f32) {
    draw_mark(hdc, l.mark_lg, px(dpi, 16.0), gdi);
    draw_text(
        hdc,
        gdi.fonts.heading,
        TEXT,
        LOADING_TITLE,
        l.heading,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    draw_text(
        hdc,
        gdi.fonts.small,
        MUTED,
        LOADING_HINT,
        l.hint,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    draw_spinner(hdc, l.spinner, gdi, phase);
}

unsafe fn draw_error(hdc: HDC, l: &Layout, gdi: &Gdi, dpi: u32) {
    draw_round(hdc, l.alert, px(dpi, 12.0), gdi.brushes.danger_alert, None);
    let icon = l.alert_icon;
    let icon_scale = (icon.right - icon.left) as f32 / 24.0;
    let cx = (icon.left + icon.right) as f32 / 2.0;
    let cy = (icon.top + icon.bottom) as f32 / 2.0;
    let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let old_pen = SelectObject(hdc, HGDIOBJ(gdi.pens.danger.0));
    let _ = Ellipse(hdc, icon.left, icon.top, icon.right, icon.bottom);
    let _ = MoveToEx(
        hdc,
        cx.round() as i32,
        (cy + (7.5 - 12.0) * icon_scale).round() as i32,
        None,
    );
    let _ = LineTo(
        hdc,
        cx.round() as i32,
        (cy + (13.0 - 12.0) * icon_scale).round() as i32,
    );
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    let dot_radius = (icon_scale * 0.9).max(1.0);
    let dot_cy = cy + (16.5 - 12.0) * icon_scale;
    fill_ellipse(
        hdc,
        RECT {
            left: (cx - dot_radius).round() as i32,
            top: (dot_cy - dot_radius).round() as i32,
            right: (cx + dot_radius).round() as i32 + 1,
            bottom: (dot_cy + dot_radius).round() as i32 + 1,
        },
        gdi.brushes.danger,
        GetStockObject(NULL_PEN),
    );
    draw_text(
        hdc,
        gdi.fonts.strong,
        DANGER_INK,
        ERROR_TITLE,
        l.alert_title,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    draw_text(
        hdc,
        gdi.fonts.body,
        DANGER_MUTED,
        ERROR_BODY,
        l.alert_body,
        DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
    );
    draw_text(
        hdc,
        gdi.fonts.link,
        DANGER,
        BUTTON_RETRY,
        l.link_retry,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    draw_text(
        hdc,
        gdi.fonts.link,
        DANGER,
        LINK_LOG,
        l.link_log,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    draw_round(
        hdc,
        l.btn_quit,
        px(dpi, 12.0),
        gdi.brushes.surface,
        Some(gdi.pens.border_strong),
    );
    draw_text(
        hdc,
        gdi.fonts.button,
        TEXT,
        BUTTON_QUIT,
        l.btn_quit,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    draw_round(hdc, l.btn_retry, px(dpi, 12.0), gdi.brushes.accent, None);
    draw_text(
        hdc,
        gdi.fonts.button,
        SURFACE,
        BUTTON_RETRY,
        l.btn_retry,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

unsafe fn draw_spinner(hdc: HDC, rect: RECT, _gdi: &Gdi, phase: f32) {
    let size = (rect.right - rect.left) as f32;
    let cx = (rect.left + rect.right) as f32 / 2.0;
    let cy = (rect.top + rect.bottom) as f32 / 2.0;
    let ring = size * 0.40;
    let dot = (size * 0.115).max(1.0);
    let count = 8;
    for index in 0..count {
        let t = index as f32 / (count - 1) as f32;
        let color = mix(ACCENT, SURFACE3, t);
        let angle = phase - index as f32 * (std::f32::consts::TAU / count as f32);
        let x = cx + ring * angle.cos();
        let y = cy + ring * angle.sin();
        let brush = CreateSolidBrush(color);
        fill_ellipse(
            hdc,
            RECT {
                left: (x - dot).round() as i32,
                top: (y - dot).round() as i32,
                right: (x + dot).round() as i32 + 1,
                bottom: (y + dot).round() as i32 + 1,
            },
            brush,
            GetStockObject(NULL_PEN),
        );
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn mix(a: COLORREF, b: COLORREF, t: f32) -> COLORREF {
    let channel = |color: COLORREF, shift: u32| ((color.0 >> shift) & 0xFF) as f32;
    let mix_channel = |shift: u32| {
        ((channel(a, shift) * (1.0 - t) + channel(b, shift) * t).round() as u32) << shift
    };
    COLORREF(mix_channel(0) | mix_channel(8) | mix_channel(16))
}

unsafe fn draw_mark(hdc: HDC, rect: RECT, radius: i32, gdi: &Gdi) {
    draw_round(hdc, rect, radius, gdi.brushes.accent, None);
    let scale = (rect.right - rect.left) as f32 / 24.0;
    let x = rect.left as f32;
    let y = rect.top as f32;
    let points = [
        POINT {
            x: (x + 4.0 * scale).round() as i32,
            y: (y + 4.0 * scale).round() as i32,
        },
        POINT {
            x: (x + 20.0 * scale).round() as i32,
            y: (y + 4.0 * scale).round() as i32,
        },
        POINT {
            x: (x + 20.0 * scale).round() as i32,
            y: (y + 16.5 * scale).round() as i32,
        },
        POINT {
            x: (x + 11.4 * scale).round() as i32,
            y: (y + 16.5 * scale).round() as i32,
        },
        POINT {
            x: (x + 7.0 * scale).round() as i32,
            y: (y + 20.5 * scale).round() as i32,
        },
        POINT {
            x: (x + 7.0 * scale).round() as i32,
            y: (y + 16.5 * scale).round() as i32,
        },
        POINT {
            x: (x + 4.0 * scale).round() as i32,
            y: (y + 16.5 * scale).round() as i32,
        },
    ];
    let old_brush = SelectObject(hdc, HGDIOBJ(gdi.brushes.white.0));
    let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    let _ = Polygon(hdc, &points);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
}

unsafe fn draw_close(hdc: HDC, close: RECT, gdi: &Gdi, dpi: u32) {
    let size = px(dpi, 16.0);
    let x = close.left + (close.right - close.left - size) / 2;
    let y = close.top + (close.bottom - close.top - size) / 2;
    let scale = size as f32 / 24.0;
    let x1 = (x as f32 + 6.0 * scale).round() as i32;
    let x2 = (x as f32 + 18.0 * scale).round() as i32;
    let y1 = (y as f32 + 6.0 * scale).round() as i32;
    let y2 = (y as f32 + 18.0 * scale).round() as i32;
    let old_pen = SelectObject(hdc, HGDIOBJ(gdi.pens.muted.0));
    for (ax, ay, bx, by) in [(x1, y1, x2, y2), (x2, y1, x1, y2)] {
        let _ = MoveToEx(hdc, ax, ay, None);
        let _ = LineTo(hdc, bx, by);
    }
    SelectObject(hdc, old_pen);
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

fn wrap_height(hdc: HDC, font: HFONT, text: &str, width: i32) -> i32 {
    unsafe {
        let old = SelectObject(hdc, HGDIOBJ(font.0));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 0,
        };
        DrawTextW(
            hdc,
            &mut wide,
            &mut rect,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
        rect.bottom - rect.top
    }
}

unsafe fn fill_rect(hdc: HDC, rect: RECT, brush: HBRUSH) {
    FillRect(hdc, &rect, brush);
}

unsafe fn fill_ellipse(hdc: HDC, rect: RECT, brush: HBRUSH, pen: HGDIOBJ) {
    let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
    let old_pen = SelectObject(hdc, pen);
    let _ = Ellipse(hdc, rect.left, rect.top, rect.right, rect.bottom);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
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

unsafe fn draw_round_outline(hdc: HDC, rect: RECT, radius: i32, pen: HPEN) {
    let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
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

fn contains(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClickAction {
    None,
    Close,
    Drag,
    Retry,
    OpenLog,
    Quit,
}

unsafe fn click_action(hwnd: HWND, x: i32, y: i32) -> ClickAction {
    QUICK.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return ClickAction::None;
        };
        let dpi = GetDpiForWindow(hwnd).max(96);
        ensure_gdi(state, dpi);
        let status = state.status;
        let dpi = state.dpi;
        let Some(gdi) = state.gdi.as_ref() else {
            return ClickAction::None;
        };
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let hdc = GetDC(Some(hwnd));
        if hdc.0.is_null() {
            return ClickAction::None;
        }
        let l = layout(hdc, status, dpi, gdi, client.right, client.bottom);
        let _ = ReleaseDC(Some(hwnd), hdc);
        if contains(&l.close, x, y) {
            return ClickAction::Close;
        }
        if status == Status::Error {
            if contains(&l.btn_retry, x, y) || contains(&l.link_retry, x, y) {
                return ClickAction::Retry;
            }
            if contains(&l.link_log, x, y) {
                return ClickAction::OpenLog;
            }
            if contains(&l.btn_quit, x, y) {
                return ClickAction::Quit;
            }
        }
        if y < l.titlebar_h {
            ClickAction::Drag
        } else {
            ClickAction::None
        }
    })
}

unsafe fn handle_click(hwnd: HWND, lparam: LPARAM) {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    let action = click_action(hwnd, x, y);
    match action {
        ClickAction::Close => push_event(Event::ClosePanel),
        ClickAction::Drag => {
            let _ = ReleaseCapture();
            SendMessageW(
                hwnd,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(HTCAPTION as usize)),
                Some(LPARAM(0)),
            );
        }
        ClickAction::Retry => push_event(Event::RetryPanel),
        ClickAction::OpenLog => push_event(Event::OpenLog),
        ClickAction::Quit => push_event(Event::Quit),
        ClickAction::None => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let dpi = QUICK.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|state| state.dpi)
                    .unwrap_or_else(|| GetDpiForWindow(hwnd).max(96))
            });
            apply_round_region(hwnd, client.right, client.bottom, dpi);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = *(lparam.0 as *const RECT);
            let width = suggested.right - suggested.left;
            let height = suggested.bottom - suggested.top;
            let dpi = ((wparam.0 & 0xFFFF) as u32).max(96);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            QUICK.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    ensure_gdi(state, dpi);
                }
            });
            apply_round_region(hwnd, width, height, dpi);
            invalidate_all(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_SPIN => {
            let loading = QUICK.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if state.status == Status::Loading {
                        state.phase = (state.phase + 0.42) % std::f32::consts::TAU;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            });
            if loading {
                invalidate_all(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            push_event(Event::ClosePanel);
            LRESULT(0)
        }
        WM_CLOSE => {
            push_event(Event::ClosePanel);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            handle_click(hwnd, lparam);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
