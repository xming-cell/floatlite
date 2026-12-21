//! 分层悬浮球（`UpdateLayeredWindow` 自绘，双气泡，64 逻辑 px，五态）。
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HGDIOBJ,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, KillTimer,
    SetTimer, SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, UpdateLayeredWindow,
    GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT, MA_NOACTIVATE, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ULW_ALPHA,
    WM_CAPTURECHANGED, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_RBUTTONUP, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::core::geometry::{inside_orb, paint, pixel_size, window_padding, window_size, OrbState};
use crate::events::{push_event, Event};
use crate::platform::win;

/// 悬停时轮询光标是否已移出可见圆：透明边距是 HTTRANSPARENT，
/// 光标从圆内移到阴影区时系统不一定再给本窗口发鼠标消息，靠定时器收尾。
const HOVER_TIMER_ID: usize = 2;
const HOVER_TIMER_MS: u32 = 100;

#[derive(Clone, Copy, Default)]
struct Interaction {
    open: bool,
    hover: bool,
    pressed: bool,
    dragging: bool,
    moved: bool,
    tracking: bool,
    timer: bool,
    cursor: POINT,
    window_origin: POINT,
}

thread_local! {
    static INTERACTION: RefCell<Interaction> = RefCell::new(Interaction::default());
}

fn orb_state(interaction: &Interaction) -> OrbState {
    if interaction.dragging {
        OrbState::Dragging
    } else if interaction.pressed {
        OrbState::Pressed
    } else if interaction.open {
        OrbState::Open
    } else if interaction.hover {
        OrbState::Hover
    } else {
        OrbState::Idle
    }
}

fn current_state() -> OrbState {
    INTERACTION.with(|cell| orb_state(&cell.borrow()))
}

pub(crate) fn create(hinstance: windows::Win32::Foundation::HINSTANCE) -> Result<HWND, String> {
    unsafe {
        let dpi = GetDpiForSystem().max(96);
        let visual = pixel_size(dpi);
        let padding = window_padding(dpi);
        let total = window_size(dpi);
        let margin = (24.0 * dpi as f32 / 96.0).round() as i32;
        let mut work = RECT::default();
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if work.right <= work.left || work.bottom <= work.top {
            work = RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            };
        }
        let class = win::wide("FloatLiteOrb");
        let title = win::wide("FloatLite");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            work.right - visual - margin - padding,
            work.bottom - visual - margin - padding,
            total,
            total,
            None,
            None,
            Some(hinstance),
            None,
        )
        .map_err(|err| format!("创建悬浮球窗口失败：{err}"))?;
        // WS_EX_LAYERED 必须在窗口创建后再加：在 CreateWindowExW 里带上它的话，
        // 本机 Windows 11 (build 26300) 上 UpdateLayeredWindow 会静默成功却不显示内容。
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style | WS_EX_LAYERED.0 as isize);
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        render(hwnd);
        Ok(hwnd)
    }
}

/// 可见圆在屏幕坐标中的矩形（不含透明阴影边距），供面板定位使用。
pub(crate) fn visual_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rect);
    }
    let padding = window_padding(dpi);
    RECT {
        left: rect.left + padding,
        top: rect.top + padding,
        right: rect.right - padding,
        bottom: rect.bottom - padding,
    }
}

/// 展开态（面板打开时显示松石色外环）。
pub(crate) fn set_open(hwnd: HWND, open: bool) {
    let changed = INTERACTION.with(|cell| {
        let mut interaction = cell.borrow_mut();
        if interaction.open == open {
            false
        } else {
            interaction.open = open;
            true
        }
    });
    if changed {
        render(hwnd);
    }
}

fn render(hwnd: HWND) {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let visual = pixel_size(dpi);
    let size = window_size(dpi);
    let state = current_state();
    unsafe {
        let screen_dc = GetDC(None);
        let memory_dc = CreateCompatibleDC(Some(screen_dc));
        let mut bits: *mut c_void = ptr::null_mut();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bitmap =
            match CreateDIBSection(Some(memory_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(_) => {
                    let _ = DeleteDC(memory_dc);
                    ReleaseDC(None, screen_dc);
                    return;
                }
            };
        let previous = SelectObject(memory_dc, HGDIOBJ(bitmap.0));
        let pixel_count = (size as usize) * (size as usize);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), pixel_count);
        paint(pixels, size, visual, state);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let window_size = windows::Win32::Foundation::SIZE { cx: size, cy: size };
        // pptDst / pptSrc 必须显式传入：在本机 Windows 11 (build 26300) 上传 NULL 时
        // UpdateLayeredWindow 返回成功，但窗口内容不会上屏。
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let dst = POINT {
            x: rect.left,
            y: rect.top,
        };
        let src = POINT { x: 0, y: 0 };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen_dc),
            Some(&dst),
            Some(&window_size),
            Some(memory_dc),
            Some(&src),
            windows::Win32::Foundation::COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(memory_dc, previous);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory_dc);
        ReleaseDC(None, screen_dc);
    }
}

fn client_hit(hwnd: HWND, x: i32, y: i32) -> bool {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    inside_orb(x as f32, y as f32, window_size(dpi), pixel_size(dpi))
}

fn cursor_hit(hwnd: HWND) -> bool {
    let mut cursor = POINT::default();
    let mut rect = RECT::default();
    unsafe {
        let _ = GetCursorPos(&mut cursor);
        let _ = GetWindowRect(hwnd, &mut rect);
    }
    client_hit(hwnd, cursor.x - rect.left, cursor.y - rect.top)
}

