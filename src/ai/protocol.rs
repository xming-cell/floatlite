//! 前端 ↔ Rust AI IPC 协议：`AiRequest` / `AiEvent` 编解码与字段/长度校验。
use serde_json::{json, Value};

use super::config::{MAX_CONTEXT_LIMIT, MAX_MODEL_CHARS, MIN_CONTEXT_LIMIT};
use super::context::ContextUsage;
use super::history::{
    valid_id, Session, SessionOrigin, SessionSummary, Source, ToolTrace, MAX_IMAGE_DIMENSION,
    MAX_IMAGE_THUMBNAIL_CHARS,
};
use crate::core::selection_cards::ask_handoff;

pub(crate) const MAX_PROMPT_CHARS: usize = 200_000;
pub(crate) const MAX_MODEL_LIST_ITEMS: usize = 2000;
const MAX_QUERY_CHARS: usize = 200;
const MAX_KEY_CHARS: usize = 4096;
const MAX_ERROR_CHARS: usize = 300;
const MAX_NOTICE_CHARS: usize = 300;

/// 待发图片附件（图片数据只在壳进程内存里，面板只看到缩略图）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ImageAttachment {
    pub(crate) id: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) thumbnail: String,
}

/// 待发图片附件 id：只允许引擎生成的 `img-` + 纯数字。
pub(crate) fn valid_attachment_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("img-") else {
        return false;
    };
    !rest.is_empty() && rest.len() <= 20 && rest.bytes().all(|byte| byte.is_ascii_digit())
}

/// 前端经白名单 IPC 发来的 AI 请求（子进程转给壳进程）。
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum AiRequest {
    Status,
    Sync,
    /// Persist the current composer text (unsent draft); never logged.
    DraftSet {
        text: String,
    },
    Send {
        session_id: Option<String>,
        text: String,
        attachment_id: Option<String>,
        /// 本次是否联网搜索；`None` 用配置里的开关值。
        web_search: Option<bool>,
    },
    Regenerate {
        session_id: String,
    },
    Stop,
    HistoryList {
        query: Option<String>,
    },
    HistoryGet {
        session_id: String,
    },
    HistoryDelete {
        session_id: String,
    },
    HistoryClear,
    ConfigSave {
        base_url: String,
        model: String,
        key: Option<String>,
        context_limit: Option<u32>,
    },
    ConfigTest {
        base_url: String,
        model: String,
        key: Option<String>,
    },
    ModelList {
        base_url: String,
    },
    NewChat,
    /// 划词追问：以「首次任务 + 已有回答 + 追问」新建会话（计入历史）。
    Ask {
        prompt: String,
        answer: String,
        question: String,
    },
    KeyGet,
    KeyClear,
    AttachmentClear,
    /// 只切换联网搜索开关（写入配置以便重启保持），不动接口地址与密钥。
    WebSearchSet {
        enabled: bool,
    },
}

impl std::fmt::Debug for AiRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AiRequest::Status => f.write_str("Status"),
            AiRequest::Sync => f.write_str("Sync"),
            AiRequest::DraftSet { text } => f
                .debug_struct("DraftSet")
                .field("text_chars", &text.chars().count())
                .finish(),
            AiRequest::Send {
                session_id,
                text,
                attachment_id,
                web_search,
            } => f
                .debug_struct("Send")
                .field("session_id", session_id)
                .field("text_chars", &text.chars().count())
                .field("has_attachment", &attachment_id.is_some())
                .field("web_search", web_search)
                .finish(),
            AiRequest::Regenerate { session_id } => f
                .debug_struct("Regenerate")
                .field("session_id", session_id)
                .finish(),
            AiRequest::Stop => f.write_str("Stop"),
            AiRequest::HistoryList { query } => f
                .debug_struct("HistoryList")
                .field("has_query", &query.is_some())
                .finish(),
            AiRequest::HistoryGet { session_id } => f
                .debug_struct("HistoryGet")
                .field("session_id", session_id)
                .finish(),
            AiRequest::HistoryDelete { session_id } => f
                .debug_struct("HistoryDelete")
                .field("session_id", session_id)
                .finish(),
            AiRequest::HistoryClear => f.write_str("HistoryClear"),
            AiRequest::ConfigSave {
                base_url,
                model,
                key,
                context_limit,
            } => f
                .debug_struct("ConfigSave")
                .field("base_url", base_url)
                .field("model", model)
                .field("context_limit", context_limit)
                .field("key", &key.as_ref().map(|_| "[redacted]"))
                .finish(),
            AiRequest::ConfigTest {
                base_url,
                model,
                key,
            } => f
                .debug_struct("ConfigTest")
                .field("base_url", base_url)
                .field("model", model)
                .field("key", &key.as_ref().map(|_| "[redacted]"))
                .finish(),
            AiRequest::ModelList { base_url } => f
                .debug_struct("ModelList")
                .field("base_url", base_url)
                .finish(),
            AiRequest::NewChat => f.write_str("NewChat"),
            AiRequest::Ask {
                prompt,
                answer,
                question,
            } => f
                .debug_struct("Ask")
                .field("prompt_chars", &prompt.chars().count())
                .field("answer_chars", &answer.chars().count())
                .field("question_chars", &question.chars().count())
                .finish(),
            AiRequest::KeyGet => f.write_str("KeyGet"),
            AiRequest::KeyClear => f.write_str("KeyClear"),
            AiRequest::AttachmentClear => f.write_str("AttachmentClear"),
            AiRequest::WebSearchSet { enabled } => f
                .debug_struct("WebSearchSet")
                .field("enabled", enabled)
                .finish(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct UiError {
    pub(crate) message: String,
    pub(crate) action: Option<String>,
    pub(crate) retry_after_seconds: Option<u64>,
}

impl std::fmt::Debug for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiError")
            .field("message", &self.message)
            .field("action", &self.action)
            .field("retry_after_seconds", &self.retry_after_seconds)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestResult {
    pub(crate) ok: bool,
    pub(crate) model: Option<String>,
    pub(crate) latency_ms: u64,
    pub(crate) https: bool,
    pub(crate) message: String,
    pub(crate) action: Option<String>,
    pub(crate) retry_after_seconds: Option<u64>,
}

/// 联网检索阶段；done 时 sources 与 hits 一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchPhase {
    Searching,
    Supplementing,
    Reading,
    Done,
    Failed,
}

