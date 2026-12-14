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
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetWindowLongPtrW, GetWindowRect,
    SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, UpdateLayeredWindow, GWL_EXSTYLE,
    HTCLIENT, HTTRANSPARENT, MA_NOACTIVATE, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ULW_ALPHA, WM_DPICHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONUP,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::win;

/// 悬浮球逻辑尺寸（96 DPI 下的像素数）。
const ORB_LOGICAL: f32 = 64.0;

#[derive(Clone, Copy, Default)]
struct DragState {
    active: bool,
    moved: bool,
    cursor: POINT,
    window_origin: POINT,
}

thread_local! {
    static DRAG: RefCell<DragState> = RefCell::new(DragState::default());
}

fn pixel_size(dpi: u32) -> i32 {
    ((ORB_LOGICAL * dpi as f32 / 96.0).round() as i32).max(16)
}

pub(crate) fn create(hinstance: windows::Win32::Foundation::HINSTANCE) -> Result<HWND, String> {
    unsafe {
        let dpi = GetDpiForSystem().max(96);
        let size = pixel_size(dpi);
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
            work.right - size - margin,
            work.bottom - size - margin,
            size,
            size,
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
        render(hwnd, dpi);
        Ok(hwnd)
    }
}

fn render(hwnd: HWND, dpi: u32) {
    let size = pixel_size(dpi);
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
        paint(pixels, size);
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

/// 逐像素画悬浮球：外圈是蓝色渐变圆 + 白色聊天气泡 + 三个蓝点，2x2 采样抗锯齿。
fn paint(pixels: &mut [u32], size: i32) {
    let scale = size as f32;
    let subsamples = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    for y in 0..size {
        for x in 0..size {
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut covered = 0.0f32;
            for (offset_x, offset_y) in subsamples {
                let px = x as f32 + offset_x;
                let py = y as f32 + offset_y;
                if !inside_circle(px, py, scale) {
                    continue;
                }
                let (mut red, mut green, mut blue) = gradient(px, py, scale);
                if inside_bubble(px, py, scale) {
                    if inside_dot(px, py, scale) {
                        (red, green, blue) = (29.0, 78.0, 216.0);
                    } else {
                        (red, green, blue) = (255.0, 255.0, 252.0);
                    }
                }
                sum_r += red;
                sum_g += green;
                sum_b += blue;
                covered += 1.0;
            }
            let index = (y * size + x) as usize;
            if covered == 0.0 {
                pixels[index] = 0;
                continue;
            }
            let alpha = covered / 4.0;
            let premultiply = |channel: f32| -> u32 {
                ((channel / covered) * alpha).round().clamp(0.0, 255.0) as u32
            };
            let red = premultiply(sum_r);
            let green = premultiply(sum_g);
            let blue = premultiply(sum_b);
            let alpha_u8 = (alpha * 255.0).round() as u32;
            pixels[index] = (alpha_u8 << 24) | (red << 16) | (green << 8) | blue;
        }
    }
}

fn inside_circle(x: f32, y: f32, size: f32) -> bool {
    let center = size * 0.5;
    let radius = size * 0.46;
    let dx = x - center;
    let dy = y - center;
    dx * dx + dy * dy <= radius * radius
}

fn gradient(x: f32, y: f32, size: f32) -> (f32, f32, f32) {
    let t = (((x + y) / size - 0.35) / 0.85).clamp(0.0, 1.0);
    let mix = |top: f32, bottom: f32| top + (bottom - top) * t;
    (mix(96.0, 37.0), mix(165.0, 99.0), mix(250.0, 235.0))
}

fn inside_bubble(x: f32, y: f32, size: f32) -> bool {
    let center_x = size * 0.5;
    let center_y = size * 0.455;
    let half_width = size * 0.215;
    let half_height = size * 0.145;
    let radius = size * 0.085;
    let qx = (x - center_x).abs() - (half_width - radius);
    let qy = (y - center_y).abs() - (half_height - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
    if outside <= 0.0 {
        return true;
    }
    let tail = [(0.365, 0.585), (0.345, 0.705), (0.485, 0.605)];
    point_in_triangle(x / size, y / size, tail)
}

fn point_in_triangle(x: f32, y: f32, points: [(f32, f32); 3]) -> bool {
    let sign = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        (a.0 - c.0) * (b.1 - c.1) - (b.0 - c.0) * (a.1 - c.1)
    };
    let d1 = sign((x, y), points[0], points[1]);
    let d2 = sign((x, y), points[1], points[2]);
    let d3 = sign((x, y), points[2], points[0]);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

fn inside_dot(x: f32, y: f32, size: f32) -> bool {
    let center_y = size * 0.455;
    let radius = size * 0.027;
    [0.405f32, 0.5, 0.595].iter().any(|column| {
        let dx = x - column * size;
        let dy = y - center_y;
        dx * dx + dy * dy <= radius * radius
    })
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
            let size = (rect.right - rect.left) as f32;
            if inside_circle(x as f32, y as f32, size) {
                LRESULT(HTCLIENT as isize)
            } else {
                LRESULT(HTTRANSPARENT as isize)
            }
        }
        WM_LBUTTONDOWN => {
            let mut cursor = POINT::default();
            let mut rect = RECT::default();
            let _ = GetCursorPos(&mut cursor);
            let _ = GetWindowRect(hwnd, &mut rect);
            DRAG.with(|cell| {
                *cell.borrow_mut() = DragState {
                    active: true,
                    moved: false,
                    cursor,
                    window_origin: POINT {
                        x: rect.left,
                        y: rect.top,
                    },
                };
            });
            SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let drag = DRAG.with(|cell| *cell.borrow());
            if drag.active && GetCapture() == hwnd {
                let mut cursor = POINT::default();
                let _ = GetCursorPos(&mut cursor);
                let dx = cursor.x - drag.cursor.x;
                let dy = cursor.y - drag.cursor.y;
                if drag.moved || dx.abs() > 3 || dy.abs() > 3 {
                    DRAG.with(|cell| cell.borrow_mut().moved = true);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        drag.window_origin.x + dx,
                        drag.window_origin.y + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let drag = DRAG.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            if drag.active {
                let _ = ReleaseCapture();
                if !drag.moved {
                    win::push_event(win::Event::TogglePanel);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            win::push_event(win::Event::ShowMenu);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = GetDpiForWindow(hwnd);
            let size = pixel_size(dpi);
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
            render(hwnd, dpi);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, _wparam, lparam),
    }
}
