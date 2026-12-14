use std::collections::VecDeque;
use std::ptr;
use std::sync::Mutex;

use windows::core::{Error, PCWSTR};
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::Graphics::Gdi::HBRUSH;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, LoadCursorW, MessageBoxW, RegisterClassW, HCURSOR, HICON, IDC_ARROW,
    LR_DEFAULTCOLOR, MB_ICONERROR, MB_OK, WM_APP, WNDCLASSW, WNDCLASS_STYLES, WNDPROC,
};

/// 托盘回调发给隐藏控制窗口的自定义消息。
pub(crate) const WM_APP_TRAY: u32 = WM_APP + 1;

/// 所有窗口过程只做一件事：把事件压进这个队列。
/// 真正的状态变更只在主消息循环里串行执行，避免重入与嵌套消息泵。
pub(crate) enum Event {
    TogglePanel,
    OpenPanel,
    ClosePanel,
    DragPanel,
    Ping,
    ShowMenu,
    Quit,
}

static EVENTS: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

pub(crate) fn push_event(event: Event) {
    let mut queue = EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    queue.push_back(event);
}

pub(crate) fn pop_event() -> Option<Event> {
    EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .pop_front()
}

/// 转成以 NUL 结尾的 UTF-16。调用方必须让返回值活得比使用它的 Win32 调用更久。
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn hinstance() -> HINSTANCE {
    unsafe {
        HINSTANCE(
            GetModuleHandleW(None)
                .map(|module| module.0)
                .unwrap_or(ptr::null_mut()),
        )
    }
}

pub(crate) fn register_class(
    name: &str,
    wndproc: WNDPROC,
    icon: HICON,
    hinstance: HINSTANCE,
) -> Result<(), String> {
    let class_name = wide(name);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or(HCURSOR(ptr::null_mut())) };
    let wc = WNDCLASSW {
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: HBRUSH(ptr::null_mut()),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
    };
    let atom = unsafe { RegisterClassW(&wc) };
    if atom == 0 {
        return Err(format!("注册窗口类 {name} 失败：{}", Error::from_thread()));
    }
    Ok(())
}

pub(crate) fn error_box(title: &str, message: &str) {
    let text = wide(message);
    let caption = wide(title);
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// 从内嵌的 .ico 里挑最接近 32x32 的 DIB 条目，用 CreateIconFromResourceEx 生成 HICON。
pub(crate) fn load_icon(bytes: &[u8]) -> Option<HICON> {
    if bytes.len() < 6 {
        return None;
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != 0
        || u16::from_le_bytes([bytes[2], bytes[3]]) != 1
    {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let mut best: Option<(u32, usize, usize)> = None;
    for index in 0..count {
        let entry = 6 + index * 16;
        let Some(header) = bytes.get(entry..entry + 16) else {
            break;
        };
        let width = if header[0] == 0 {
            256
        } else {
            header[0] as u32
        };
        let size = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
        let offset = u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
        if size == 0 || offset + size > bytes.len() {
            continue;
        }
        let score = 1000u32.saturating_sub(width.abs_diff(32) * 10);
        if best.is_none_or(|(best_score, _, _)| score > best_score) {
            best = Some((score, offset, size));
        }
    }
    let (_, offset, size) = best?;
    unsafe {
        CreateIconFromResourceEx(
            &bytes[offset..offset + size],
            true,
            0x0003_0000,
            32,
            32,
            LR_DEFAULTCOLOR,
        )
        .ok()
    }
}