impl SearchPhase {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Searching => "searching",
            Self::Supplementing => "supplementing",
            Self::Reading => "reading",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "searching" => Some(Self::Searching),
            "supplementing" => Some(Self::Supplementing),
            "reading" => Some(Self::Reading),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelListResult {
    pub(crate) ok: bool,
    pub(crate) models: Vec<String>,
    pub(crate) truncated: bool,
    pub(crate) message: String,
}

/// 壳进程发给面板的 AI 事件。
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum AiEvent {
    Sync {
        configured: bool,
        has_key: bool,
        base_url: String,
        model: String,
        context_limit: Option<u32>,
        context_usage: Option<ContextUsage>,
        active_session: Option<Session>,
        active_state: String,
        pending_attachment: Option<ImageAttachment>,
        /// 联网搜索开关当前值。
        web_search: bool,
        /// Persisted composer text for the next panel page (unsent draft).
        draft: String,
    },
    /// 联网检索状态（含阶段、provider / 条数 / 耗时 / 注入 token 粗估与来源元数据；不含检索词）。
    SearchStatus {
        session_id: String,
        phase: SearchPhase,
        provider: String,
        hits: usize,
        elapsed_ms: u64,
        /// 本次注入块的 token 粗估（与前端 `context.ts` 同口径），用于 007a「本次检索资料」明细。
        injection_tokens: u32,
        /// done 时为最终最多 8 条来源；searching / failed 时为空。
        sources: Vec<Source>,
    },
    ContextUsage {
        session_id: String,
        usage: ContextUsage,
    },
    Session {
        session: Session,
        state: String,
    },
    Sessions {
        sessions: Vec<SessionSummary>,
    },
    Delta {
        session_id: String,
        index: usize,
        delta: String,
    },
    /// 丢弃当前助手消息已流出的正文（模型改用工具或回退固定管线时）。
    DeltaReset {
        session_id: String,
        index: usize,
    },
    /// 本地只读工具执行痕迹（名称、状态与截断后的输入/输出；不含网页工具参数/正文）。
    ToolTrace {
        session_id: String,
        index: usize,
        trace: ToolTrace,
    },
    ChatState {
        session_id: String,
        state: String,
        error: Option<UiError>,
    },
    TestResult(TestResult),
    ModelListResult(ModelListResult),
    Key {
        key: Option<String>,
    },
    Error {
        op: String,
        message: String,
    },
    Attachment {
        attachment: Option<ImageAttachment>,
    },
    Notice {
        level: String,
        message: String,
    },
}

impl std::fmt::Debug for AiEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AiEvent::Sync {
                configured,
                has_key,
                base_url,
                model,
                context_limit,
                context_usage,
                active_session,
                active_state,
                pending_attachment,
                web_search,
                draft,
            } => f
                .debug_struct("Sync")
                .field("configured", configured)
                .field("has_key", has_key)
                .field("base_url", base_url)
                .field("model", model)
                .field("context_limit", context_limit)
                .field("has_context_usage", &context_usage.is_some())
                .field("active_session", &active_session.as_ref().map(|s| &s.id))
                .field("active_state", active_state)
                .field("has_attachment", &pending_attachment.is_some())
                .field("web_search", web_search)
                .field("draft_chars", &draft.chars().count())
                .finish(),
            AiEvent::SearchStatus {
                session_id,
                phase,
                provider,
                hits,
                elapsed_ms,
                injection_tokens,
                sources,
            } => f
                .debug_struct("SearchStatus")
                .field("session_id", session_id)
                .field("phase", &phase.as_str())
                .field("provider", provider)
                .field("hits", hits)
                .field("elapsed_ms", elapsed_ms)
                .field("injection_tokens", injection_tokens)
                .field("source_count", &sources.len())
                .finish(),
            AiEvent::ContextUsage { session_id, usage } => f
                .debug_struct("ContextUsage")
                .field("session_id", session_id)
                .field("prompt_tokens", &usage.prompt_tokens)
                .field("request_message_count", &usage.request_message_count)
                .finish(),
            AiEvent::Session { session, state } => f
                .debug_struct("Session")
                .field("session", &session.id)
                .field("state", state)
                .finish(),
            AiEvent::Sessions { sessions } => f
                .debug_struct("Sessions")
                .field("count", &sessions.len())
                .finish(),
            AiEvent::Delta {
                session_id,
                index,
                delta,
            } => f
                .debug_struct("Delta")
                .field("session_id", session_id)
                .field("index", index)
                .field("delta_chars", &delta.chars().count())
                .finish(),
            AiEvent::DeltaReset { session_id, index } => f
                .debug_struct("DeltaReset")
                .field("session_id", session_id)
                .field("index", index)
                .finish(),
            AiEvent::ToolTrace {
                session_id,
                index,
                trace,
            } => f
                .debug_struct("ToolTrace")
                .field("session_id", session_id)
                .field("index", index)
                .field("trace", trace)
                .finish(),
            AiEvent::ChatState {
                session_id,
                state,
                error,
            } => f
                .debug_struct("ChatState")
                .field("session_id", session_id)
                .field("state", state)
                .field("error", error)
                .finish(),
            AiEvent::TestResult(result) => f.debug_tuple("TestResult").field(result).finish(),
            AiEvent::ModelListResult(result) => f
                .debug_struct("ModelListResult")
                .field("ok", &result.ok)
                .field("models", &result.models.len())
                .field("truncated", &result.truncated)
                .field("message", &result.message)
                .finish(),
            AiEvent::Key { key } => f
                .debug_struct("Key")
                .field("key", &key.as_ref().map(|_| "[redacted]"))
                .finish(),
            AiEvent::Error { op, message } => f
                .debug_struct("Error")
                .field("op", op)
                .field("message", message)
                .finish(),
            AiEvent::Attachment { attachment } => f
                .debug_struct("Attachment")
                .field("id", &attachment.as_ref().map(|a| &a.id))
                .finish(),
            AiEvent::Notice { level, message } => f
                .debug_struct("Notice")
                .field("level", level)
                .field("message", message)
                .finish(),
        }
    }
}

pub(crate) fn encode_request(request: &AiRequest) -> Value {
    match request {
        AiRequest::Status => json!({ "op": "status" }),
        AiRequest::Sync => json!({ "op": "sync" }),
        AiRequest::DraftSet { text } => json!({ "op": "draft_set", "text": text }),
        AiRequest::Send {
            session_id,
            text,
            attachment_id,
            web_search,
        } => {
            let mut value = json!({ "op": "send", "text": text });
            if let Some(id) = session_id {
                value["session_id"] = json!(id);
            }
            if let Some(id) = attachment_id {
                value["attachment_id"] = json!(id);
            }
            if let Some(enabled) = web_search {
                value["web_search"] = json!(enabled);
            }
            value
        }
        AiRequest::Regenerate { session_id } => {
            json!({ "op": "regenerate", "session_id": session_id })
        }
        AiRequest::Stop => json!({ "op": "stop" }),
        AiRequest::HistoryList { query } => match query {
            Some(query) => json!({ "op": "history_list", "query": query }),
            None => json!({ "op": "history_list" }),
        },
        AiRequest::HistoryGet { session_id } => {
            json!({ "op": "history_get", "session_id": session_id })
        }
        AiRequest::HistoryDelete { session_id } => {
            json!({ "op": "history_delete", "session_id": session_id })
        }
        AiRequest::HistoryClear => json!({ "op": "history_clear" }),
        AiRequest::ConfigSave {
            base_url,
            model,
            key,
            context_limit,
        } => {
            let mut value = json!({ "op": "config_save", "base_url": base_url, "model": model });
            if let Some(key) = key {
                value["key"] = json!(key);
            }
            if let Some(limit) = context_limit {
                value["context_limit"] = json!(limit);
            }
            value
        }
        AiRequest::ConfigTest {
            base_url,
            model,
            key,
        } => {
            let mut value = json!({ "op": "config_test", "base_url": base_url, "model": model });
            if let Some(key) = key {
                value["key"] = json!(key);
            }
            value
        }
        AiRequest::ModelList { base_url } => {
            json!({ "op": "model_list", "base_url": base_url })
        }
        AiRequest::NewChat => json!({ "op": "new_chat" }),
        AiRequest::Ask {
            prompt,
            answer,
            question,
        } => json!({
            "op": "ask",
            "prompt": prompt,
            "answer": answer,
            "question": question,
        }),
        AiRequest::KeyGet => json!({ "op": "key_get" }),
        AiRequest::KeyClear => json!({ "op": "key_clear" }),
        AiRequest::AttachmentClear => json!({ "op": "attachment_clear" }),
        AiRequest::WebSearchSet { enabled } => {
            json!({ "op": "web_search_set", "enabled": enabled })
        }
    }
}

