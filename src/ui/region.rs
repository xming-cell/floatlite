use std::cell::RefCell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse,
    EndPaint, GetStockObject, InvalidateRect, LineTo, MoveToEx, Rectangle, RoundRect, SelectObject,
    SetBkMode, SetTextColor, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT,
    DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC, HFONT, HGDIOBJ, NULL_BRUSH,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_DOT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IsWindow, SetForegroundWindow, ShowWindow,
    SW_HIDE, SW_SHOW, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::capture::{self, CapturedImage};
use crate::events::{push_event, Event, RegionOutcome};
use crate::platform::win;

const TEXT_DARK: COLORREF = COLORREF(0x002B2B2B);
const BORDER_GRAY: COLORREF = COLORREF(0x00C8C8C8);
const FRAME_DARK: COLORREF = COLORREF(0x00181818);
const BAR_WIDTH: i32 = 258;
const BAR_HEIGHT: i32 = 44;
const HANDLE_RADIUS: i32 = 5;
const HANDLE_HIT: i32 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sel {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    New {
        start_x: i32,
        start_y: i32,
        before: Sel,
    },
    Move {
        start_x: i32,
        start_y: i32,
        before: Sel,
    },
    Resize {
        handle: Handle,
        before: Sel,
    },
}

#[derive(Clone, Copy)]
struct Buttons {
    bar: RECT,
    copy: RECT,
    cancel: RECT,
    confirm: RECT,
}

struct RegionState {
    image: CapturedImage,
    dimmed: Vec<u8>,
    sel: Sel,
    drag: Option<Drag>,
    finished: bool,
}

thread_local! {
    static REGION: RefCell<Option<RegionState>> = const { RefCell::new(None) };
}

/// 全屏截图选区窗口；Drop 时销毁窗口并清理状态。
pub(crate) struct RegionSelector {
    hwnd: HWND,
}

