//! 全局事件队列 `Event` 与唤醒通知（工作线程 → 消息循环）。
use std::collections::VecDeque;
use std::sync::Mutex;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

use crate::ai::engine::WorkerEvent;
use crate::capture::CapturedImage;
use crate::core::protocol::ChildToShell;
use crate::core::selection::ToolbarButton;
use crate::platform::win;
use crate::selection::{SelectionMouseEvent, SelectionResultClick, SelectionWorkerEvent};

/// 用户在结果卡底部显式追问时交接的数据：首次任务提示、首次回答与追问（只在内存中流转到面板）。
pub(crate) struct SelectionAskRequest {
    pub(crate) prompt: String,
    pub(crate) answer: String,
    pub(crate) question: String,
}

impl std::fmt::Debug for SelectionAskRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectionAskRequest")
            .field("prompt_chars", &self.prompt.chars().count())
            .field("answer_chars", &self.answer.chars().count())
            .field("question_chars", &self.question.chars().count())
            .finish()
    }
}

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
    /// 全局鼠标钩子事件（只入队，不在钩子回调里做重活）。
    SelectionMouse(SelectionMouseEvent),
    /// 全局键盘钩子捕获 Esc（只认 Esc，不记录其它按键）。
    SelectionEscape,
    /// 鼠标抬起去抖结束，开始读取选区。
    SelectionCaptureNow,
    /// 划词 UI 定时器：Esc 关闭、复制状态恢复、动画刷新。
    SelectionTick,
    /// 选区捕获/一次性 AI 工作线程回传。
    SelectionWorker(SelectionWorkerEvent),
    SelectionToolbarClick(ToolbarButton),
    /// 右键工具条上的「朗读」按钮，打开声音菜单。
    SelectionToolbarVoiceMenu,
    SelectionResultClick(SelectionResultClick),
    /// 追问卡片里的发送按钮或 Ctrl+Enter。
    SelectionAskSubmit,
    /// 托盘菜单切换“划词助手”开关。
    ToggleSelection,
    /// 划词结果中的“去配置”请求打开 AI 配置页。
    OpenConfig,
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