pub(crate) fn decode_request(value: &Value) -> Option<AiRequest> {
    let op = value.get("op")?.as_str()?;
    match op {
        "status" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::Status)
        }
        "sync" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::Sync)
        }
        "draft_set" => {
            exact_keys(value, &["op", "text"])?;
            let text = value.get("text")?.as_str()?;
            if !super::draft::is_valid(text) {
                return None;
            }
            Some(AiRequest::DraftSet {
                text: text.to_string(),
            })
        }
        "send" => {
            allowed_keys(
                value,
                &["op", "text"],
                &["session_id", "attachment_id", "web_search"],
            )?;
            let text = value.get("text")?.as_str()?;
            if text.chars().count() > MAX_PROMPT_CHARS {
                return None;
            }
            let session_id = optional_id(value)?;
            let attachment_id = optional_field_id(value, "attachment_id")?;
            let web_search = match value.get("web_search") {
                None => None,
                Some(raw) => Some(raw.as_bool()?),
            };
            if text.is_empty() && attachment_id.is_none() {
                return None;
            }
            Some(AiRequest::Send {
                session_id,
                text: text.to_string(),
                attachment_id,
                web_search,
            })
        }
        "regenerate" | "history_get" | "history_delete" => {
            exact_keys(value, &["op", "session_id"])?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            Some(match op {
                "regenerate" => AiRequest::Regenerate {
                    session_id: session_id.to_string(),
                },
                "history_get" => AiRequest::HistoryGet {
                    session_id: session_id.to_string(),
                },
                _ => AiRequest::HistoryDelete {
                    session_id: session_id.to_string(),
                },
            })
        }
        "stop" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::Stop)
        }
        "history_list" => {
            allowed_keys(value, &["op"], &["query"])?;
            let query = match value.get("query") {
                Some(raw) => {
                    let text = raw.as_str()?;
                    if text.chars().count() > MAX_QUERY_CHARS {
                        return None;
                    }
                    Some(text.to_string())
                }
                None => None,
            };
            Some(AiRequest::HistoryList { query })
        }
        "history_clear" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::HistoryClear)
        }
        "config_save" => {
            allowed_keys(
                value,
                &["op", "base_url", "model"],
                &["key", "context_limit"],
            )?;
            let base_url = value.get("base_url")?.as_str()?;
            let model = value.get("model")?.as_str()?;
            if base_url.chars().count() > 2048 || model.chars().count() > 200 {
                return None;
            }
            let key = optional_key(value)?;
            let context_limit = optional_context_limit(value)?;
            Some(AiRequest::ConfigSave {
                base_url: base_url.to_string(),
                model: model.to_string(),
                key,
                context_limit,
            })
        }
        "config_test" => {
            allowed_keys(value, &["op", "base_url", "model"], &["key"])?;
            let base_url = value.get("base_url")?.as_str()?;
            let model = value.get("model")?.as_str()?;
            if base_url.chars().count() > 2048 || model.chars().count() > 200 {
                return None;
            }
            let key = optional_key(value)?;
            Some(AiRequest::ConfigTest {
                base_url: base_url.to_string(),
                model: model.to_string(),
                key,
            })
        }
        "model_list" => {
            exact_keys(value, &["op", "base_url"])?;
            let base_url = value.get("base_url")?.as_str()?;
            if base_url.chars().count() > 2048 {
                return None;
            }
            Some(AiRequest::ModelList {
                base_url: base_url.to_string(),
            })
        }
        "new_chat" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::NewChat)
        }
        "ask" => {
            exact_keys(value, &["op", "prompt", "answer", "question"])?;
            let prompt = value.get("prompt")?.as_str()?;
            let answer = value.get("answer")?.as_str()?;
            let question = value.get("question")?.as_str()?;
            ask_handoff(prompt, answer, question).ok()?;
            Some(AiRequest::Ask {
                prompt: prompt.to_string(),
                answer: answer.to_string(),
                question: question.to_string(),
            })
        }
        "key_get" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::KeyGet)
        }
        "key_clear" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::KeyClear)
        }
        "attachment_clear" => {
            exact_keys(value, &["op"])?;
            Some(AiRequest::AttachmentClear)
        }
        "web_search_set" => {
            exact_keys(value, &["op", "enabled"])?;
            Some(AiRequest::WebSearchSet {
                enabled: value.get("enabled")?.as_bool()?,
            })
        }
        _ => None,
    }
}

fn optional_id(value: &Value) -> Option<Option<String>> {
    optional_field_id(value, "session_id")
}

fn optional_field_id(value: &Value, field: &str) -> Option<Option<String>> {
    match value.get(field) {
        None => Some(None),
        Some(raw) => {
            let id = raw.as_str()?;
            if !valid_id(id) {
                return None;
            }
            Some(Some(id.to_string()))
        }
    }
}

fn optional_context_limit(value: &Value) -> Option<Option<u32>> {
    match value.get("context_limit") {
        None | Some(Value::Null) => Some(None),
        Some(raw) => {
            let n = raw.as_u64()?;
            if n < u64::from(MIN_CONTEXT_LIMIT) || n > u64::from(MAX_CONTEXT_LIMIT) {
                return None;
            }
            Some(Some(n as u32))
        }
    }
}

fn optional_key(value: &Value) -> Option<Option<String>> {
    match value.get("key") {
        None => Some(None),
        Some(raw) => {
            let key = raw.as_str()?;
            if key.chars().count() > MAX_KEY_CHARS || key.chars().any(|c| c.is_control()) {
                return None;
            }
            Some(Some(key.to_string()))
        }
    }
}

fn attachment_to_value(attachment: &ImageAttachment) -> Value {
    json!({
        "id": attachment.id,
        "width": attachment.width,
        "height": attachment.height,
        "thumbnail": attachment.thumbnail,
    })
}

fn attachment_from_value(value: &Value) -> Option<ImageAttachment> {
    exact_keys(value, &["id", "width", "height", "thumbnail"])?;
    let id = value.get("id")?.as_str()?;
    if !valid_id(id) {
        return None;
    }
    let width = value.get("width")?.as_u64()?;
    let height = value.get("height")?.as_u64()?;
    if width == 0
        || height == 0
        || width > u64::from(MAX_IMAGE_DIMENSION)
        || height > u64::from(MAX_IMAGE_DIMENSION)
    {
        return None;
    }
    let thumbnail = value.get("thumbnail")?.as_str()?;
    if !thumbnail.starts_with("data:image/")
        || thumbnail.chars().count() > MAX_IMAGE_THUMBNAIL_CHARS
    {
        return None;
    }
    Some(ImageAttachment {
        id: id.to_string(),
        width: width as u32,
        height: height as u32,
        thumbnail: thumbnail.to_string(),
    })
}