impl Drop for RegionSelector {
    fn drop(&mut self) {
        REGION.with(|cell| {
            cell.borrow_mut().take();
        });
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

pub(crate) fn create(hinstance: HINSTANCE, image: CapturedImage) -> Result<RegionSelector, String> {
    let width = image.width as i32;
    let height = image.height as i32;
    if width <= 0 || height <= 0 {
        return Err("截图数据无效".to_string());
    }
    // 暗化背景只算一次；选区外显示暗化图，选区内直接贴原图，避免每次移动都重建整帧。
    let dimmed = image
        .bgra
        .iter()
        .map(|channel| ((u16::from(*channel) * 140) / 255) as u8)
        .collect::<Vec<u8>>();
    let sel_w = ((width as f32 * 0.6).round() as i32).max(1).min(width);
    let sel_h = ((height as f32 * 0.6).round() as i32).max(1).min(height);
    let sel = Sel {
        x: (width - sel_w) / 2,
        y: (height - sel_h) / 2,
        w: sel_w,
        h: sel_h,
    };
    let origin_x = image.origin_x;
    let origin_y = image.origin_y;
    REGION.with(|cell| {
        *cell.borrow_mut() = Some(RegionState {
            image,
            dimmed,
            sel,
            drag: None,
            finished: false,
        });
    });
    let class = win::wide("FloatLiteRegion");
    let title = win::wide("FloatLite 截图");
    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            origin_x,
            origin_y,
            width,
            height,
            None,
            None,
            Some(hinstance),
            None,
        )
    } {
        Ok(hwnd) => hwnd,
        Err(err) => {
            REGION.with(|cell| {
                cell.borrow_mut().take();
            });
            return Err(format!("打开截图选区失败：{err}"));
        }
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
    Ok(RegionSelector { hwnd })
}

fn inside(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

fn handle_points(sel: Sel) -> [(Handle, i32, i32); 8] {
    let l = sel.x;
    let t = sel.y;
    let r = sel.x + sel.w;
    let b = sel.y + sel.h;
    [
        (Handle::TopLeft, l, t),
        (Handle::Top, l + sel.w / 2, t),
        (Handle::TopRight, r, t),
        (Handle::Right, r, t + sel.h / 2),
        (Handle::BottomRight, r, b),
        (Handle::Bottom, l + sel.w / 2, b),
        (Handle::BottomLeft, l, b),
        (Handle::Left, l, t + sel.h / 2),
    ]
}

fn hit_handle(sel: Sel, x: i32, y: i32) -> Option<Handle> {
    for (handle, hx, hy) in handle_points(sel) {
        if (x - hx).abs() <= HANDLE_HIT && (y - hy).abs() <= HANDLE_HIT {
            return Some(handle);
        }
    }
    None
}

fn toolbar_rects(sel: Sel, screen_w: i32, screen_h: i32) -> Buttons {
    let bar_w = BAR_WIDTH.min((screen_w - 16).max(120));
    let bar_h = BAR_HEIGHT;
    let mut x = sel.x + sel.w / 2 - bar_w / 2;
    x = x.clamp(8, (screen_w - bar_w - 8).max(8));
    let mut y = sel.y + sel.h + 12;
    if y + bar_h + 8 > screen_h {
        y = sel.y - 12 - bar_h;
        if y < 8 {
            y = (sel.y + sel.h - bar_h - 8)
                .max(8)
                .min((screen_h - bar_h - 8).max(8));
        }
    }
    let pad = 8;
    let item_w = (bar_w - pad * 2) / 3;
    let copy = RECT {
        left: x + pad,
        top: y + 4,
        right: x + pad + item_w,
        bottom: y + bar_h - 4,
    };
    let cancel = RECT {
        left: copy.right,
        top: copy.top,
        right: copy.right + item_w,
        bottom: copy.bottom,
    };
    let confirm = RECT {
        left: cancel.right,
        top: copy.top,
        right: cancel.right + item_w,
        bottom: copy.bottom,
    };
    Buttons {
        bar: RECT {
            left: x,
            top: y,
            right: x + bar_w,
            bottom: y + bar_h,
        },
        copy,
        cancel,
        confirm,
    }
}

fn applied_drag(drag: Drag, x: i32, y: i32, screen_w: i32, screen_h: i32) -> Sel {
    match drag {
        Drag::New {
            start_x,
            start_y,
            before: _,
        } => {
            let cx = x.clamp(0, screen_w);
            let cy = y.clamp(0, screen_h);
            let (l, t) = (start_x.min(cx), start_y.min(cy));
            let (r, b) = (start_x.max(cx), start_y.max(cy));
            Sel {
                x: l,
                y: t,
                w: (r - l).max(1),
                h: (b - t).max(1),
            }
        }
        Drag::Move {
            start_x,
            start_y,
            before,
        } => {
            let dx = x - start_x;
            let dy = y - start_y;
            let nx = (before.x + dx).clamp(0, (screen_w - before.w).max(0));
            let ny = (before.y + dy).clamp(0, (screen_h - before.h).max(0));
            Sel {
                x: nx,
                y: ny,
                w: before.w,
                h: before.h,
            }
        }
        Drag::Resize { handle, before } => {
            let mut l = before.x;
            let mut t = before.y;
            let mut r = before.x + before.w;
            let mut b = before.y + before.h;
            match handle {
                Handle::TopLeft => {
                    l = x.clamp(0, r - 1);
                    t = y.clamp(0, b - 1);
                }
                Handle::Top => t = y.clamp(0, b - 1),
                Handle::TopRight => {
                    r = x.clamp(l + 1, screen_w);
                    t = y.clamp(0, b - 1);
                }
                Handle::Right => r = x.clamp(l + 1, screen_w),
                Handle::BottomRight => {
                    r = x.clamp(l + 1, screen_w);
                    b = y.clamp(t + 1, screen_h);
                }
                Handle::Bottom => b = y.clamp(t + 1, screen_h),
                Handle::BottomLeft => {
                    l = x.clamp(0, r - 1);
                    b = y.clamp(t + 1, screen_h);
                }
                Handle::Left => l = x.clamp(0, r - 1),
            }
            Sel {
                x: l,
                y: t,
                w: r - l,
                h: b - t,
            }
        }
    }
}

fn finish_confirm(hwnd: HWND) {
    let image = REGION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let state = guard.as_mut()?;
        if state.finished {
            return None;
        }
        state.finished = true;
        state
            .image
            .crop(state.sel.x, state.sel.y, state.sel.w, state.sel.h)
    });
    if let Some(image) = image {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        push_event(Event::RegionFinished(RegionOutcome::Confirm(image)));
    }
}

fn finish_cancel(hwnd: HWND) {
    let done = REGION.with(|cell| {
        let mut guard = cell.borrow_mut();
        match guard.as_mut() {
            Some(state) if !state.finished => {
                state.finished = true;
                true
            }
            _ => false,
        }
    });
    if done {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        push_event(Event::RegionFinished(RegionOutcome::Cancel));
    }
}

