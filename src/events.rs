use std::collections::VecDeque;
use std::sync::Mutex;

/// 所有窗口过程只做一件事：把事件压进这个队列。
/// 真正的状态变更只在主消息循环里串行执行，避免重入与嵌套消息泵。
#[derive(Debug)]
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
