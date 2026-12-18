use std::collections::VecDeque;
use std::sync::Mutex;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

use crate::ai::engine::WorkerEvent;
use crate::capture::CapturedImage;
use crate::core::protocol::ChildToShell;
use crate::platform::win;

/// 全屏选区窗口的结束方式。
#[derive(Debug)]
pub(crate) enum RegionOutcome {
    /// 确认选区：携带裁剪后的图片。
    Confirm(CapturedImage),
    /// 已把选区写入剪贴板，不附加到输入框。
    Copy,
    /// 复制到剪贴板失败。
    CopyFailed(String),
    /// 用户取消（Esc / 取消按钮 / 关闭窗口）。
    Cancel,
}

/// 所有窗口过程只做一件事：把事件压进这个队列。
/// 真正的状态变更只在主消息循环里串行执行，避免重入与嵌套消息泵。
#[derive(Debug)]
pub(crate) enum Event {
    TogglePanel,
    OpenPanel,
    ClosePanel,
    RetryPanel,
    OpenLog,
    ShowMenu,
    Quit,
    ChildMessage {
        pid: u32,
        message: ChildToShell,
    },
    ChildExited {
        pid: u32,
    },
    AiWorker(WorkerEvent),
    Tick,
    /// 截图延时结束，执行屏幕抓取。
    CaptureNow,
    /// 全屏选区窗口关闭。
    RegionFinished(RegionOutcome),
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

/// 后台线程把 AI 事件入队后唤醒壳主线程的消息循环。
pub(crate) fn push_event_wake(event: Event, main_thread: u32) {
    push_event(event);
    unsafe {
        let _ = PostThreadMessageW(main_thread, win::WM_APP_WAKE, WPARAM(0), LPARAM(0));
    }
}