fn finish_copy(hwnd: HWND) {
    let image = REGION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let state = guard.as_mut()?;
        if state.finished {
            return None;
        }
        state.finished = true;
        state
            .image
            .crop(state.sel.x, state.sel.y, state.sel.w, state.sel.h)
    });
    let Some(image) = image else {
        return;
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    match capture::copy_to_clipboard(hwnd, &image) {
        Ok(()) => push_event(Event::RegionFinished(RegionOutcome::Copy)),
        Err(err) => push_event(Event::RegionFinished(RegionOutcome::CopyFailed(err))),
    }
}

fn mouse_down(hwnd: HWND, x: i32, y: i32) {
    enum MouseAction {
        None,
        Copy,
        Cancel,
        Confirm,
        StartDrag,
    }
    let action = REGION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(state) = guard.as_mut() else {
            return MouseAction::None;
        };
        if state.finished {
            return MouseAction::None;
        }
        let screen_w = state.image.width as i32;
        let screen_h = state.image.height as i32;
        let sel = state.sel;
        let buttons = toolbar_rects(sel, screen_w, screen_h);
        if inside(&buttons.copy, x, y) {
            return MouseAction::Copy;
        }
        if inside(&buttons.cancel, x, y) {
            return MouseAction::Cancel;
        }
        if inside(&buttons.confirm, x, y) {
            return MouseAction::Confirm;
        }
        if let Some(handle) = hit_handle(sel, x, y) {
            state.drag = Some(Drag::Resize {
                handle,
                before: sel,
            });
            return MouseAction::StartDrag;
        }
        if inside(
            &RECT {
                left: sel.x,
                top: sel.y,
                right: sel.x + sel.w,
                bottom: sel.y + sel.h,
            },
            x,
            y,
        ) {
            state.drag = Some(Drag::Move {
                start_x: x,
                start_y: y,
                before: sel,
            });
            return MouseAction::StartDrag;
        }
        let sx = x.clamp(0, (screen_w - 1).max(0));
        let sy = y.clamp(0, (screen_h - 1).max(0));
        state.sel = Sel {
            x: sx,
            y: sy,
            w: 1,
            h: 1,
        };
        state.drag = Some(Drag::New {
            start_x: sx,
            start_y: sy,
            before: sel,
        });
        MouseAction::StartDrag
    });
    match action {
        MouseAction::None => {}
        MouseAction::Copy => finish_copy(hwnd),
        MouseAction::Cancel => finish_cancel(hwnd),
        MouseAction::Confirm => finish_confirm(hwnd),
        MouseAction::StartDrag => unsafe {
            SetCapture(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, true);
        },
    }
}