pub(crate) fn encode_event(event: &AiEvent) -> Value {
    match event {
        AiEvent::Sync {
            configured,
            has_key,
            base_url,
            model,
            context_limit,
            context_usage,
            active_session,
            active_state,
            pending_attachment,
            web_search,
            draft,
        } => json!({
            "type": "sync",
            "configured": configured,
            "has_key": has_key,
            "base_url": base_url,
            "model": model,
            "context_limit": context_limit,
            "context_usage": context_usage.as_ref().map(ContextUsage::to_value),
            "active_session": active_session.as_ref().map(Session::to_value),
            "active_state": active_state,
            "pending_attachment": pending_attachment.as_ref().map(attachment_to_value),
            "web_search": web_search,
            "draft": draft,
        }),
        AiEvent::SearchStatus {
            session_id,
            phase,
            provider,
            hits,
            elapsed_ms,
            injection_tokens,
            sources,
        } => json!({
            "type": "search_status",
            "session_id": session_id,
            "phase": phase.as_str(),
            "provider": provider,
            "hits": hits,
            "elapsed_ms": elapsed_ms,
            "injection_tokens": injection_tokens,
            "sources": sources.iter().map(Source::to_value).collect::<Vec<_>>(),
        }),
        AiEvent::ContextUsage { session_id, usage } => json!({
            "type": "context_usage",
            "session_id": session_id,
            "prompt_tokens": usage.prompt_tokens,
            "request_message_count": usage.request_message_count,
        }),
        AiEvent::Session { session, state } => json!({
            "type": "session",
            "session": session.to_value(),
            "state": state,
        }),
        AiEvent::Sessions { sessions } => json!({
            "type": "sessions",
            "sessions": sessions.iter().map(summary_to_value).collect::<Vec<_>>(),
        }),
        AiEvent::Delta {
            session_id,
            index,
            delta,
        } => json!({
            "type": "delta",
            "session_id": session_id,
            "index": index,
            "delta": delta,
        }),
        AiEvent::DeltaReset { session_id, index } => json!({
            "type": "delta_reset",
            "session_id": session_id,
            "index": index,
        }),
        AiEvent::ToolTrace {
            session_id,
            index,
            trace,
        } => json!({
            "type": "tool_trace",
            "session_id": session_id,
            "index": index,
            "name": trace.name,
            "status": trace.status.as_str(),
            "input": trace.input,
            "output": trace.output,
        }),
        AiEvent::ChatState {
            session_id,
            state,
            error,
        } => json!({
            "type": "chat_state",
            "session_id": session_id,
            "state": state,
            "error": error.as_ref().map(ui_error_to_value),
        }),
        AiEvent::TestResult(result) => json!({
            "type": "test_result",
            "ok": result.ok,
            "model": result.model,
            "latency_ms": result.latency_ms,
            "https": result.https,
            "message": result.message,
            "action": result.action,
            "retry_after_seconds": result.retry_after_seconds,
        }),
        AiEvent::ModelListResult(result) => json!({
            "type": "model_list_result",
            "ok": result.ok,
            "models": result.models,
            "truncated": result.truncated,
            "message": result.message,
        }),
        AiEvent::Key { key } => json!({
            "type": "key",
            "key": key,
        }),
        AiEvent::Error { op, message } => json!({
            "type": "error",
            "op": op,
            "message": message,
        }),
        AiEvent::Attachment { attachment } => json!({
            "type": "attachment",
            "attachment": attachment.as_ref().map(attachment_to_value),
        }),
        AiEvent::Notice { level, message } => json!({
            "type": "notice",
            "level": level,
            "message": message,
        }),
    }
}