fn start_hover_timer(hwnd: HWND) {
    let running = INTERACTION.with(|cell| cell.borrow().timer);
    if running {
        return;
    }
    let started = unsafe { SetTimer(Some(hwnd), HOVER_TIMER_ID, HOVER_TIMER_MS, None) };
    if started != 0 {
        INTERACTION.with(|cell| cell.borrow_mut().timer = true);
    }
}

fn stop_hover_timer(hwnd: HWND) {
    let running = INTERACTION.with(|cell| cell.borrow().timer);
    if !running {
        return;
    }
    unsafe {
        let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID);
    }
    INTERACTION.with(|cell| cell.borrow_mut().timer = false);
}

fn render_if_changed(hwnd: HWND, previous: OrbState) {
    if current_state() != previous {
        render(hwnd);
    }
}

pub(crate) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    _wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let mut rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rect);
            let x = (lparam.0 & 0xffff) as i16 as i32 - rect.left;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32 - rect.top;
            let dpi = GetDpiForWindow(hwnd).max(96);
            if inside_orb(x as f32, y as f32, window_size(dpi), pixel_size(dpi)) {
                LRESULT(HTCLIENT as isize)
            } else {
                LRESULT(HTTRANSPARENT as isize)
            }
        }
        WM_MOUSEMOVE => {
            let before = current_state();
            let was_tracking = INTERACTION.with(|cell| cell.borrow().tracking);
            if !was_tracking {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut track).is_ok() {
                    INTERACTION.with(|cell| cell.borrow_mut().tracking = true);
                }
            }
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let inside = client_hit(hwnd, x, y);
            let mut move_to: Option<POINT> = None;
            INTERACTION.with(|cell| {
                let mut interaction = cell.borrow_mut();
                if interaction.pressed {
                    if GetCapture() == hwnd {
                        let mut cursor = POINT::default();
                        let _ = GetCursorPos(&mut cursor);
                        let dx = cursor.x - interaction.cursor.x;
                        let dy = cursor.y - interaction.cursor.y;
                        if interaction.moved || dx.abs() > 3 || dy.abs() > 3 {
                            interaction.moved = true;
                            interaction.dragging = true;
                            move_to = Some(POINT {
                                x: interaction.window_origin.x + dx,
                                y: interaction.window_origin.y + dy,
                            });
                        }
                    }
                } else {
                    interaction.hover = inside;
                }
            });
            if let Some(position) = move_to {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    position.x,
                    position.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let hovered = INTERACTION.with(|cell| cell.borrow().hover);
            if hovered {
                start_hover_timer(hwnd);
            }
            render_if_changed(hwnd, before);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let before = current_state();
            INTERACTION.with(|cell| {
                let mut interaction = cell.borrow_mut();
                interaction.tracking = false;
                if !interaction.pressed {
                    interaction.hover = false;
                }
            });
            stop_hover_timer(hwnd);
            render_if_changed(hwnd, before);
            LRESULT(0)
        }
        WM_TIMER if _wparam.0 == HOVER_TIMER_ID => {
            let before = current_state();
            let inside = cursor_hit(hwnd);
            let pressed = INTERACTION.with(|cell| {
                let mut interaction = cell.borrow_mut();
                if !interaction.pressed {
                    interaction.hover = inside;
                }
                interaction.pressed
            });
            let hovered = INTERACTION.with(|cell| cell.borrow().hover);
            if hovered || pressed {
                render_if_changed(hwnd, before);
            } else {
                stop_hover_timer(hwnd);
                render_if_changed(hwnd, before);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let before = current_state();
            let mut cursor = POINT::default();
            let mut rect = RECT::default();
            let _ = GetCursorPos(&mut cursor);
            let _ = GetWindowRect(hwnd, &mut rect);
            INTERACTION.with(|cell| {
                let mut interaction = cell.borrow_mut();
                interaction.pressed = true;
                interaction.dragging = false;
                interaction.moved = false;
                interaction.hover = true;
                interaction.cursor = cursor;
                interaction.window_origin = POINT {
                    x: rect.left,
                    y: rect.top,
                };
            });
            SetCapture(hwnd);
            render_if_changed(hwnd, before);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let before = current_state();
            let clicked = INTERACTION.with(|cell| {
                let mut interaction = cell.borrow_mut();
                let clicked = interaction.pressed.then_some(interaction.moved);
                interaction.pressed = false;
                interaction.dragging = false;
                interaction.moved = false;
                clicked
            });
            let _ = ReleaseCapture();
            let inside = cursor_hit(hwnd);
            INTERACTION.with(|cell| cell.borrow_mut().hover = inside);
            if inside {
                start_hover_timer(hwnd);
            }
            if let Some(moved) = clicked {
                if !moved {
                    push_event(Event::TogglePanel);
                }
                render_if_changed(hwnd, before);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let before = current_state();
            INTERACTION.with(|cell| {
                let mut interaction = cell.borrow_mut();
                interaction.pressed = false;
                interaction.dragging = false;
                interaction.moved = false;
            });
            render_if_changed(hwnd, before);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            push_event(Event::ShowMenu);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let size = window_size(dpi);
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                size,
                size,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            render(hwnd);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, _wparam, lparam),
    }
}
