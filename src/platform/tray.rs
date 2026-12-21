//! 系统托盘图标（`Shell_NotifyIconW`）的增删改包装。
use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::HICON;

use crate::platform::win::{self, WM_APP_TRAY};

const TRAY_ID: u32 = 1;

pub(crate) fn add(ctrl: HWND, icon: HICON) -> bool {
    let data = notify_data(ctrl, icon);
    unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() }
}

pub(crate) fn remove(ctrl: HWND, icon: HICON) {
    let data = notify_data(ctrl, icon);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

fn notify_data(ctrl: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: ctrl,
        uID: TRAY_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let tip = win::wide("FloatLite");
    let count = tip.len().min(data.szTip.len());
    data.szTip[..count].copy_from_slice(&tip[..count]);
    data
}
