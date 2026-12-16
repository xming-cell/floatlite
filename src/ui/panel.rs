use std::num::NonZeroIsize;

use raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, SendMessageW,
    SetForegroundWindow, SetWindowPos, ShowWindow, HTCAPTION, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_SHOW, WM_CLOSE, WM_DPICHANGED, WM_NCLBUTTONDOWN, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use wry::{WebView, WebViewBuilder};

use crate::core::ipc::{parse_command, Command};
use crate::core::layout::{self, Rect as LayoutRect};
use crate::events::{push_event, Event};
use crate::platform::win;

const PANEL_WIDTH: f32 = 420.0;
const PANEL_HEIGHT: f32 = 600.0;
const PANEL_GAP: f32 = 12.0;

pub(crate) struct Panel {
    hwnd: HWND,
    // Option 便于 Drop 里先销毁 WebView2，再销毁父窗口。
    webview: Option<WebView>,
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

impl Panel {
    pub(crate) fn open(orb: HWND, dev_url: Option<&str>, devtools: bool) -> Result<Self, String> {
        unsafe { open_inner(orb, dev_url, devtools) }
    }

    pub(crate) fn focus(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        if let Some(webview) = &self.webview {
            let _ = webview.focus();
        }
    }

    pub(crate) fn ping(&self) {
        if let Some(webview) = &self.webview {
            let _ = webview
                .evaluate_script("window.__floatliteReceive && window.__floatliteReceive('pong')");
        }
    }

    pub(crate) fn begin_drag(&self) {
        unsafe {
            let _ = ReleaseCapture();
            SendMessageW(
                self.hwnd,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(HTCAPTION as usize)),
                Some(LPARAM(0)),
            );
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        // 先关闭 WebView2（wry 的 Drop 会关闭 controller），再销毁父窗口。
        drop(self.webview.take());
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe fn open_inner(orb: HWND, dev_url: Option<&str>, devtools: bool) -> Result<Panel, String> {
    let mut orb_rect = RECT::default();
    GetWindowRect(orb, &mut orb_rect).map_err(|err| format!("获取悬浮球位置失败：{err}"))?;
    let dpi = GetDpiForWindow(orb).max(96) as f32;
    let scale = dpi / 96.0;
    let width = (PANEL_WIDTH * scale).round() as i32;
    let height = (PANEL_HEIGHT * scale).round() as i32;
    let gap = (PANEL_GAP * scale).round() as i32;

    let monitor = MonitorFromWindow(orb, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = if GetMonitorInfoW(monitor, &mut info).as_bool() {
        info.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    };

    let orb_area = LayoutRect {
        left: orb_rect.left,
        top: orb_rect.top,
        right: orb_rect.right,
        bottom: orb_rect.bottom,
    };
    let work_area = LayoutRect {
        left: work.left,
        top: work.top,
        right: work.right,
        bottom: work.bottom,
    };
    let (x, y) = layout::panel_position(orb_area, work_area, width, height, gap);

    let class = win::wide("FloatLitePanel");
    let title = win::wide("FloatLite");
    log::info!("panel: creating window ({width}x{height} at {x},{y})");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_POPUP | WS_CLIPCHILDREN,
        x,
        y,
        width,
        height,
        None,
        None,
        Some(win::hinstance()),
        None,
    )
    .map_err(|err| format!("创建面板窗口失败：{err}"))?;

    let target = HwndTarget(hwnd);
    let builder = WebViewBuilder::new()
        .with_ipc_handler(|request| {
            if let Some(command) = parse_command(request.body()) {
                log::info!("ipc: {command:?}");
                push_event(match command {
                    Command::Close => Event::ClosePanel,
                    Command::Ping => Event::Ping,
                    Command::Drag => Event::DragPanel,
                });
            }
        })
        .with_devtools(devtools || dev_url.is_some());
    let content = match dev_url {
        Some(url) => {
            log::info!("panel: loading dev url {url}");
            builder.with_url(url)
        }
        None => builder.with_html(include_str!("../../frontend/dist/index.html")),
    };
    match content.build(&target) {
        Ok(webview) => {
            log::info!("panel: webview ready");
            #[cfg(debug_assertions)]
            if devtools {
                webview.open_devtools();
            }
            Ok(Panel {
                hwnd,
                webview: Some(webview),
            })
        }
        Err(err) => {
            let _ = DestroyWindow(hwnd);
            Err(format!("创建 WebView2 失败：{err}"))
        }
    }
}

pub(crate) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => {
            push_event(Event::ClosePanel);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
