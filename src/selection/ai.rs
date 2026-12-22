//! 006c 一次性划词请求：上下文/目标语言提示、思考开关回退、阶段计时；不写历史与文本日志。
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use serde_json::Value;

use crate::ai::config;
use crate::ai::credentials;
use crate::ai::engine;
use crate::ai::http::{self, HttpError, HttpErrorKind, HttpTimeouts};
use crate::ai::sse::SseParser;
use crate::core::selection::{quick_chat_body, SelectionRequest, MAX_RESULT_CHARS};
use crate::events::{push_event_wake, Event};
use crate::selection::{SelectionAiOutcome, SelectionWorkerEvent};

const ERROR_BODY_LIMIT: usize = 64 * 1024;

/// 进程内记录明确拒绝 `enable_thinking` 的模型，后续请求直接不带该字段；不写配置文件。
fn thinking_cache() -> &'static Mutex<HashSet<String>> {
    static CACHE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) fn thinking_supported(model: &str) -> bool {
    thinking_cache()
        .lock()
        .map(|cache| !cache.contains(model))
        .unwrap_or(true)
}

pub(crate) fn mark_thinking_unsupported(model: &str) {
    if let Ok(mut cache) = thinking_cache().lock() {
        cache.insert(model.to_string());
    }
}

#[cfg(test)]
pub(crate) fn reset_thinking_cache() {
    if let Ok(mut cache) = thinking_cache().lock() {
        cache.clear();
    }
}

/// 启动后台线程执行一次划词请求。`cancel` 由控制器持有，用于关闭/停止/切换时中止。
pub(crate) fn spawn(
    request: SelectionRequest,
    seq: u64,
    cancel: Arc<AtomicBool>,
    click_ms: Option<u64>,
    capture_ms: Option<u64>,
    main_thread: u32,
) {
    let action = request.action;
    let spawned = thread::Builder::new()
        .name("selection-ai".to_string())
        .spawn(move || {
            log::info!("selection: ai {} started", action.key());
            let outcome = run_request(&request, seq, &cancel, click_ms, capture_ms, main_thread);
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

#[derive(Debug, Default)]
struct StreamTiming {
    headers_ms: Option<u64>,
    first_reasoning_ms: Option<u64>,
    first_content_ms: Option<u64>,
}

fn run_request(
    request: &SelectionRequest,
    seq: u64,
    cancel: &Arc<AtomicBool>,
    click_ms: Option<u64>,
    capture_ms: Option<u64>,
    main_thread: u32,
) -> SelectionAiOutcome {
    let thread_start = Instant::now();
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
    let model = settings.model.clone();
    let mut enable_thinking = if thinking_supported(&model) {
        Some(false)
    } else {
        None
    };
    loop {
        let body = match quick_chat_body(request, &model, enable_thinking) {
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
        let mut timing = StreamTiming::default();
        let request_started = Instant::now();
        let result = http::request(
            "POST",
            &url,
            &headers,
            Some(body.as_bytes()),
            HttpTimeouts::default(),
            http::RedirectPolicy::Never,
            cancel,
            |head, chunk| {
                if timing.headers_ms.is_none() {
                    timing.headers_ms = Some(request_started.elapsed().as_millis() as u64);
                }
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
                    process_event(
                        event,
                        &mut state,
                        seq,
                        cancel,
                        main_thread,
                        request_started,
                        &mut timing,
                    );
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
                    process_event(
                        event,
                        &mut state,
                        seq,
                        cancel,
                        main_thread,
                        request_started,
                        &mut timing,
                    );
                }
            }
        }
        let retry_thinking = matches!(&result, Ok(head) if matches!(head.status, 400 | 422))
            && enable_thinking == Some(false)
            && !state.got_text;
        let total_ms = click_ms.unwrap_or(0) + thread_start.elapsed().as_millis() as u64;
        let request_ms =
            click_ms.unwrap_or(0) + request_started.duration_since(thread_start).as_millis() as u64;
        log::info!(
            "selection: timing action={} click_ms={} capture_ms={} request_ms={} headers_ms={} first_reasoning_ms={} first_content_ms={} total_ms={} thinking={}",
            request.action.key(),
            click_ms.unwrap_or(0),
            capture_ms.unwrap_or(0),
            request_ms,
            timing.headers_ms.unwrap_or(0),
            timing.first_reasoning_ms.unwrap_or(0),
            timing.first_content_ms.unwrap_or(0),
            total_ms,
            if enable_thinking.is_some() { "off" } else { "none" },
        );
        if retry_thinking {
            mark_thinking_unsupported(&model);
            enable_thinking = None;
            log::info!("selection: enable_thinking rejected, retrying without flag");
            continue;
        }
        if state.truncated {
            return SelectionAiOutcome::Done;
        }
        if cancelled {
            return if state.got_text {
                SelectionAiOutcome::Done
            } else {
                SelectionAiOutcome::Failed("已停止生成".to_string())
            };
        }
        return match result {
            Err(error) => SelectionAiOutcome::Failed(engine::http_error_to_ui(&error).message),
            Ok(head) => {
                if !(200..300).contains(&head.status) {
                    SelectionAiOutcome::Failed(
                        engine::status_error(&head, &state.error_body).message,
                    )
                } else if let Some(message) = state.stream_error {
                    SelectionAiOutcome::Failed(message)
                } else if state.got_text || state.done {
                    SelectionAiOutcome::Done
                } else {
                    SelectionAiOutcome::Failed("服务返回了空响应".to_string())
                }
            }
        };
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

#[allow(clippy::too_many_arguments)]
fn process_event(
    event: crate::ai::sse::SseEvent,
    state: &mut QuickStreamState,
    seq: u64,
    cancel: &Arc<AtomicBool>,
    main_thread: u32,
    request_started: Instant,
    timing: &mut StreamTiming,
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
        let delta_object = choice.get("delta");
        let reasoning = delta_object
            .and_then(|delta| {
                delta
                    .get("reasoning_content")
                    .or_else(|| delta.get("reasoning"))
            })
            .and_then(Value::as_str);
        if let Some(reasoning) = reasoning {
            if !reasoning.is_empty() && timing.first_reasoning_ms.is_none() {
                timing.first_reasoning_ms = Some(request_started.elapsed().as_millis() as u64);
            }
        }
        let delta = delta_object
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
            if timing.first_content_ms.is_none() {
                timing.first_content_ms = Some(request_started.elapsed().as_millis() as u64);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thinking_cache_marks_models_unsupported_until_reset() {
        let model = "unit-test-model-thinking-cache";
        assert!(thinking_supported(model));
        mark_thinking_unsupported(model);
        assert!(!thinking_supported(model));
        assert!(thinking_supported("another-unit-test-model"));
        reset_thinking_cache();
        assert!(thinking_supported(model));
    }
}