pub(crate) fn decode_event(value: &Value) -> Option<AiEvent> {
    let kind = value.get("type")?.as_str()?;
    match kind {
        "sync" => {
            exact_keys(
                value,
                &[
                    "type",
                    "configured",
                    "has_key",
                    "base_url",
                    "model",
                    "context_limit",
                    "context_usage",
                    "active_session",
                    "active_state",
                    "pending_attachment",
                    "web_search",
                    "draft",
                ],
            )?;
            let configured = value.get("configured")?.as_bool()?;
            let has_key = value.get("has_key")?.as_bool()?;
            let base_url = value.get("base_url")?.as_str()?;
            let model = value.get("model")?.as_str()?;
            let context_limit = optional_context_limit(value)?;
            let context_usage = match value.get("context_usage") {
                Some(Value::Null) => None,
                Some(raw) => Some(ContextUsage::from_value(raw)?),
                None => return None,
            };
            let active_session = match value.get("active_session") {
                Some(Value::Null) => None,
                Some(raw) => Some(Session::from_value(raw)?),
                None => return None,
            };
            let active_state = value.get("active_state")?.as_str()?;
            let pending_attachment = match value.get("pending_attachment") {
                Some(Value::Null) => None,
                Some(raw) => Some(attachment_from_value(raw)?),
                None => return None,
            };
            if base_url.chars().count() > 2048 || model.chars().count() > 200 {
                return None;
            }
            if !valid_state(active_state) {
                return None;
            }
            let draft = value.get("draft")?.as_str()?;
            if !super::draft::is_valid(draft) {
                return None;
            }
            Some(AiEvent::Sync {
                configured,
                has_key,
                base_url: base_url.to_string(),
                model: model.to_string(),
                context_limit,
                context_usage,
                active_session,
                active_state: active_state.to_string(),
                pending_attachment,
                web_search: value.get("web_search")?.as_bool()?,
                draft: draft.to_string(),
            })
        }
        "search_status" => {
            exact_keys(
                value,
                &[
                    "type",
                    "session_id",
                    "phase",
                    "provider",
                    "hits",
                    "elapsed_ms",
                    "injection_tokens",
                    "sources",
                ],
            )?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let provider = value.get("provider")?.as_str()?;
            if provider.chars().count() > 40 {
                return None;
            }
            let hits = value.get("hits")?.as_u64()?;
            let elapsed_ms = value.get("elapsed_ms")?.as_u64()?;
            let injection_tokens = value.get("injection_tokens")?.as_u64()?;
            let phase = SearchPhase::parse(value.get("phase")?.as_str()?)?;
            let raw_sources = value.get("sources")?.as_array()?;
            if raw_sources.len() > 8 {
                return None;
            }
            let sources = raw_sources
                .iter()
                .map(Source::from_value)
                .collect::<Option<Vec<_>>>()?;
            // 注入块上限 8 条摘要（256 KB 响应体封顶），远超此值必是脏数据。
            if hits > 100 || elapsed_ms > 3_600_000 || injection_tokens > 200_000 {
                return None;
            }
            match phase {
                SearchPhase::Done => {
                    if hits == 0 || sources.len() != hits as usize || injection_tokens == 0 {
                        return None;
                    }
                }
                SearchPhase::Searching | SearchPhase::Supplementing | SearchPhase::Reading => {
                    if hits != 0 || !sources.is_empty() {
                        return None;
                    }
                }
                SearchPhase::Failed => {
                    if hits != 0 || !sources.is_empty() || injection_tokens == 0 {
                        return None;
                    }
                }
            }
            Some(AiEvent::SearchStatus {
                session_id: session_id.to_string(),
                phase,
                provider: provider.to_string(),
                hits: hits as usize,
                elapsed_ms,
                injection_tokens: injection_tokens as u32,
                sources,
            })
        }
        "context_usage" => {
            exact_keys(
                value,
                &[
                    "type",
                    "session_id",
                    "prompt_tokens",
                    "request_message_count",
                ],
            )?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let prompt_tokens = value.get("prompt_tokens")?.as_u64()?;
            let request_message_count = value.get("request_message_count")?.as_u64()?;
            if prompt_tokens > 10_000_000 || request_message_count > 100_000 {
                return None;
            }
            Some(AiEvent::ContextUsage {
                session_id: session_id.to_string(),
                usage: ContextUsage {
                    prompt_tokens: prompt_tokens as u32,
                    request_message_count: request_message_count as usize,
                },
            })
        }
        "session" => {
            exact_keys(value, &["type", "session", "state"])?;
            let session = Session::from_value(value.get("session")?)?;
            let state = value.get("state")?.as_str()?;
            if !valid_state(state) {
                return None;
            }
            Some(AiEvent::Session {
                session,
                state: state.to_string(),
            })
        }
        "sessions" => {
            exact_keys(value, &["type", "sessions"])?;
            let raw = value.get("sessions")?.as_array()?;
            if raw.len() > 10_000 {
                return None;
            }
            let mut sessions = Vec::with_capacity(raw.len());
            for item in raw {
                sessions.push(summary_from_value(item)?);
            }
            Some(AiEvent::Sessions { sessions })
        }
        "delta" => {
            exact_keys(value, &["type", "session_id", "index", "delta"])?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let index = value.get("index")?.as_u64()? as usize;
            let delta = value.get("delta")?.as_str()?;
            if delta.len() > 1024 * 1024 {
                return None;
            }
            Some(AiEvent::Delta {
                session_id: session_id.to_string(),
                index,
                delta: delta.to_string(),
            })
        }
        "delta_reset" => {
            exact_keys(value, &["type", "session_id", "index"])?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let index = value.get("index")?.as_u64()? as usize;
            Some(AiEvent::DeltaReset {
                session_id: session_id.to_string(),
                index,
            })
        }
        "tool_trace" => {
            exact_keys(
                value,
                &[
                    "type",
                    "session_id",
                    "index",
                    "name",
                    "status",
                    "input",
                    "output",
                ],
            )?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let index = value.get("index")?.as_u64()? as usize;
            let trace = ToolTrace::from_fields(
                value.get("name")?.as_str()?,
                value.get("status")?.as_str()?,
                value.get("input")?.as_str()?,
                value.get("output")?.as_str()?,
            )?;
            Some(AiEvent::ToolTrace {
                session_id: session_id.to_string(),
                index,
                trace,
            })
        }
        "chat_state" => {
            exact_keys(value, &["type", "session_id", "state", "error"])?;
            let session_id = value.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let state = value.get("state")?.as_str()?;
            if !valid_state(state) {
                return None;
            }
            let error = match value.get("error") {
                Some(Value::Null) => None,
                Some(raw) => Some(ui_error_from_value(raw)?),
                None => return None,
            };
            Some(AiEvent::ChatState {
                session_id: session_id.to_string(),
                state: state.to_string(),
                error,
            })
        }
        "test_result" => {
            exact_keys(
                value,
                &[
                    "type",
                    "ok",
                    "model",
                    "latency_ms",
                    "https",
                    "message",
                    "action",
                    "retry_after_seconds",
                ],
            )?;
            let model = match value.get("model") {
                Some(Value::Null) => None,
                Some(raw) => Some(raw.as_str()?.to_string()),
                None => return None,
            };
            let action = match value.get("action") {
                Some(Value::Null) => None,
                Some(raw) => Some(raw.as_str()?.to_string()),
                None => return None,
            };
            let retry_after_seconds = match value.get("retry_after_seconds") {
                Some(Value::Null) => None,
                Some(raw) => Some(raw.as_u64()?),
                None => return None,
            };
            Some(AiEvent::TestResult(TestResult {
                ok: value.get("ok")?.as_bool()?,
                model,
                latency_ms: value.get("latency_ms")?.as_u64()?,
                https: value.get("https")?.as_bool()?,
                message: value.get("message")?.as_str()?.to_string(),
                action,
                retry_after_seconds,
            }))
        }
        "model_list_result" => {
            exact_keys(value, &["type", "ok", "models", "truncated", "message"])?;
            let raw_models = value.get("models")?.as_array()?;
            if raw_models.len() > MAX_MODEL_LIST_ITEMS {
                return None;
            }
            let mut models = Vec::with_capacity(raw_models.len());
            for raw in raw_models {
                let id = raw.as_str()?;
                if id.is_empty()
                    || id.chars().count() > MAX_MODEL_CHARS
                    || id.chars().any(|c| c.is_control())
                {
                    return None;
                }
                models.push(id.to_string());
            }
            let message = value.get("message")?.as_str()?;
            if message.chars().count() > MAX_ERROR_CHARS {
                return None;
            }
            Some(AiEvent::ModelListResult(ModelListResult {
                ok: value.get("ok")?.as_bool()?,
                models,
                truncated: value.get("truncated")?.as_bool()?,
                message: message.to_string(),
            }))
        }
        "key" => {
            exact_keys(value, &["type", "key"])?;
            let key = match value.get("key") {
                Some(Value::Null) => None,
                Some(raw) => {
                    let text = raw.as_str()?;
                    if text.chars().count() > MAX_KEY_CHARS {
                        return None;
                    }
                    Some(text.to_string())
                }
                None => return None,
            };
            Some(AiEvent::Key { key })
        }
        "error" => {
            exact_keys(value, &["type", "op", "message"])?;
            let op = value.get("op")?.as_str()?;
            let message = value.get("message")?.as_str()?;
            if op.chars().count() > 40 || message.chars().count() > MAX_ERROR_CHARS {
                return None;
            }
            Some(AiEvent::Error {
                op: op.to_string(),
                message: message.to_string(),
            })
        }
        "attachment" => {
            exact_keys(value, &["type", "attachment"])?;
            let attachment = match value.get("attachment") {
                Some(Value::Null) => None,
                Some(raw) => Some(attachment_from_value(raw)?),
                None => return None,
            };
            Some(AiEvent::Attachment { attachment })
        }
        "notice" => {
            exact_keys(value, &["type", "level", "message"])?;
            let level = value.get("level")?.as_str()?;
            if !matches!(level, "info" | "error" | "success") {
                return None;
            }
            let message = value.get("message")?.as_str()?;
            if message.chars().count() > MAX_NOTICE_CHARS {
                return None;
            }
            Some(AiEvent::Notice {
                level: level.to_string(),
                message: message.to_string(),
            })
        }
        _ => None,
    }
}

fn summary_to_value(summary: &SessionSummary) -> Value {
    let mut value = json!({
        "id": summary.id,
        "title": summary.title,
        "created_at": summary.created_at,
        "updated_at": summary.updated_at,
        "message_count": summary.message_count,
    });
    if let Some(origin) = summary.origin {
        value["origin"] = json!(origin.as_str());
    }
    value
}

fn summary_from_value(value: &Value) -> Option<SessionSummary> {
    allowed_keys(
        value,
        &["id", "title", "created_at", "updated_at", "message_count"],
        &["origin"],
    )?;
    let id = value.get("id")?.as_str()?;
    if !valid_id(id) {
        return None;
    }
    let title = value.get("title")?.as_str()?;
    if title.chars().count() > 200 {
        return None;
    }
    let message_count = value.get("message_count")?.as_u64()?;
    if message_count > 100_000 {
        return None;
    }
    let origin = match value.get("origin") {
        None => None,
        Some(raw) => Some(SessionOrigin::parse(raw.as_str()?)?),
    };
    Some(SessionSummary {
        id: id.to_string(),
        title: title.to_string(),
        created_at: value.get("created_at")?.as_u64()?,
        updated_at: value.get("updated_at")?.as_u64()?,
        message_count: message_count as usize,
        origin,
    })
}