fn mouse_move(hwnd: HWND, x: i32, y: i32) {
    let changed = REGION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(state) = guard.as_mut() else {
            return false;
        };
        if state.finished {
            return false;
        }
        let Some(drag) = state.drag else {
            return false;
        };
        let next = applied_drag(
            drag,
            x,
            y,
            state.image.width as i32,
            state.image.height as i32,
        );
        if next != state.sel {
            state.sel = next;
            true
        } else {
            false
        }
    });
    if changed {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

fn mouse_up(hwnd: HWND) {
    REGION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(state) = guard.as_mut() else {
            return;
        };
        if let Some(Drag::New { before, .. }) = state.drag {
            if state.sel.w < 4 || state.sel.h < 4 {
                state.sel = before;
            }
        }
        state.drag = None;
    });
    unsafe {
        let _ = ReleaseCapture();
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe fn make_font(size: i32, weight: i32) -> HFONT {
    let face = win::wide("Microsoft YaHei UI");
    CreateFontW(
        size,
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

unsafe fn draw_text_center(hdc: HDC, text: &str, rect: &RECT, font: HFONT, color: COLORREF) {
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, color);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = *rect;
    DrawTextW(
        hdc,
        &mut wide,
        &mut rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
}

unsafe fn draw_text_left(hdc: HDC, text: &str, rect: &RECT, font: HFONT, color: COLORREF) {
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, color);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = *rect;
    DrawTextW(
        hdc,
        &mut wide,
        &mut rect,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
}

unsafe fn measure_text(hdc: HDC, text: &str, font: HFONT) -> (i32, i32) {
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    DrawTextW(
        hdc,
        &mut wide,
        &mut rect,
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
    (rect.right - rect.left, rect.bottom - rect.top)
}

unsafe fn draw_tool_button(hdc: HDC, rect: &RECT, label: &str, kind: u8, font: HFONT) {
    let dark = CreateSolidBrush(TEXT_DARK);
    let light = CreateSolidBrush(COLORREF(0x00FFFFFF));
    let pen = CreatePen(PS_SOLID, 2, TEXT_DARK);
    let (text_w, _) = measure_text(hdc, label, font);
    let icon_w = 16;
    let gap = 6;
    let total = icon_w + gap + text_w;
    let start_x = rect.left + (rect.right - rect.left - total) / 2;
    let center_y = (rect.top + rect.bottom) / 2;
    let icon_top = center_y - 7;
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    match kind {
        0 => {
            // 复制：两个重叠的方框。
            let _ = Rectangle(hdc, start_x, icon_top + 4, start_x + 10, icon_top + 16);
            let _ = Rectangle(hdc, start_x + 4, icon_top, start_x + 14, icon_top + 12);
        }
        1 => {
            // 取消：叉。
            let _ = MoveToEx(hdc, start_x + 1, icon_top + 1, None);
            let _ = LineTo(hdc, start_x + 13, icon_top + 13);
            let _ = MoveToEx(hdc, start_x + 13, icon_top + 1, None);
            let _ = LineTo(hdc, start_x + 1, icon_top + 13);
        }
        _ => {
            // 确认：对勾。
            let _ = MoveToEx(hdc, start_x + 1, icon_top + 7, None);
            let _ = LineTo(hdc, start_x + 5, icon_top + 11);
            let _ = LineTo(hdc, start_x + 14, icon_top + 1);
        }
    }
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(pen.0));
    let _ = DeleteObject(HGDIOBJ(dark.0));
    let _ = DeleteObject(HGDIOBJ(light.0));
    let text_rect = RECT {
        left: start_x + icon_w + gap,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    draw_text_left(hdc, label, &text_rect, font, TEXT_DARK);
}

unsafe fn draw_overlay(
    hdc: HDC,
    sel: Sel,
    screen_w: i32,
    screen_h: i32,
    label_font: HFONT,
    bar_font: HFONT,
) {
    let dot_pen = CreatePen(PS_DOT, 1, FRAME_DARK);
    let null_brush = GetStockObject(NULL_BRUSH);
    let old_pen = SelectObject(hdc, HGDIOBJ(dot_pen.0));
    let old_brush = SelectObject(hdc, null_brush);
    let _ = Rectangle(hdc, sel.x, sel.y, sel.x + sel.w, sel.y + sel.h);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(dot_pen.0));

    // 8 个白色圆形把手。
    let white = CreateSolidBrush(COLORREF(0x00FFFFFF));
    let edge = CreatePen(PS_SOLID, 1, COLORREF(0x00808080));
    let old_pen = SelectObject(hdc, HGDIOBJ(edge.0));
    let old_brush = SelectObject(hdc, HGDIOBJ(white.0));
    for (_, px, py) in handle_points(sel) {
        let _ = Ellipse(
            hdc,
            px - HANDLE_RADIUS,
            py - HANDLE_RADIUS,
            px + HANDLE_RADIUS + 1,
            py + HANDLE_RADIUS + 1,
        );
    }
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(white.0));
    let _ = DeleteObject(HGDIOBJ(edge.0));

    // 尺寸标签（选区左上外侧）。
    let label = format!("{} * {}", sel.w, sel.h);
    let (tw, th) = measure_text(hdc, &label, label_font);
    let label_w = tw + 18;
    let label_h = th + 10;
    let lx = sel.x.clamp(4, (screen_w - label_w - 4).max(4));
    let mut ly = sel.y - 8 - label_h;
    if ly < 4 {
        ly = (sel.y + 8).min((screen_h - label_h - 4).max(4));
    }
    let label_rect = RECT {
        left: lx,
        top: ly,
        right: lx + label_w,
        bottom: ly + label_h,
    };
    let white = CreateSolidBrush(COLORREF(0x00FFFFFF));
    let edge = CreatePen(PS_SOLID, 1, BORDER_GRAY);
    let old_pen = SelectObject(hdc, HGDIOBJ(edge.0));
    let old_brush = SelectObject(hdc, HGDIOBJ(white.0));
    let _ = RoundRect(
        hdc,
        label_rect.left,
        label_rect.top,
        label_rect.right,
        label_rect.bottom,
        10,
        10,
    );
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(white.0));
    let _ = DeleteObject(HGDIOBJ(edge.0));
    draw_text_center(hdc, &label, &label_rect, label_font, TEXT_DARK);

    // 底部工具条：复制 / 取消 / 确认。
    let buttons = toolbar_rects(sel, screen_w, screen_h);
    let white = CreateSolidBrush(COLORREF(0x00FFFFFF));
    let edge = CreatePen(PS_SOLID, 1, BORDER_GRAY);
    let old_pen = SelectObject(hdc, HGDIOBJ(edge.0));
    let old_brush = SelectObject(hdc, HGDIOBJ(white.0));
    let _ = RoundRect(
        hdc,
        buttons.bar.left,
        buttons.bar.top,
        buttons.bar.right,
        buttons.bar.bottom,
        18,
        18,
    );
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(white.0));
    let _ = DeleteObject(HGDIOBJ(edge.0));
    draw_tool_button(hdc, &buttons.copy, "复制", 0, bar_font);
    draw_tool_button(hdc, &buttons.cancel, "取消", 1, bar_font);
    draw_tool_button(hdc, &buttons.confirm, "确认", 2, bar_font);
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        REGION.with(|cell| {
            let guard = cell.borrow();
            let Some(state) = guard.as_ref() else {
                return;
            };
            let w = state.image.width as i32;
            let h = state.image.height as i32;
            if w <= 0 || h <= 0 {
                return;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let _ = StretchDIBits(
                hdc,
                0,
                0,
                w,
                h,
                0,
                0,
                w,
                h,
                Some(state.dimmed.as_ptr().cast()),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let sel = state.sel;
            if sel.w > 0 && sel.h > 0 {
                let _ = StretchDIBits(
                    hdc,
                    sel.x,
                    sel.y,
                    sel.w,
                    sel.h,
                    sel.x,
                    sel.y,
                    sel.w,
                    sel.h,
                    Some(state.image.bgra.as_ptr().cast()),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
            let label_font = make_font(-14, 600);
            let bar_font = make_font(-15, 500);
            draw_overlay(hdc, sel, w, h, label_font, bar_font);
            let _ = DeleteObject(HGDIOBJ(label_font.0));
            let _ = DeleteObject(HGDIOBJ(bar_font.0));
        });
        let _ = EndPaint(hwnd, &ps);
    }
}

pub(crate) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            if key == VK_RETURN.0 {
                finish_confirm(hwnd);
                LRESULT(0)
            } else if key == VK_ESCAPE.0 {
                finish_cancel(hwnd);
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            mouse_down(hwnd, x, y);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            mouse_move(hwnd, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            mouse_up(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => {
            finish_cancel(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_resize_keeps_min_size_and_clamps() {
        let before = Sel {
            x: 100,
            y: 100,
            w: 200,
            h: 150,
        };
        let next = applied_drag(
            Drag::Resize {
                handle: Handle::TopLeft,
                before,
            },
            500,
            500,
            1920,
            1080,
        );
        assert_eq!(
            next,
            Sel {
                x: 299,
                y: 249,
                w: 1,
                h: 1
            }
        );
        let moved = applied_drag(
            Drag::Move {
                start_x: 10,
                start_y: 10,
                before,
            },
            -1000,
            -1000,
            1920,
            1080,
        );
        assert_eq!(
            moved,
            Sel {
                x: 0,
                y: 0,
                w: 200,
                h: 150
            }
        );
    }

    #[test]
    fn handle_hit_and_toolbar_layout() {
        let sel = Sel {
            x: 200,
            y: 200,
            w: 400,
            h: 300,
        };
        assert_eq!(hit_handle(sel, 200, 200), Some(Handle::TopLeft));
        assert_eq!(hit_handle(sel, 400, 500), Some(Handle::Bottom));
        assert_eq!(hit_handle(sel, 100, 100), None);
        let buttons = toolbar_rects(sel, 1920, 1080);
        assert!(buttons.bar.left >= 8);
        assert!(buttons.bar.bottom <= 1080);
        assert!(buttons.copy.right <= buttons.cancel.left + 1);
        assert!(buttons.confirm.left >= buttons.cancel.right);
    }
}
