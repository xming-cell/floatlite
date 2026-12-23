//! 壳侧面板子进程管理：拉起/超时/退出宽限、stdin 行 JSON 写入线程、子进程消息回传。
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

use crate::ai::protocol::AiEvent;
use crate::cli::Cli;
use crate::core::layout::Rect;
use crate::core::protocol::{decode_child, encode_shell, ShellToChild};
use crate::events::{push_event, Event};
use crate::platform::win;

/// 子进程退出时 WebView2 需要数百毫秒收尾，给足时间避免误杀。
const SHUTDOWN_GRACE: Duration = Duration::from_millis(2000);

/// 壳持有 `--panel` 子进程及其标准流；子进程输出经事件队列回到主线程。
pub(crate) struct PanelHost {
    child: Child,
    stdin: Option<ChildStdin>,
    pid: u32,
    pub(crate) ready: bool,
}

impl PanelHost {
    pub(crate) fn spawn(cli: &Cli, main_thread: u32) -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|err| format!("找不到当前可执行文件：{err}"))?;
        let mut command = Command::new(exe);
        command.arg("--panel");
        if let Some(url) = &cli.dev_url {
            command.arg("--dev-url").arg(url);
        }
        if cli.devtools {
            command.arg("--devtools");
        }
        if let Some(log_file) = &cli.log_file {
            command.arg("--log-file").arg(log_file);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW.0);
        }
        let mut child = command
            .spawn()
            .map_err(|err| format!("启动面板子进程失败：{err}"))?;
        let pid = child.id();
        let stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("面板子进程缺少标准输入".to_string());
            }
        };
        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("面板子进程缺少标准输出".to_string());
            }
        };
        let spawned = thread::Builder::new()
            .name("panel-stdout".to_string())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match decode_child(trimmed) {
                        Some(message) => push_event(Event::ChildMessage { pid, message }),
                        None => log::warn!("panel: 忽略无法识别的子进程输出"),
                    }
                    wake_main_thread(main_thread);
                }
                push_event(Event::ChildExited { pid });
                wake_main_thread(main_thread);
            });
        if let Err(err) = spawned {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("启动面板输出线程失败：{err}"));
        }
        log::info!("panel: child spawned pid={pid}");
        Ok(Self {
            child,
            stdin: Some(stdin),
            pid,
            ready: false,
        })
    }

    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    pub(crate) fn prepare(&mut self, rect: Rect, dpi: u32) {
        self.send(ShellToChild::Prepare { rect, dpi });
    }

    pub(crate) fn show(&mut self) {
        self.send(ShellToChild::Show);
    }

    pub(crate) fn hide(&mut self) {
        self.send(ShellToChild::Hide);
    }

    pub(crate) fn ai(&mut self, event: AiEvent) {
        self.send(ShellToChild::AiEvent(Box::new(event)));
    }

    pub(crate) fn open_config(&mut self) {
        self.send(ShellToChild::OpenConfig);
    }

    pub(crate) fn start_ask(&mut self, prompt: &str, answer: &str, question: &str) {
        self.send(ShellToChild::StartAsk {
            prompt: prompt.to_string(),
            answer: answer.to_string(),
            question: question.to_string(),
        });
    }

    pub(crate) fn image_data(&mut self, attachment_id: &str, data: Option<String>) {
        self.send(ShellToChild::ImageData {
            attachment_id: attachment_id.to_string(),
            data,
        });
    }

    pub(crate) fn shutdown(&mut self) {
        self.send(ShellToChild::Quit);
        // 关闭 stdin：即使子进程漏读了 quit，读到 EOF 也会自行退出。
        self.stdin = None;
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        break;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        log::warn!("panel: 子进程未在期限内退出，已强制结束 pid={}", self.pid);
    }

    fn send(&mut self, message: ShellToChild) {
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        let line = encode_shell(&message);
        if let Err(err) = stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()) {
            log::warn!("panel: 写入子进程标准输入失败：{err}");
        }
    }
}

impl Drop for PanelHost {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn wake_main_thread(main_thread: u32) {
    unsafe {
        let _ = PostThreadMessageW(main_thread, win::WM_APP_WAKE, WPARAM(0), LPARAM(0));
    }
}