fn ui_error_to_value(error: &UiError) -> Value {
    json!({
        "message": error.message,
        "action": error.action,
        "retry_after_seconds": error.retry_after_seconds,
    })
}

fn ui_error_from_value(value: &Value) -> Option<UiError> {
    exact_keys(value, &["message", "action", "retry_after_seconds"])?;
    let message = value.get("message")?.as_str()?;
    if message.chars().count() > MAX_ERROR_CHARS {
        return None;
    }
    let action = match value.get("action") {
        Some(Value::Null) => None,
        Some(raw) => Some(raw.as_str()?.to_string()),
        None => return None,
    };
    let retry_after_seconds = match value.get("retry_after_seconds") {
        Some(Value::Null) => None,
        Some(raw) => Some(raw.as_u64()?),
        None => return None,
    };
    Some(UiError {
        message: message.to_string(),
        action,
        retry_after_seconds,
    })
}

pub(crate) fn valid_state(state: &str) -> bool {
    matches!(
        state,
        "idle" | "streaming" | "stopping" | "done" | "error" | "interrupted"
    )
}

fn exact_keys(value: &Value, expected: &[&str]) -> Option<()> {
    let object = value.as_object()?;
    if object.len() != expected.len() || object.keys().any(|key| !expected.contains(&key.as_str()))
    {
        return None;
    }
    Some(())
}

