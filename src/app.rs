use std::ptr;
use std::time::Instant;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, PostMessageW, PostQuitMessage,
    SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON, MF_SEPARATOR, MF_STRING, MSG,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_DESTROY, WM_HOTKEY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WS_OVERLAPPED,
};

use crate::cli::Cli;
use crate::events::{pop_event, push_event, Event};
use crate::logging;
use crate::platform::{tray, win};
use crate::ui::{orb, panel};

const HOTKEY_ID: i32 = 1;
const MENU_OPEN: u32 = 1;
const MENU_QUIT: u32 = 2;
const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.ico");

/// 进程入口：解析参数、初始化日志，然后进入壳的主流程。
pub fn run_from_env() {
    let started = Instant::now();
    let cli = match Cli::parse_env() {
        Ok(cli) => cli,
        Err(err) => {
            win::error_box("FloatLite", &err);
            return;
        }
    };
    match logging::init(cli.log_file.clone(), started) {
        Ok(path) => log::info!("shell: log file {}", path.display()),
        Err(err) => win::error_box("FloatLite", &format!("初始化日志失败：{err}")),
    }
    if let Err(err) = run(cli) {
        log::error!("fatal: {err}");
        win::error_box("FloatLite", &err);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    cli.check_runtime_support()?;
    if let Some(url) = &cli.dev_url {
        log::info!("shell: dev mode, url={url}");
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let hinstance = win::hinstance();
    let icon = win::load_icon(ICON_BYTES).ok_or_else(|| "解析 assets/icon.ico 失败".to_string())?;

    win::register_class("FloatLiteControl", Some(ctrl_wndproc), icon, hinstance)?;
    win::register_class("FloatLiteOrb", Some(orb::wndproc), icon, hinstance)?;
    win::register_class("FloatLitePanel", Some(panel::wndproc), icon, hinstance)?;

    let class = win::wide("FloatLiteControl");
    let title = win::wide("FloatLite");
    let ctrl_hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| format!("创建控制窗口失败：{err}"))?;

    let orb_hwnd = match orb::create(hinstance) {
        Ok(hwnd) => hwnd,
        Err(err) => {
            unsafe {
                let _ = DestroyWindow(ctrl_hwnd);
                let _ = DestroyIcon(icon);
            }
            return Err(err);
        }
    };

    let tray_added = tray::add(ctrl_hwnd, icon);
    let hotkey_ok = unsafe {
        RegisterHotKey(
            None,
            HOTKEY_ID,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_SPACE.0 as u32,
        )
        .is_ok()
    };
    log::info!("shell: windows ready (tray={tray_added}, hotkey={hotkey_ok})");

    let mut state = State {
        ctrl_hwnd,
        orb_hwnd,
        panel: None,
        icon,
        tray_added,
        hotkey_ok,
        dev_url: cli.dev_url,
        devtools: cli.devtools,
    };

    let mut msg = MSG::default();
    let mut running = true;
    while running {
        let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if status.0 <= 0 {
            break;
        }
        if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
            log::info!("hotkey: Ctrl+Shift+Space");
            push_event(Event::TogglePanel);
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while running {
            let Some(event) = pop_event() else {
                break;
            };
            state.handle(event, &mut running);
        }
    }
    state.shutdown();
    log::info!("shell: exiting");
    Ok(())
}

struct State {
    ctrl_hwnd: HWND,
    orb_hwnd: HWND,
    panel: Option<panel::Panel>,
    icon: HICON,
    tray_added: bool,
    hotkey_ok: bool,
    dev_url: Option<String>,
    devtools: bool,
}

impl State {
    fn handle(&mut self, event: Event, running: &mut bool) {
        match event {
            Event::TogglePanel => {
                log::debug!("event: TogglePanel");
                if self.panel.is_some() {
                    self.close_panel();
                } else {
                    self.open_panel();
                }
            }
            Event::OpenPanel => self.open_panel(),
            Event::ClosePanel => self.close_panel(),
            Event::DragPanel => {
                if let Some(panel) = &self.panel {
                    panel.begin_drag();
                }
            }
            Event::Ping => {
                if let Some(panel) = &self.panel {
                    panel.ping();
                }
            }
            Event::ShowMenu => self.show_menu(),
            Event::Quit => *running = false,
        }
    }

    fn open_panel(&mut self) {
        if self.panel.is_some() {
            self.focus_panel();
            return;
        }
        let started = Instant::now();
        log::info!("panel: open begin");
        match panel::Panel::open(self.orb_hwnd, self.dev_url.as_deref(), self.devtools) {
            Ok(panel) => {
                log::info!(
                    "panel: webview ready in {} ms",
                    started.elapsed().as_millis()
                );
                self.panel = Some(panel);
                self.focus_panel();
                log::info!("panel: shown in {} ms", started.elapsed().as_millis());
            }
            Err(err) => {
                log::error!("panel: open failed: {err}");
                win::error_box("FloatLite", &err);
            }
        }
    }

    fn focus_panel(&self) {
        if let Some(panel) = &self.panel {
            panel.focus();
        }
    }

    fn close_panel(&mut self) {
        if self.panel.is_none() {
            return;
        }
        let started = Instant::now();
        log::info!("panel: close begin");
        // drop 会先销毁 WebView2 控制器，再销毁面板窗口。
        drop(self.panel.take());
        // WebView2 退出后宿主堆里仍留有已释放但未归还 OS 的页面（私有提交约 30+ MB）。
        // 主动修剪工作集，让常驻壳的私有工作集回到 1 MB 级；页面转入备用列表，内存压力下可回收。
        unsafe {
            let _ = EmptyWorkingSet(GetCurrentProcess());
        }
        log::info!("panel: closed in {} ms", started.elapsed().as_millis());
    }

    fn show_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let open = win::wide("打开面板");
            let quit = win::wide("退出 FloatLite");
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN as usize, PCWSTR(open.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, PCWSTR(quit.as_ptr()));
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(self.orb_hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                point.x,
                point.y,
                Some(0),
                self.orb_hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.orb_hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            match chosen.0 as u32 {
                MENU_OPEN => push_event(Event::OpenPanel),
                MENU_QUIT => push_event(Event::Quit),
                _ => {}
            }
        }
    }

    fn shutdown(&mut self) {
        self.close_panel();
        if self.tray_added {
            tray::remove(self.ctrl_hwnd, self.icon);
            self.tray_added = false;
        }
        if self.hotkey_ok {
            unsafe {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            }
            self.hotkey_ok = false;
        }
        unsafe {
            let _ = DestroyWindow(self.orb_hwnd);
            let _ = DestroyWindow(self.ctrl_hwnd);
            if !self.icon.0.is_null() {
                let _ = DestroyIcon(self.icon);
                self.icon = HICON(ptr::null_mut());
            }
        }
        log::info!("shell: shutdown complete");
    }
}

unsafe extern "system" fn ctrl_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        win::WM_APP_TRAY => {
            match lparam.0 as u32 {
                WM_LBUTTONUP => push_event(Event::TogglePanel),
                WM_RBUTTONUP => push_event(Event::ShowMenu),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
