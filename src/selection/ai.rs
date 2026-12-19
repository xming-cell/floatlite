//! 006a 一次性划词请求：固定提示 + 选区文本，不读写会话历史，不写日志中的文本。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use serde_json::Value;

use crate::ai::config;
use crate::ai::credentials;
use crate::ai::engine;
use crate::ai::http::{self, HttpError, HttpErrorKind, HttpTimeouts};
use crate::ai::sse::SseParser;
use crate::core::selection::{quick_chat_body, SelectionAction, MAX_RESULT_CHARS};
use crate::events::{push_event_wake, Event};
use crate::selection::{SelectionAiOutcome, SelectionWorkerEvent};

const ERROR_BODY_LIMIT: usize = 64 * 1024;

/// 启动后台线程执行一次划词请求。`cancel` 由控制器持有，用于关闭/切换时中止。
pub(crate) fn spawn(
    action: SelectionAction,
    text: String,
    seq: u64,
    cancel: Arc<AtomicBool>,
    main_thread: u32,
) {
    let spawned = thread::Builder::new()
        .name("selection-ai".to_string())
        .spawn(move || {
            log::info!("selection: ai {} started", action.key());
            let outcome = run_request(action, &text, seq, &cancel, main_thread);
            match &outcome {
                SelectionAiOutcome::Done => log::info!("selection: ai {} done", action.key()),
                SelectionAiOutcome::Unconfigured => {
                    log::info!("selection: ai {} unconfigured", action.key())
                }
                SelectionAiOutcome::Failed(_) => {
                    log::warn!("selection: ai {} failed", action.key())
                }
            }
            push_event_wake(
                Event::SelectionWorker(SelectionWorkerEvent::AiFinished { seq, outcome }),
                main_thread,
            );
        });
    if spawned.is_err() {
        log::warn!("selection: 无法创建 AI 请求线程");
        push_event_wake(
            Event::SelectionWorker(SelectionWorkerEvent::AiFinished {
                seq,
                outcome: SelectionAiOutcome::Failed("无法创建请求线程".to_string()),
            }),
            main_thread,
        );
    }
}

fn run_request(
    action: SelectionAction,
    text: &str,
    seq: u64,
    cancel: &Arc<AtomicBool>,
    main_thread: u32,
) -> SelectionAiOutcome {
    let Some(settings) = config::load(&config::default_path()) else {
        return SelectionAiOutcome::Unconfigured;
    };
    let key = match credentials::get() {
        Ok(Some(key)) => key,
        Ok(None) => return SelectionAiOutcome::Unconfigured,
        Err(_) => return SelectionAiOutcome::Failed("读取 Windows 凭据管理器失败".to_string()),
    };
    let url = match settings.chat_url() {
        Ok(url) => url,
        Err(message) => return SelectionAiOutcome::Failed(message),
    };
    let body = match quick_chat_body(action, text, &settings.model) {
        Ok(body) => body,
        Err(message) => return SelectionAiOutcome::Failed(message),
    };

    let (authorization, extra_headers) = engine::chat_headers(&key);
    let mut headers: Vec<(&str, &str)> = vec![("Authorization", authorization.as_str())];
    for (name, value) in &extra_headers {
        headers.push((name, value.as_str()));
    }
    let mut parser = SseParser::new();
    let mut state = QuickStreamState::default();
    let result = http::request(
        "POST",
        &url,
        &headers,
        Some(body.as_bytes()),
        HttpTimeouts::default(),
        cancel,
        |head, chunk| {
            if cancel.load(Ordering::Relaxed) {
                return Err(HttpError::cancelled());
            }
            if !(200..300).contains(&head.status) {
                engine::append_limited(&mut state.error_body, chunk, ERROR_BODY_LIMIT);
                return Ok(());
            }
            if state.done || state.stream_error.is_some() {
                return Ok(());
            }
            for event in parser.feed(chunk) {
                process_event(event, &mut state, seq, cancel, main_thread);
                if state.done || state.stream_error.is_some() || state.truncated {
                    break;
                }
            }
            Ok(())
        },
    );
    let cancelled = cancel.load(Ordering::Relaxed)
        || matches!(&result, Err(error) if error.kind == HttpErrorKind::Cancelled);
    if matches!(&result, Ok(head) if (200..300).contains(&head.status)) {
        if let Some(event) = parser.finish() {
            if event.data == "[DONE]" {
                state.done = true;
            } else if !event.data.is_empty() && !state.truncated {
                process_event(event, &mut state, seq, cancel, main_thread);
            }
        }
    }
    if state.truncated {
        return SelectionAiOutcome::Done;
    }
    if cancelled {
        return SelectionAiOutcome::Failed("已停止生成".to_string());
    }
    match result {
        Err(error) => SelectionAiOutcome::Failed(engine::http_error_to_ui(&error).message),
        Ok(head) => {
            if !(200..300).contains(&head.status) {
                SelectionAiOutcome::Failed(engine::status_error(&head, &state.error_body).message)
            } else if let Some(message) = state.stream_error {
                SelectionAiOutcome::Failed(message)
            } else if state.got_text || state.done {
                SelectionAiOutcome::Done
            } else {
                SelectionAiOutcome::Failed("服务返回了空响应".to_string())
            }
        }
    }
}

#[derive(Debug, Default)]
struct QuickStreamState {
    error_body: Vec<u8>,
    done: bool,
    got_text: bool,
    stream_error: Option<String>,
    result_chars: usize,
    truncated: bool,
}

fn process_event(
    event: crate::ai::sse::SseEvent,
    state: &mut QuickStreamState,
    seq: u64,
    cancel: &Arc<AtomicBool>,
    main_thread: u32,
) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    if event.data == "[DONE]" {
        state.done = true;
        return;
    }
    let Ok(value) = serde_json::from_str::<Value>(&event.data) else {
        return;
    };
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("服务返回了错误");
        state.stream_error = Some(engine::sanitize_error_text(message));
        return;
    }
    let Some(choices) = value.get("choices").and_then(Value::as_array) else {
        return;
    };
    for choice in choices {
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            if !reason.is_empty() {
                state.done = true;
            }
        }
        let delta = choice
            .get("delta")
            .and_then(|delta| delta.get("content"))
            .and_then(Value::as_str)
            .or_else(|| {
                choice
                    .get("message")
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_str)
            });
        if let Some(delta) = delta {
            if delta.is_empty() {
                continue;
            }
            state.got_text = true;
            let remaining = MAX_RESULT_CHARS.saturating_sub(state.result_chars);
            if remaining == 0 {
                state.truncated = true;
                cancel.store(true, Ordering::Relaxed);
                return;
            }
            let chars = delta.chars().count();
            let part = if chars <= remaining {
                delta.to_string()
            } else {
                state.truncated = true;
                cancel.store(true, Ordering::Relaxed);
                delta.chars().take(remaining).collect::<String>()
            };
            state.result_chars += part.chars().count();
            push_event_wake(
                Event::SelectionWorker(SelectionWorkerEvent::AiDelta { seq, delta: part }),
                main_thread,
            );
        }
    }
}