fn allowed_keys(value: &Value, required: &[&str], optional: &[&str]) -> Option<()> {
    let object = value.as_object()?;
    if required.iter().any(|key| !object.contains_key(*key)) {
        return None;
    }
    if object
        .keys()
        .any(|key| !required.contains(&key.as_str()) && !optional.contains(&key.as_str()))
    {
        return None;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::history::ToolTraceStatus;
    use crate::ai::history::{Message, MessageStatus, Role, Session};

    fn sample_session() -> Session {
        Session {
            id: "s1".into(),
            title: "标题".into(),
            created_at: 1,
            updated_at: 2,
            messages: vec![Message {
                role: Role::User,
                content: "你好".into(),
                status: MessageStatus::Done,
                created_at: 1,
                image: None,
                sources: Vec::new(),
                tools: Vec::new(),
            }],
            origin: None,
        }
    }

    fn sample_attachment() -> ImageAttachment {
        ImageAttachment {
            id: "att-1".into(),
            width: 640,
            height: 480,
            thumbnail: "data:image/png;base64,AAAA".into(),
        }
    }

    #[test]
    fn requests_round_trip() {
        let requests = [
            AiRequest::Status,
            AiRequest::Sync,
            AiRequest::DraftSet { text: "".into() },
            AiRequest::DraftSet {
                text: "翻译一下：unsent\n第二行".into(),
            },
            AiRequest::Send {
                session_id: None,
                text: "hi".into(),
                attachment_id: None,
                web_search: None,
            },
            AiRequest::Send {
                session_id: Some("s1".into()),
                text: "hi".into(),
                attachment_id: None,
                web_search: Some(true),
            },
            AiRequest::Send {
                session_id: None,
                text: "".into(),
                attachment_id: Some("att-1".into()),
                web_search: None,
            },
            AiRequest::Regenerate {
                session_id: "s1".into(),
            },
            AiRequest::Stop,
            AiRequest::HistoryList { query: None },
            AiRequest::HistoryList {
                query: Some("q".into()),
            },
            AiRequest::HistoryGet {
                session_id: "s1".into(),
            },
            AiRequest::HistoryDelete {
                session_id: "s1".into(),
            },
            AiRequest::HistoryClear,
            AiRequest::ConfigSave {
                base_url: "https://a".into(),
                model: "m".into(),
                key: None,
                context_limit: Some(32_000),
            },
            AiRequest::ConfigSave {
                base_url: "https://a".into(),
                model: "m".into(),
                key: Some("k".into()),
                context_limit: None,
            },
            AiRequest::ConfigTest {
                base_url: "https://a".into(),
                model: "m".into(),
                key: None,
            },
            AiRequest::ModelList {
                base_url: "https://a".into(),
            },
            AiRequest::NewChat,
            AiRequest::Ask {
                prompt: "【任务】\n翻译【选中文字】\n选中的文字".into(),
                answer: "选中的文字".into(),
                question: "这是什么意思？".into(),
            },
            AiRequest::KeyGet,
            AiRequest::KeyClear,
            AiRequest::AttachmentClear,
        ];
        for request in requests {
            let encoded = encode_request(&request);
            assert_eq!(decode_request(&encoded), Some(request));
        }
    }

    #[test]
    fn request_debug_redacts_secrets_and_prompt() {
        let save = AiRequest::ConfigSave {
            base_url: "https://a".into(),
            model: "m".into(),
            key: Some("sk-secret-value".into()),
            context_limit: None,
        };
        let text = format!("{save:?}");
        assert!(!text.contains("sk-secret-value"));
        assert!(text.contains("[redacted]"));

        let send = AiRequest::Send {
            session_id: None,
            text: "private prompt body".into(),
            attachment_id: None,
            web_search: None,
        };
        let text = format!("{send:?}");
        assert!(!text.contains("private prompt body"));
        assert!(text.contains("text_chars"));

        let ask = AiRequest::Ask {
            prompt: "私有选区".into(),
            answer: "私有回答".into(),
            question: "私有问题".into(),
        };
        let text = format!("{ask:?}");
        assert!(!text.contains("私有"));
        assert!(text.contains("prompt_chars"));
        assert!(text.contains("answer_chars"));
        assert!(text.contains("question_chars"));

        let draft = AiRequest::DraftSet {
            text: "private unsent draft".into(),
        };
        let text = format!("{draft:?}");
        assert!(!text.contains("private unsent draft"));
        assert!(text.contains("text_chars"));
    }

    #[test]
    fn events_round_trip() {
        let session = sample_session();
        let events = [
            AiEvent::Sync {
                configured: true,
                has_key: true,
                base_url: "https://a".into(),
                model: "m".into(),
                context_limit: Some(128_000),
                context_usage: Some(ContextUsage {
                    prompt_tokens: 420,
                    request_message_count: 1,
                }),
                active_session: Some(session.clone()),
                active_state: "streaming".into(),
                pending_attachment: Some(sample_attachment()),
                web_search: true,
                draft: "未发送的草稿".into(),
            },
            AiEvent::Sync {
                configured: false,
                has_key: false,
                base_url: String::new(),
                model: String::new(),
                context_limit: None,
                context_usage: None,
                active_session: None,
                active_state: "idle".into(),
                pending_attachment: None,
                web_search: false,
                draft: String::new(),
            },
            AiEvent::ContextUsage {
                session_id: "s1".into(),
                usage: ContextUsage {
                    prompt_tokens: 800,
                    request_message_count: 3,
                },
            },
            AiEvent::Session {
                session: session.clone(),
                state: "idle".into(),
            },
            AiEvent::Sessions {
                sessions: vec![session.summary()],
            },
            AiEvent::Delta {
                session_id: "s1".into(),
                index: 1,
                delta: "你".into(),
            },
            AiEvent::ChatState {
                session_id: "s1".into(),
                state: "error".into(),
                error: Some(UiError {
                    message: "失败".into(),
                    action: Some("重试".into()),
                    retry_after_seconds: None,
                }),
            },
            AiEvent::TestResult(TestResult {
                ok: true,
                model: Some("m".into()),
                latency_ms: 12,
                https: true,
                message: "连接成功".into(),
                action: None,
                retry_after_seconds: None,
            }),
            AiEvent::ModelListResult(ModelListResult {
                ok: true,
                models: vec!["gpt-4.1".into(), "gpt-4.1-mini".into()],
                truncated: true,
                message: "已获取 2 个模型".into(),
            }),
            AiEvent::Key {
                key: Some("secret".into()),
            },
            AiEvent::Key { key: None },
            AiEvent::Error {
                op: "send".into(),
                message: "未配置".into(),
            },
            AiEvent::Attachment {
                attachment: Some(sample_attachment()),
            },
            AiEvent::Attachment { attachment: None },
            AiEvent::Notice {
                level: "success".into(),
                message: "图片已保存".into(),
            },
        ];
        for event in events {
            let encoded = encode_event(&event);
            assert_eq!(decode_event(&encoded), Some(event));
        }
    }

    #[test]
    fn web_search_request_and_status_round_trip() {
        // 开关请求往返。
        let set = AiRequest::WebSearchSet { enabled: true };
        assert_eq!(decode_request(&encode_request(&set)), Some(set));
        let off = AiRequest::WebSearchSet { enabled: false };
        assert_eq!(decode_request(&encode_request(&off)), Some(off));

        // send 的可选 web_search：缺字段为 None，显式布尔保留。
        let plain = json!({ "op": "send", "text": "hi" });
        assert_eq!(
            decode_request(&plain),
            Some(AiRequest::Send {
                session_id: None,
                text: "hi".into(),
                attachment_id: None,
                web_search: None,
            })
        );
        let explicit = json!({ "op": "send", "text": "hi", "web_search": true });
        assert_eq!(
            decode_request(&explicit),
            Some(AiRequest::Send {
                session_id: None,
                text: "hi".into(),
                attachment_id: None,
                web_search: Some(true),
            })
        );

        // 检索状态事件往返。
        let status = AiEvent::SearchStatus {
            session_id: "s1".into(),
            phase: SearchPhase::Done,
            provider: "bing-rss".into(),
            hits: 1,
            elapsed_ms: 1400,
            injection_tokens: 812,
            sources: vec![history_source("标题", "https://example.com/1", "摘要")],
        };
        assert_eq!(decode_event(&encode_event(&status)), Some(status));
    }

    fn history_source(title: &str, url: &str, snippet: &str) -> Source {
        Source {
            title: title.into(),
            url: url.into(),
            snippet: snippet.into(),
        }
    }

    #[test]
    fn tool_trace_event_round_trips_and_hides_content_in_debug() {
        let trace = ToolTrace::new(
            "calculate",
            ToolTraceStatus::Error,
            "1/0",
            "计算失败：除数不能为 0",
        );
        let event = AiEvent::ToolTrace {
            session_id: "s1".into(),
            index: 1,
            trace,
        };
        let encoded = encode_event(&event);
        assert_eq!(encoded["type"], "tool_trace");
        assert_eq!(encoded["status"], "error");
        assert_eq!(decode_event(&encoded), Some(event.clone()));
        let debug = format!("{event:?}");
        assert!(!debug.contains("1/0"));
        assert!(!debug.contains("除数"));

        let mut bad = encoded.clone();
        bad["status"] = json!("running");
        assert!(decode_event(&bad).is_none());
        let mut bad = encoded.clone();
        bad["extra"] = json!(1);
        assert!(decode_event(&bad).is_none());
        let mut bad = encoded;
        bad["output"] = json!(7);
        assert!(decode_event(&bad).is_none());
    }

    #[test]
    fn search_status_phases_encode_and_debug_hides_sources() {
        let searching = AiEvent::SearchStatus {
            session_id: "s1".into(),
            phase: SearchPhase::Searching,
            provider: String::new(),
            hits: 0,
            elapsed_ms: 0,
            injection_tokens: 0,
            sources: Vec::new(),
        };
        assert_eq!(decode_event(&encode_event(&searching)), Some(searching));

        for phase in [SearchPhase::Supplementing, SearchPhase::Reading] {
            let event = AiEvent::SearchStatus {
                session_id: "s1".into(),
                phase,
                provider: String::new(),
                hits: 0,
                elapsed_ms: 0,
                injection_tokens: 0,
                sources: Vec::new(),
            };
            let encoded = encode_event(&event);
            assert!(encoded
                .to_string()
                .contains(&format!("\"phase\":\"{}\"", phase.as_str())));
            assert_eq!(decode_event(&encoded), Some(event));
        }

        let failed = AiEvent::SearchStatus {
            session_id: "s1".into(),
            phase: SearchPhase::Failed,
            provider: "none".into(),
            hits: 0,
            elapsed_ms: 30,
            injection_tokens: 40,
            sources: Vec::new(),
        };
        assert_eq!(decode_event(&encode_event(&failed)), Some(failed));

        let done = AiEvent::SearchStatus {
            session_id: "s1".into(),
            phase: SearchPhase::Done,
            provider: "bing-rss".into(),
            hits: 1,
            elapsed_ms: 100,
            injection_tokens: 50,
            sources: vec![history_source(
                "私密标题",
                "https://secret.example/x",
                "私密摘要",
            )],
        };
        let encoded = encode_event(&done);
        let text = encoded.to_string();
        assert!(text.contains("\"phase\":\"done\""));
        assert!(!text.contains("\"ok\""));
        let debug = format!("{done:?}");
        assert!(!debug.contains("私密标题"));
        assert!(!debug.contains("私密摘要"));
        assert!(!debug.contains("secret.example"));
        assert_eq!(decode_event(&encoded), Some(done));
    }

    #[test]
    fn rejects_malformed_web_search_payloads() {
        for value in [
            json!({ "op": "web_search_set" }),
            json!({ "op": "web_search_set", "enabled": "yes" }),
            json!({ "op": "web_search_set", "enabled": true, "extra": 1 }),
            json!({ "op": "send", "text": "hi", "web_search": "true" }),
            json!({ "op": "send", "text": "hi", "web_search": 1 }),
        ] {
            assert_eq!(decode_request(&value), None, "{value}");
        }
        for value in [
            json!({ "type": "search_status", "session_id": "s1", "phase": "done", "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0, "sources": [{ "title": "t", "url": "https://example.com", "snippet": "s" }] }),
            json!({ "type": "search_status", "session_id": "s1", "ok": true, "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0 }),
            json!({ "type": "search_status", "session_id": "../x", "phase": "searching", "provider": "p", "hits": 0, "elapsed_ms": 1, "injection_tokens": 0, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "nope", "provider": "p", "hits": 0, "elapsed_ms": 1, "injection_tokens": 0, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "reading", "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "supplementing", "provider": "p", "hits": 0, "elapsed_ms": 1, "injection_tokens": 0, "sources": [{ "title": "t", "url": "https://example.com", "snippet": "s" }] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "done", "provider": "p", "hits": 2, "elapsed_ms": 1, "injection_tokens": 0, "sources": [{ "title": "t", "url": "https://example.com", "snippet": "s" }] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "done", "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "failed", "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "failed", "provider": "p", "hits": 0, "elapsed_ms": 1, "injection_tokens": 0, "sources": [{ "title": "t", "url": "https://example.com", "snippet": "s" }] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "done", "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0, "sources": [{ "title": "t", "url": "javascript:alert(1)", "snippet": "s" }] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "done", "provider": "p", "hits": 1, "elapsed_ms": 1, "injection_tokens": 0, "sources": [{ "title": "t", "url": "https://example.com", "snippet": "s", "extra": 1 }] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "done", "provider": "p", "hits": 999, "elapsed_ms": 1, "injection_tokens": 0, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "failed", "provider": "p", "hits": 0, "elapsed_ms": 1, "injection_tokens": 999_999, "sources": [] }),
            json!({ "type": "search_status", "session_id": "s1", "phase": "failed", "provider": "p", "hits": 0, "elapsed_ms": 1, "injection_tokens": -1, "sources": [] }),
        ] {
            assert_eq!(decode_event(&value), None, "{value}");
        }
    }

    #[test]
    fn rejects_malformed_requests_and_events() {
        for value in [
            json!({}),
            json!({ "op": "send" }),
            json!({ "op": "send", "text": "" }),
            json!({ "op": "send", "text": "hi", "extra": 1 }),
            json!({ "op": "send", "text": "hi", "session_id": "../x" }),
            json!({ "op": "send", "text": "hi", "attachment_id": "../x" }),
            json!({ "op": "send", "text": "", "attachment_id": "../x" }),
            json!({ "op": "attachment_clear", "extra": 1 }),
            json!({ "op": "history_get", "session_id": 1 }),
            json!({ "op": "config_save", "base_url": "a", "model": "m", "key": 1 }),
            json!({ "op": "config_save", "base_url": "a", "model": "m", "context_limit": 100 }),
            json!({ "op": "config_save", "base_url": "a", "model": "m", "context_limit": "32k" }),
            json!({ "op": "model_list" }),
            json!({ "op": "model_list", "base_url": "https://a", "key": "x" }),
            json!({ "op": "new_chat", "extra": 1 }),
            json!({ "op": "ask", "prompt": "x" }),
            json!({ "op": "ask", "prompt": "x", "answer": "y" }),
            json!({ "op": "ask", "prompt": "", "answer": "y", "question": "q" }),
            json!({ "op": "ask", "prompt": "x", "answer": " ", "question": "q" }),
            json!({ "op": "ask", "prompt": "x", "answer": "y", "question": "   " }),
            json!({ "op": "ask", "prompt": "x", "answer": "y", "question": "q", "extra": 1 }),
            json!({ "op": "draft_set" }),
            json!({ "op": "draft_set", "text": 1 }),
            json!({ "op": "draft_set", "text": "x", "extra": 1 }),
            json!({ "op": "draft_set", "text": "a\u{0000}b" }),
        ] {
            assert_eq!(decode_request(&value), None, "{value}");
        }
        for value in [
            json!({}),
            json!({ "type": "sync" }),
            json!({ "type": "delta", "session_id": "s", "index": 0, "delta": "x", "extra": 1 }),
            json!({ "type": "chat_state", "session_id": "s", "state": "bogus", "error": null }),
            json!({ "type": "key" }),
            json!({ "type": "error", "op": "x", "message": "y", "extra": 1 }),
            json!({ "type": "model_list_result", "ok": true, "models": [1], "truncated": false, "message": "" }),
            json!({ "type": "model_list_result", "ok": true, "models": ["m"], "truncated": false }),
            json!({ "type": "sync", "configured": true, "has_key": true, "base_url": "", "model": "", "active_session": null, "active_state": "idle" }),
            json!({ "type": "attachment" }),
            json!({ "type": "attachment", "attachment": { "id": "../x", "width": 1, "height": 1, "thumbnail": "data:image/png;base64,A" } }),
            json!({ "type": "attachment", "attachment": { "id": "att-1", "width": 1, "height": 1, "thumbnail": "http://x" } }),
            json!({ "type": "notice", "level": "bogus", "message": "x" }),
            json!({ "type": "notice", "level": "info", "message": "x", "extra": 1 }),
        ] {
            assert_eq!(decode_event(&value), None, "{value}");
        }
    }

    #[test]
    fn ask_request_rejects_too_long_handoff_fields() {
        let long_prompt = "字".repeat(MAX_PROMPT_CHARS + 1);
        let long_answer = "答".repeat(crate::core::selection::MAX_RESULT_CHARS + 1);
        let long_question = "问".repeat(crate::core::selection::MAX_QUESTION_CHARS + 1);
        assert_eq!(
            decode_request(
                &json!({ "op": "ask", "prompt": long_prompt, "answer": "y", "question": "q" })
            ),
            None
        );
        assert_eq!(
            decode_request(
                &json!({ "op": "ask", "prompt": "x", "answer": long_answer, "question": "q" })
            ),
            None
        );
        assert_eq!(
            decode_request(
                &json!({ "op": "ask", "prompt": "x", "answer": "y", "question": long_question })
            ),
            None
        );
    }

    #[test]
    fn draft_requests_and_sync_enforce_the_prompt_limit() {
        let long = "a".repeat(MAX_PROMPT_CHARS + 1);
        assert_eq!(
            decode_request(&json!({ "op": "draft_set", "text": long })),
            None
        );
        let mut sync = encode_event(&AiEvent::Sync {
            configured: false,
            has_key: false,
            base_url: String::new(),
            model: String::new(),
            context_limit: None,
            context_usage: None,
            active_session: None,
            active_state: "idle".into(),
            pending_attachment: None,
            web_search: false,
            draft: "ok".into(),
        });
        assert_eq!(
            decode_event(&sync),
            Some(AiEvent::Sync {
                configured: false,
                has_key: false,
                base_url: String::new(),
                model: String::new(),
                context_limit: None,
                context_usage: None,
                active_session: None,
                active_state: "idle".into(),
                pending_attachment: None,
                web_search: false,
                draft: "ok".into(),
            })
        );
        sync["draft"] = json!(long);
        assert_eq!(decode_event(&sync), None);
        sync.as_object_mut().unwrap().remove("draft");
        assert_eq!(decode_event(&sync), None);
    }

    #[test]
    fn session_summary_keeps_optional_origin() {
        let mut session = sample_session();
        session.origin = Some(SessionOrigin::SelectionAsk);
        let summary = session.summary();
        let value = summary_to_value(&summary);
        assert_eq!(value["origin"], "selection_ask");
        assert_eq!(summary_from_value(&value), Some(summary.clone()));
        let mut legacy = summary;
        legacy.origin = None;
        let value = summary_to_value(&legacy);
        assert!(value.get("origin").is_none());
        assert_eq!(summary_from_value(&value), Some(legacy));
    }

    #[test]
    fn key_is_redacted_in_debug() {
        let text = format!(
            "{:?}",
            AiEvent::Key {
                key: Some("secret-value".into())
            }
        );
        assert!(!text.contains("secret-value"));
        assert!(text.contains("redacted"));
    }
}
