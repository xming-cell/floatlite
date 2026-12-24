//! AI 对话状态机：组装请求、WinHTTP 流式、停止/重试、测试连接、`start_ask` 与写入历史。
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::config::{self, AiConfig};
use super::context::{self, ContextUsage};
use super::credentials;
use super::history::{
    self, HistoryStore, ImageMeta, Message, MessageStatus, Role, Session, Source,
};
use super::http::{self, HttpError, HttpErrorKind, HttpTimeouts, ResponseHead};
use super::protocol::{
    AiEvent, AiRequest, ImageAttachment, ModelListResult, SearchPhase, TestResult, UiError,
    MAX_MODEL_LIST_ITEMS, MAX_PROMPT_CHARS,
};
use super::search;
use super::sse::SseParser;
use crate::events::{push_event_wake, Event};

const BODY_LIMIT_BYTES: usize = 1024 * 1024;
const ERROR_BODY_LIMIT: usize = 64 * 1024;
const ERROR_TEXT_CHARS: usize = 200;
const SAVE_INTERVAL: Duration = Duration::from_secs(1);
const PLAN_BODY_LIMIT_BYTES: usize = 64 * 1024;
const PLAN_CONTEXT_MESSAGES: usize = 4;
const PLAN_MESSAGE_CHARS: usize = 300;
const PLAN_TIMEOUTS: HttpTimeouts = HttpTimeouts {
    resolve_ms: 4_000,
    connect_ms: 4_000,
    send_ms: 5_000,
    receive_ms: 8_000,
};

/// 进程内缓存：服务端拒绝 `stream_options.include_usage` 后不再携带该字段。
static INCLUDE_USAGE_UNSUPPORTED: AtomicBool = AtomicBool::new(false);

/// 后台请求线程送回壳主线程的事件。
#[derive(Debug, Clone)]
pub(crate) enum WorkerEvent {
    Delta {
        session_id: String,
        delta: String,
    },
    Finished {
        session_id: String,
        state: String,
        error: Option<UiError>,
        usage: Option<ContextUsage>,
    },
    TestResult(TestResult),
    ModelListResult(ModelListResult),
    /// 联网检索状态（不含查询与结果正文）。
    SearchStatus {
        session_id: String,
        phase: SearchPhase,
        provider: String,
        hits: usize,
        elapsed_ms: u64,
        injection_tokens: u32,
        sources: Vec<Source>,
    },
}

struct ActiveChat {
    session: Session,
    assistant_index: usize,
    cancel: Arc<AtomicBool>,
    state: &'static str,
    last_saved: Instant,
}

/// 待发图片：完整 PNG 字节只留在壳内存；面板与协议只看到元数据与缩略图。
#[derive(Clone)]
struct PendingImage {
    attachment: ImageAttachment,
    png: Vec<u8>,
}

/// 从可见用户消息解析本次检索词。
///
/// 当前消息清洗后为空且是重试命令时，向前复用最近一条可检索的问题；
/// 像「...」这样清洗后为空但不是重试的消息不搜索。
fn search_query_for_messages(messages: &[Message]) -> Option<String> {
    let current = messages
        .iter()
        .rev()
        .find(|message| message.role == Role::User)?;
    let prepared = search::prepare_query(&current.content);
    if !prepared.is_empty() {
        return Some(prepared);
    }
    if !search::is_retry_command(&current.content) {
        return None;
    }
    messages
        .iter()
        .rev()
        .filter(|message| message.role == Role::User)
        .skip(1)
        .map(|message| search::prepare_query(&message.content))
        .find(|query| !query.is_empty())
}

pub(crate) struct AiService {
    config_path: PathBuf,
    history: HistoryStore,
    active: Option<ActiveChat>,
    test_running: bool,
    models_running: bool,
    last_session_id: Option<String>,
    pending: Option<PendingImage>,
    pending_seq: u64,
    context_usage: HashMap<String, ContextUsage>,
}

impl AiService {
    pub(crate) fn new() -> Self {
        Self {
            config_path: config::default_path(),
            history: HistoryStore::new(history::default_dir()),
            active: None,
            test_running: false,
            models_running: false,
            last_session_id: None,
            pending: None,
            pending_seq: 0,
            context_usage: HashMap::new(),
        }
    }

    pub(crate) fn handle_request(&mut self, request: AiRequest, main_thread: u32) -> Vec<AiEvent> {
        match request {
            AiRequest::Status | AiRequest::Sync => vec![self.sync_event()],
            AiRequest::Send {
                session_id,
                text,
                attachment_id,
                web_search,
            } => self.start_send(
                session_id,
                &text,
                attachment_id.as_deref(),
                web_search,
                main_thread,
            ),
            AiRequest::Regenerate { session_id } => self.regenerate(&session_id, main_thread),
            AiRequest::Stop => self.stop(),
            AiRequest::HistoryList { query } => self.history_list(query.as_deref()),
            AiRequest::HistoryGet { session_id } => self.history_get(&session_id),
            AiRequest::HistoryDelete { session_id } => self.history_delete(&session_id),
            AiRequest::HistoryClear => self.history_clear(),
            AiRequest::ConfigSave {
                base_url,
                model,
                key,
                context_limit,
            } => self.config_save(&base_url, &model, key, context_limit),
            AiRequest::ConfigTest {
                base_url,
                model,
                key,
            } => self.config_test(&base_url, &model, key, main_thread),
            AiRequest::ModelList { base_url } => self.model_list(&base_url, main_thread),
            AiRequest::NewChat => self.new_chat(),
            AiRequest::Ask {
                prompt,
                answer,
                question,
            } => self.start_ask(&prompt, &answer, &question, main_thread),
            AiRequest::KeyGet => self.key_get(),
            AiRequest::KeyClear => self.key_clear(),
            AiRequest::AttachmentClear => self.clear_pending(),
            AiRequest::WebSearchSet { enabled } => self.web_search_set(enabled),
        }
    }

    /// 接收壳侧解码好的待发图片（截图或上传），替换之前未发送的图片。
    pub(crate) fn set_pending_image(
        &mut self,
        png: Vec<u8>,
        width: u32,
        height: u32,
        thumbnail: String,
    ) -> Vec<AiEvent> {
        self.pending_seq = self.pending_seq.wrapping_add(1);
        let attachment = ImageAttachment {
            id: format!("img-{}", self.pending_seq),
            width,
            height,
            thumbnail,
        };
        self.pending = Some(PendingImage {
            attachment: attachment.clone(),
            png,
        });
        vec![AiEvent::Attachment {
            attachment: Some(attachment),
        }]
    }

    /// 清除未发送的图片（面板点移除或新建会话）。
    pub(crate) fn clear_pending(&mut self) -> Vec<AiEvent> {
        self.pending = None;
        vec![AiEvent::Attachment { attachment: None }]
    }

    /// 把当前待发图片的完整 PNG 交给面板做预览；id 不匹配时返回 `None`。
    pub(crate) fn pending_png(&self, attachment_id: &str) -> Option<Vec<u8>> {
        self.pending
            .as_ref()
            .filter(|pending| pending.attachment.id == attachment_id)
            .map(|pending| pending.png.clone())
    }

    pub(crate) fn handle_worker(&mut self, event: WorkerEvent) -> Vec<AiEvent> {
        match event {
            WorkerEvent::Delta { session_id, delta } => {
                let Some(active) = self.active.as_mut() else {
                    return Vec::new();
                };
                if active.session.id != session_id {
                    return Vec::new();
                }
                if let Some(message) = active.session.messages.get_mut(active.assistant_index) {
                    message.content.push_str(&delta);
                }
                if active.last_saved.elapsed() >= SAVE_INTERVAL {
                    active.last_saved = Instant::now();
                    let snapshot = active.session.clone();
                    if let Err(err) = self.history.save(&snapshot) {
                        log::warn!("ai: 保存流式内容失败：{err}");
                    }
                }
                vec![AiEvent::Delta {
                    session_id,
                    index: active.assistant_index,
                    delta,
                }]
            }
            WorkerEvent::Finished {
                session_id,
                state,
                error,
                usage,
            } => {
                let Some(mut active) = self.active.take() else {
                    return Vec::new();
                };
                if active.session.id != session_id {
                    self.active = Some(active);
                    return Vec::new();
                }
                let status = match state.as_str() {
                    "interrupted" => MessageStatus::Interrupted,
                    "error" => MessageStatus::Error,
                    _ => MessageStatus::Done,
                };
                if let Some(message) = active.session.messages.get_mut(active.assistant_index) {
                    message.status = status;
                }
                active.session.updated_at = history::now_millis();
                if let Err(err) = self.history.save(&active.session) {
                    log::warn!("ai: 保存会话失败：{err}");
                }
                self.last_session_id = Some(active.session.id.clone());
                let mut events = Vec::with_capacity(2);
                if let Some(usage) = usage {
                    log::info!(
                        "ai: usage session={} prompt_tokens={} messages={}",
                        session_id,
                        usage.prompt_tokens,
                        usage.request_message_count
                    );
                    self.context_usage.insert(session_id.clone(), usage.clone());
                    events.push(AiEvent::ContextUsage {
                        session_id: session_id.clone(),
                        usage,
                    });
                }
                events.push(AiEvent::ChatState {
                    session_id,
                    state,
                    error,
                });
                events
            }
            WorkerEvent::TestResult(result) => {
                self.test_running = false;
                vec![AiEvent::TestResult(result)]
            }
            WorkerEvent::ModelListResult(result) => {
                self.models_running = false;
                vec![AiEvent::ModelListResult(result)]
            }
            WorkerEvent::SearchStatus {
                session_id,
                phase,
                provider,
                hits,
                elapsed_ms,
                injection_tokens,
                sources,
            } => {
                if phase == SearchPhase::Done {
                    if let Some(active) = self.active.as_mut() {
                        if active.session.id == session_id {
                            if let Some(message) =
                                active.session.messages.get_mut(active.assistant_index)
                            {
                                message.sources = sources.clone();
                            }
                        }
                    }
                }
                vec![AiEvent::SearchStatus {
                    session_id,
                    phase,
                    provider,
                    hits,
                    elapsed_ms,
                    injection_tokens,
                    sources,
                }]
            }
        }
    }

    /// 退出前取消并保存生成中的会话，下次加载时按 interrupted 恢复。
    pub(crate) fn shutdown(&mut self) {
        let Some(mut active) = self.active.take() else {
            return;
        };
        active.cancel.store(true, Ordering::Relaxed);
        if let Some(message) = active.session.messages.get_mut(active.assistant_index) {
            if message.status == MessageStatus::Streaming {
                message.status = MessageStatus::Interrupted;
            }
        }
        active.session.updated_at = history::now_millis();
        if let Err(err) = self.history.save(&active.session) {
            log::warn!("ai: 退出时保存会话失败：{err}");
        }
    }

    fn sync_event(&mut self) -> AiEvent {
        let config = config::load(&self.config_path);
        let has_key = match credentials::status() {
            Ok(value) => value,
            Err(err) => {
                log::warn!("ai: 读取凭据状态失败：{err}");
                false
            }
        };
        let configured = config.is_some() && has_key;
        let (base_url, model, context_limit, web_search) = config
            .map(|config| {
                (
                    config.base_url,
                    config.model,
                    config.context_limit,
                    config.web_search,
                )
            })
            .unwrap_or_default();
        let (active_session, active_state) = if let Some(active) = &self.active {
            (Some(active.session.clone()), active.state.to_string())
        } else {
            let mut remembered = None;
            if let Some(id) = self.last_session_id.clone() {
                match self.history.load(&id) {
                    Some(session) => remembered = Some(session),
                    None => self.last_session_id = None,
                }
            }
            (remembered, "idle".to_string())
        };
        let context_usage = active_session
            .as_ref()
            .and_then(|session| self.context_usage.get(&session.id).cloned());
        AiEvent::Sync {
            configured,
            has_key,
            base_url,
            model,
            context_limit,
            context_usage,
            active_session,
            active_state,
            pending_attachment: self.pending.as_ref().map(|p| p.attachment.clone()),
            web_search,
        }
    }

    fn require_ready(&self) -> Result<(AiConfig, String), String> {
        let config =
            config::load(&self.config_path).ok_or_else(|| "尚未配置 AI 接口".to_string())?;
        let key = credentials::get()?.ok_or_else(|| "尚未设置 API 密钥".to_string())?;
        Ok((config, key))
    }

    fn start_send(
        &mut self,
        session_id: Option<String>,
        text: &str,
        attachment_id: Option<&str>,
        web_search: Option<bool>,
        main_thread: u32,
    ) -> Vec<AiEvent> {
        if self.active.is_some() {
            return self.error("send", "正在生成中，请先停止当前回复");
        }
        let selected = match attachment_id {
            Some(id) => match self.pending.as_ref() {
                Some(pending) if pending.attachment.id == id => Some(pending.clone()),
                _ => return self.error("send", "图片已失效，请重新添加"),
            },
            None => None,
        };
        let (config, key) = match self.require_ready() {
            Ok(ready) => ready,
            Err(err) => return self.error("send", &err),
        };
        let mut text = text.trim();
        if text.is_empty() {
            if selected.is_some() {
                text = "解释图片";
            } else {
                return self.error("send", "请输入消息");
            }
        }
        if text.chars().count() > MAX_PROMPT_CHARS {
            return self.error("send", "消息过长");
        }
        let mut session = match session_id {
            Some(id) => match self.history.load(&id) {
                Some(session) => session,
                None => return self.error("send", "会话不存在或已损坏"),
            },
            None => self.history.create_session(text),
        };
        let now = history::now_millis();
        let mut image_meta = None;
        let mut saved_image: Option<(String, String)> = None;
        if let Some(pending) = &selected {
            let index = session.messages.len();
            let file = format!("msg-{index}.png");
            if let Err(err) = self.history.save_image(&session.id, &file, &pending.png) {
                return self.error("send", &format!("保存图片失败：{err}"));
            }
            saved_image = Some((session.id.clone(), file.clone()));
            image_meta = Some(ImageMeta {
                file,
                width: pending.attachment.width,
                height: pending.attachment.height,
                thumbnail: pending.attachment.thumbnail.clone(),
            });
        }
        session.messages.push(Message {
            role: Role::User,
            content: text.to_string(),
            status: MessageStatus::Done,
            created_at: now,
            image: image_meta,
            sources: Vec::new(),
        });
        session.updated_at = now;
        // 联网搜索开关：请求显式值优先，否则用配置值。
        let search_enabled = web_search.unwrap_or(config.web_search);
        let search_query = if search_enabled {
            search_query_for_messages(&session.messages)
        } else {
            None
        };
        let mut events = self.begin_generation(session, config, key, search_query, main_thread);
        if selected.is_some() {
            if matches!(events.first(), Some(AiEvent::Error { .. })) {
                if let Some((session_id, file)) = saved_image {
                    self.history.delete_image(&session_id, &file);
                }
                log::warn!("ai: 带图发送启动失败，保留待发图片");
            } else {
                self.pending = None;
                let mut out = vec![AiEvent::Attachment { attachment: None }];
                out.append(&mut events);
                return out;
            }
        }
        events
    }

    fn regenerate(&mut self, session_id: &str, main_thread: u32) -> Vec<AiEvent> {
        if self.active.is_some() {
            return self.error("regenerate", "正在生成中，请先停止当前回复");
        }
        let (config, key) = match self.require_ready() {
            Ok(ready) => ready,
            Err(err) => return self.error("regenerate", &err),
        };
        let Some(mut session) = self.history.load(session_id) else {
            return self.error("regenerate", "会话不存在或已损坏");
        };
        while matches!(session.messages.last(), Some(message) if message.role == Role::Assistant) {
            session.messages.pop();
        }
        if !matches!(session.messages.last(), Some(message) if message.role == Role::User) {
            return self.error("regenerate", "没有可重新生成的用户消息");
        }
        session.updated_at = history::now_millis();
        // 重新生成沿用配置里的开关，从最后一条用户消息解析检索词。
        let search_query = if config.web_search {
            search_query_for_messages(&session.messages)
        } else {
            None
        };
        self.begin_generation(session, config, key, search_query, main_thread)
    }

    /// 当前是否正在生成回复（用于划词追问交接前拦截）。
    pub(crate) fn is_busy(&self) -> bool {
        self.active.is_some()
    }

    /// 划词追问：新建会话，保留首次任务与卡片已有回答，再把追问交给同一套流式生成。
    fn start_ask(
        &mut self,
        prompt: &str,
        answer: &str,
        question: &str,
        main_thread: u32,
    ) -> Vec<AiEvent> {
        if self.active.is_some() {
            return self.error("send", "正在生成中，请先停止当前回复");
        }
        let handoff = match crate::core::selection_cards::ask_handoff(prompt, answer, question) {
            Ok(handoff) => handoff,
            Err(err) => return self.error("send", &err),
        };
        let (config, key) = match self.require_ready() {
            Ok(ready) => ready,
            Err(err) => return self.error("send", &err),
        };
        let now = history::now_millis();
        let mut session = self.history.create_session_for_ask(&handoff.question);
        session.messages.push(Message {
            role: Role::User,
            content: handoff.prompt,
            status: MessageStatus::Done,
            created_at: now,
            image: None,
            sources: Vec::new(),
        });
        session.messages.push(Message {
            role: Role::Assistant,
            content: handoff.answer,
            status: MessageStatus::Done,
            created_at: now,
            image: None,
            sources: Vec::new(),
        });
        session.messages.push(Message {
            role: Role::User,
            content: handoff.question,
            status: MessageStatus::Done,
            created_at: now,
            image: None,
            sources: Vec::new(),
        });
        session.updated_at = now;
        // 划词追问不接联网搜索（006c 的「AI 搜索」仍是一次性请求、不接搜索 API）。
        self.begin_generation(session, config, key, None, main_thread)
    }

    fn begin_generation(
        &mut self,
        mut session: Session,
        config: AiConfig,
        key: String,
        search_query: Option<String>,
        main_thread: u32,
    ) -> Vec<AiEvent> {
        let url = match config.chat_url() {
            Ok(url) => url,
            Err(err) => return self.error("send", &err),
        };
        let request_message_count = session.messages.len();
        let now = history::now_millis();
        let assistant_index = session.messages.len();
        session.messages.push(Message {
            role: Role::Assistant,
            content: String::new(),
            status: MessageStatus::Streaming,
            created_at: now,
            image: None,
            sources: Vec::new(),
        });
        session.updated_at = now;
        if let Err(err) = self.history.save(&session) {
            return self.error("send", &format!("保存会话失败：{err}"));
        }
        let session_id = session.id.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_session = session_id.clone();
        let worker_config = config.clone();
        let worker_messages = session.messages.clone();
        let history_dir = self.history.dir().to_path_buf();
        self.active = Some(ActiveChat {
            session: session.clone(),
            assistant_index,
            cancel,
            state: "streaming",
            last_saved: Instant::now(),
        });
        let spawned = thread::Builder::new()
            .name("ai-chat".to_string())
            .spawn(move || {
                run_chat_worker(
                    url,
                    worker_config,
                    worker_messages,
                    history_dir,
                    search_query,
                    request_message_count,
                    &key,
                    worker_session,
                    worker_cancel,
                    main_thread,
                );
            });
        if let Err(err) = spawned {
            self.active = None;
            log::error!("ai: 启动生成线程失败：{err}");
            return self.error("send", "无法启动生成线程");
        }
        vec![AiEvent::Session {
            session,
            state: "streaming".to_string(),
        }]
    }

    fn stop(&mut self) -> Vec<AiEvent> {
        let Some(active) = self.active.as_mut() else {
            return Vec::new();
        };
        active.cancel.store(true, Ordering::Relaxed);
        active.state = "stopping";
        vec![AiEvent::ChatState {
            session_id: active.session.id.clone(),
            state: "stopping".to_string(),
            error: None,
        }]
    }

    fn history_list(&self, query: Option<&str>) -> Vec<AiEvent> {
        let sessions = match query {
            Some(query) if !query.trim().is_empty() => self.history.search(query),
            _ => self.history.list(),
        };
        vec![AiEvent::Sessions { sessions }]
    }

    fn history_get(&mut self, session_id: &str) -> Vec<AiEvent> {
        if let Some(active) = &self.active {
            if active.session.id == session_id {
                return vec![AiEvent::Session {
                    session: active.session.clone(),
                    state: active.state.to_string(),
                }];
            }
        }
        match self.history.load(session_id) {
            Some(session) => {
                self.last_session_id = Some(session_id.to_string());
                let mut events = vec![AiEvent::Session {
                    session,
                    state: "idle".to_string(),
                }];
                if let Some(usage) = self.context_usage.get(session_id).cloned() {
                    events.push(AiEvent::ContextUsage {
                        session_id: session_id.to_string(),
                        usage,
                    });
                }
                events
            }
            None => self.error("history_get", "会话不存在或已损坏"),
        }
    }

    fn history_delete(&mut self, session_id: &str) -> Vec<AiEvent> {
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.session.id == session_id)
        {
            return self.error("history_delete", "正在生成的会话不能删除");
        }
        if let Err(err) = self.history.delete(session_id) {
            return self.error("history_delete", &err);
        }
        self.context_usage.remove(session_id);
        if self.last_session_id.as_deref() == Some(session_id) {
            self.last_session_id = None;
        }
        vec![AiEvent::Sessions {
            sessions: self.history.list(),
        }]
    }

    fn history_clear(&mut self) -> Vec<AiEvent> {
        if self.active.is_some() {
            return self.error("history_clear", "正在生成中，无法清空历史");
        }
        if let Err(err) = self.history.clear() {
            return self.error("history_clear", &err);
        }
        self.context_usage.clear();
        self.last_session_id = None;
        vec![AiEvent::Sessions {
            sessions: self.history.list(),
        }]
    }

    fn config_save(
        &mut self,
        base_url: &str,
        model: &str,
        key: Option<String>,
        context_limit: Option<u32>,
    ) -> Vec<AiEvent> {
        // 保存配置不动联网搜索开关：它由输入区开关单独维护。
        let web_search = config::load(&self.config_path)
            .map(|existing| existing.web_search)
            .unwrap_or(false);
        let config = match config::validate_config_full(base_url, model, context_limit, web_search)
        {
            Ok(config) => config,
            Err(err) => return self.error("config_save", &err),
        };
        if let Some(key) = key.as_deref().filter(|key| !key.trim().is_empty()) {
            if let Err(err) = credentials::validate_key(key) {
                return self.error("config_save", &err);
            }
        }
        if let Err(err) = config::save(&self.config_path, &config) {
            return self.error("config_save", &err);
        }
        if let Some(key) = key.as_deref().filter(|key| !key.trim().is_empty()) {
            if let Err(err) = credentials::set(key) {
                return self.error("config_save", &err);
            }
        }
        vec![self.sync_event()]
    }

    fn web_search_set(&mut self, enabled: bool) -> Vec<AiEvent> {
        // 只改开关：接口地址、模型、上下文上限与密钥保持原样。
        let Some(existing) = config::load(&self.config_path) else {
            return self.error("web_search_set", "尚未配置 AI 接口");
        };
        let updated = AiConfig {
            web_search: enabled,
            ..existing
        };
        if let Err(err) = config::save(&self.config_path, &updated) {
            return self.error("web_search_set", &err);
        }
        log::info!("search: 联网搜索开关已设为 {enabled}");
        vec![self.sync_event()]
    }

    fn config_test(
        &mut self,
        base_url: &str,
        model: &str,
        key: Option<String>,
        main_thread: u32,
    ) -> Vec<AiEvent> {
        if self.test_running {
            return self.error("config_test", "正在测试连接，请稍候");
        }
        if self.models_running {
            return self.error("config_test", "正在获取模型列表，请稍候");
        }
        let config = match config::validate_config(base_url, model) {
            Ok(config) => config,
            Err(err) => return vec![AiEvent::TestResult(test_failure(&err, false, 0))],
        };
        let key = match key.filter(|key| !key.trim().is_empty()) {
            Some(key) => match credentials::validate_key(&key) {
                Ok(key) => key,
                Err(err) => return vec![AiEvent::TestResult(test_failure(&err, false, 0))],
            },
            None => match credentials::get() {
                Ok(Some(key)) => key,
                Ok(None) => {
                    return vec![AiEvent::TestResult(test_failure("请先填写密钥", false, 0))];
                }
                Err(err) => return vec![AiEvent::TestResult(test_failure(&err, false, 0))],
            },
        };
        self.test_running = true;
        let spawned = thread::Builder::new()
            .name("ai-test".to_string())
            .spawn(move || {
                let result = test_connection(&config, &key);
                push_event_wake(
                    Event::AiWorker(WorkerEvent::TestResult(result)),
                    main_thread,
                );
            });
        if let Err(err) = spawned {
            self.test_running = false;
            log::error!("ai: 启动测试线程失败：{err}");
            return self.error("config_test", "无法启动测试线程");
        }
        Vec::new()
    }

    fn model_list(&mut self, base_url: &str, main_thread: u32) -> Vec<AiEvent> {
        if self.models_running {
            return self.error("model_list", "正在获取模型列表，请稍候");
        }
        if self.test_running {
            return self.error("model_list", "正在测试连接，请稍候");
        }
        let base_url = match config::validate_base_url(base_url) {
            Ok(base_url) => base_url,
            Err(err) => return self.error("model_list", &err),
        };
        let key = match credentials::get() {
            Ok(Some(key)) => key,
            Ok(None) => return self.error("model_list", "请先设置 API 密钥"),
            Err(err) => return self.error("model_list", &err),
        };
        self.models_running = true;
        let spawned = thread::Builder::new()
            .name("ai-models".to_string())
            .spawn(move || {
                let result = fetch_model_list(&base_url, &key);
                push_event_wake(
                    Event::AiWorker(WorkerEvent::ModelListResult(result)),
                    main_thread,
                );
            });
        if let Err(err) = spawned {
            self.models_running = false;
            log::error!("ai: 启动模型列表线程失败：{err}");
            return self.error("model_list", "无法启动模型列表线程");
        }
        Vec::new()
    }

    fn new_chat(&mut self) -> Vec<AiEvent> {
        if self.active.is_some() {
            return self.error("new_chat", "正在生成中，请先停止当前回复");
        }
        self.last_session_id = None;
        self.pending = None;
        vec![AiEvent::Attachment { attachment: None }]
    }

    fn key_get(&self) -> Vec<AiEvent> {
        match credentials::get() {
            Ok(key) => vec![AiEvent::Key { key }],
            Err(err) => self.error("key_get", &err),
        }
    }

    fn key_clear(&self) -> Vec<AiEvent> {
        match credentials::delete() {
            Ok(_) => vec![AiEvent::Key { key: None }],
            Err(err) => self.error("key_clear", &err),
        }
    }

    fn error(&self, op: &str, message: &str) -> Vec<AiEvent> {
        vec![AiEvent::Error {
            op: op.to_string(),
            message: message.to_string(),
        }]
    }
}

/// 组装聊天请求体：带图用户消息从会话目录读取 PNG，以 data URL 发送；图片字节不进入
/// 会话 JSON 与日志；读图失败时明确报错，不静默降级为纯文本。
/// 通用回答格式提示与联网检索资料块合并为唯一一条 system 消息，只进当次请求、不写入历史文件。
fn build_chat_body(
    history: &HistoryStore,
    config: &AiConfig,
    session: &Session,
    include_usage: bool,
    injection: Option<&str>,
) -> Result<String, String> {
    let mut messages = Vec::new();
    let mut system = String::from(ANSWER_STYLE_PROMPT);
    if let Some(block) = injection.filter(|block| !block.trim().is_empty()) {
        system.push_str("\n\n");
        system.push_str(block);
    }
    messages.push(json!({ "role": "system", "content": system }));
    for message in &session.messages {
        match message.role {
            Role::User => match &message.image {
                Some(image) => match history.load_image(&session.id, &image.file) {
                    Some(bytes) => {
                        let mut parts = Vec::new();
                        if !message.content.is_empty() {
                            parts.push(json!({ "type": "text", "text": message.content }));
                        }
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": { "url": crate::imaging::data_url(&bytes) }
                        }));
                        messages.push(json!({
                            "role": "user",
                            "content": parts,
                        }));
                    }
                    None => {
                        log::warn!("ai: 会话图片缺失：{}", image.file);
                        return Err(format!("会话图片缺失，无法带图发送：{}", image.file));
                    }
                },
                None => messages.push(json!({
                    "role": "user",
                    "content": message.content,
                })),
            },
            Role::Assistant => {
                if !message.content.is_empty() {
                    messages.push(json!({
                        "role": "assistant",
                        "content": message.content,
                    }));
                }
            }
        }
    }
    let mut payload = json!({
        "model": config.model,
        "messages": messages,
        "stream": true,
    });
    if include_usage {
        payload["stream_options"] = json!({ "include_usage": true });
    }
    Ok(payload.to_string())
}

/// 通用回答格式：结论先行、重点加粗、短标签分点、末尾通俗总结；
/// 短问题保持简洁，资料不足说明缺口，不为排版编造事实。
const ANSWER_STYLE_PROMPT: &str = "回答格式要求（适用于所有问题）：\n\
1. 第一句直接回答问题、给出结论，或明确说明无法确认；不要用“好的”“这是一个好问题”等铺垫。\n\
2. 需要展开时用 2–5 条短点，每条以加粗的短标签开头（例如 **是什么**：……）；对比、盘点、步骤类问题优先这样组织。\n\
3. 简短问题直接回答，不要为了格式硬分点、堆标题或重复结论。\n\
4. 关键结论、重点词用 **加粗** 标出，保持自然易读，不写套话。\n\
5. 末尾可用一句通俗的话总结结论；如果回答本来只有一两句，可以不写。\n\
6. 资料不足或不确定时，明确说明缺少什么、哪些是推断；不要为了排版编造事实、来源或链接。若提供了联网资料，按其中的引用规则标注来源。";

pub(crate) fn chat_headers(key: &str) -> (String, Vec<(&'static str, String)>) {
    let authorization = format!("Bearer {key}");
    (
        authorization,
        vec![
            ("Content-Type", "application/json".to_string()),
            ("Accept", "text/event-stream".to_string()),
        ],
    )
}

/// 用同一模型做一次轻量的检索查询规划；失败或解析为空返回空，由调用方回退本地清洗检索词。
/// 规划请求只用于当次联网检索，不写入会话历史，也不记录问题或查询文本。
#[allow(clippy::too_many_arguments)]
fn plan_search_queries(
    url: &super::config::HttpUrl,
    config: &AiConfig,
    key: &str,
    messages: &[Message],
    query: &str,
    previous: Option<&[String]>,
    cancel: &AtomicBool,
) -> Vec<String> {
    let mut system = String::from(
        "你是检索查询规划器。根据对话把用户问题改写成 1 到 3 个适合搜索引擎的简短核心查询，每条一行，可用中文或英文；不要编号、不要解释、不要链接，每行不超过 40 个字。\n注意：「简要」「简单」「简短」「详细」「介绍一下」「说说」「告诉我」「总结一下」「概括」「帮我查一下」等是输出要求或任务词，不是检索关键词；只保留实体、主题、时间与限定条件，时效问题保留最新、年份等时间信息。",
    );
    let mut content_parts = Vec::new();
    let visible: Vec<&Message> = messages
        .iter()
        .filter(|message| !message.content.trim().is_empty())
        .collect();
    let start = visible.len().saturating_sub(PLAN_CONTEXT_MESSAGES);
    for message in &visible[start..] {
        let label = match message.role {
            Role::User => "用户",
            Role::Assistant => "助手",
        };
        let text: String = message.content.chars().take(PLAN_MESSAGE_CHARS).collect();
        content_parts.push(format!("{label}：{text}"));
    }
    content_parts.push(format!("当前问题：{query}"));
    if let Some(previous) = previous {
        system.push_str(
            "\n这是第二轮规划：上一轮检索没有找到相关资料，请换用不同的同义词、更具体或更通用的说法，不要重复上一轮查询。",
        );
        content_parts.push(format!("上一轮检索词：{}", previous.join("；")));
    }
    let body = json!({
        "model": config.model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": content_parts.join("\n") },
        ],
        "max_tokens": 120,
        "temperature": 0,
        "stream": false,
    })
    .to_string();
    let authorization = format!("Bearer {key}");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("Content-Type", "application/json"),
        ("Accept", "application/json"),
    ];
    let mut response_body = Vec::new();
    let response = http::request(
        "POST",
        url,
        &headers,
        Some(body.as_bytes()),
        PLAN_TIMEOUTS,
        http::RedirectPolicy::Never,
        cancel,
        |head, chunk| {
            if (200..300).contains(&head.status) {
                append_limited(&mut response_body, chunk, PLAN_BODY_LIMIT_BYTES);
            }
            Ok(())
        },
    );
    let retry = previous.is_some();
    match response {
        Ok(head) if (200..300).contains(&head.status) => {
            let queries = search::parse_plan_response(&response_body);
            log::info!("search: plan ok retry={retry} queries={}", queries.len());
            queries
        }
        Ok(head) => {
            log::warn!("search: plan failed retry={retry} status={}", head.status);
            Vec::new()
        }
        Err(error) => {
            log::warn!("search: plan failed retry={retry} kind={:?}", error.kind);
            Vec::new()
        }
    }
}

/// 把检索阶段事件送回壳主线程；事件只带来源元数据，不写日志。
#[allow(clippy::too_many_arguments)]
fn push_search_status(
    session_id: &str,
    phase: SearchPhase,
    provider: &str,
    hits: usize,
    elapsed_ms: u64,
    injection_tokens: u32,
    sources: Vec<Source>,
    main_thread: u32,
) {
    push_event_wake(
        Event::AiWorker(WorkerEvent::SearchStatus {
            session_id: session_id.to_string(),
            phase,
            provider: provider.to_string(),
            hits,
            elapsed_ms,
            injection_tokens,
            sources,
        }),
        main_thread,
    );
}

#[allow(clippy::too_many_arguments)]
fn run_chat_worker(
    url: super::config::HttpUrl,
    config: AiConfig,
    messages: Vec<Message>,
    history_dir: PathBuf,
    search_query: Option<String>,
    request_message_count: usize,
    key: &str,
    session_id: String,
    cancel: Arc<AtomicBool>,
    main_thread: u32,
) {
    let (authorization, extra_headers) = chat_headers(key);
    let mut headers: Vec<(&str, &str)> = vec![("Authorization", authorization.as_str())];
    for (name, value) in &extra_headers {
        headers.push((name, value.as_str()));
    }

    // 联网检索：规划 -> 多路合并 -> 低相关换词重试一次；失败不阻断回答，改为注入未检索到资料说明。
    let injection = search_query.as_ref().map(|query| {
        push_search_status(
            &session_id,
            SearchPhase::Searching,
            "",
            0,
            0,
            0,
            Vec::new(),
            main_thread,
        );
        let started = Instant::now();
        let first_queries = {
            let planned = plan_search_queries(&url, &config, key, &messages, query, None, &cancel);
            if planned.is_empty() {
                vec![query.clone()]
            } else {
                planned
            }
        };
        let result = search::search_with_retry(
            &first_queries,
            |queries| search::search_queries(queries, &cancel),
            |_kind| {
                let planned = plan_search_queries(
                    &url,
                    &config,
                    key,
                    &messages,
                    query,
                    Some(&first_queries),
                    &cancel,
                );
                if !planned.is_empty() {
                    return planned;
                }
                let fallback = search::local_retry_query(query);
                if fallback.is_empty() {
                    Vec::new()
                } else {
                    vec![fallback]
                }
            },
        );
        match result {
            Ok(outcome) => {
                let mut hits = Vec::new();
                let mut sources = Vec::new();
                for hit in outcome.hits {
                    let source = Source {
                        title: hit.title.clone(),
                        url: hit.url.clone(),
                        snippet: hit.snippet.clone(),
                    };
                    if source.is_valid() {
                        hits.push(hit);
                        sources.push(source);
                    }
                }
                if hits.is_empty() {
                    log::warn!("search: 结果没有可用来源，按未检索到资料继续回答");
                    let block = search::build_failure_block("检索结果不可用");
                    let injection_tokens = context::estimate_text_tokens(&block);
                    push_search_status(
                        &session_id,
                        SearchPhase::Failed,
                        "none",
                        0,
                        started.elapsed().as_millis() as u64,
                        injection_tokens,
                        Vec::new(),
                        main_thread,
                    );
                    block
                } else {
                    let block = search::build_injection_block(&hits);
                    let injection_tokens = context::estimate_text_tokens(&block);
                    let count = hits.len();
                    push_search_status(
                        &session_id,
                        SearchPhase::Done,
                        &outcome.provider,
                        count,
                        outcome.elapsed_ms,
                        injection_tokens,
                        sources,
                        main_thread,
                    );
                    block
                }
            }
            Err(error) => {
                log::warn!(
                    "search: 检索失败 kind={:?} reason={}，按未检索到资料继续回答",
                    error.kind,
                    error.reason
                );
                let block = search::build_failure_block(error.reason);
                let injection_tokens = context::estimate_text_tokens(&block);
                push_search_status(
                    &session_id,
                    SearchPhase::Failed,
                    "none",
                    0,
                    started.elapsed().as_millis() as u64,
                    injection_tokens,
                    Vec::new(),
                    main_thread,
                );
                block
            }
        }
    });

    // 检索内容只在内存里拼进本次请求，不写历史文件。
    let session = Session {
        id: session_id.clone(),
        title: String::new(),
        created_at: 0,
        updated_at: 0,
        messages,
        origin: None,
    };
    let history = HistoryStore::new(history_dir);
    let build = |include_usage: bool| {
        build_chat_body(
            &history,
            &config,
            &session,
            include_usage,
            injection.as_deref(),
        )
    };
    let body_with_usage = match build(!INCLUDE_USAGE_UNSUPPORTED.load(Ordering::Relaxed)) {
        Ok(body) => body,
        Err(err) => {
            push_event_wake(
                Event::AiWorker(WorkerEvent::Finished {
                    session_id,
                    state: "error".to_string(),
                    error: Some(UiError {
                        message: err,
                        action: Some("重试".to_string()),
                        retry_after_seconds: None,
                    }),
                    usage: None,
                }),
                main_thread,
            );
            return;
        }
    };
    let body_fallback = match build(false) {
        Ok(body) => body,
        Err(err) => {
            push_event_wake(
                Event::AiWorker(WorkerEvent::Finished {
                    session_id,
                    state: "error".to_string(),
                    error: Some(UiError {
                        message: err,
                        action: Some("重试".to_string()),
                        retry_after_seconds: None,
                    }),
                    usage: None,
                }),
                main_thread,
            );
            return;
        }
    };

    let attempted_usage = body_with_usage != body_fallback;
    let (mut result, mut stream_state) = execute_chat_request(
        &url,
        &headers,
        &body_with_usage,
        &session_id,
        &cancel,
        main_thread,
    );
    if attempted_usage
        && !cancel.load(Ordering::Relaxed)
        && matches!(&result, Ok(head) if head.status == 400)
        && context::is_include_usage_rejected(&stream_state.error_body)
    {
        INCLUDE_USAGE_UNSUPPORTED.store(true, Ordering::Relaxed);
        log::info!("ai: 服务端拒绝 stream_options.include_usage，自动去掉字段重试并缓存");
        let retried = execute_chat_request(
            &url,
            &headers,
            &body_fallback,
            &session_id,
            &cancel,
            main_thread,
        );
        result = retried.0;
        stream_state = retried.1;
    }
    let cancelled = cancel.load(Ordering::Relaxed)
        || matches!(&result, Err(error) if error.kind == HttpErrorKind::Cancelled);
    let usage = stream_state
        .prompt_tokens
        .map(|prompt_tokens| ContextUsage {
            prompt_tokens,
            request_message_count,
        });
    let outcome = if cancelled {
        ("interrupted", None)
    } else {
        match result {
            Err(error) => ("error", Some(http_error_to_ui(&error))),
            Ok(head) => {
                if !(200..300).contains(&head.status) {
                    ("error", Some(status_error(&head, &stream_state.error_body)))
                } else if let Some(message) = stream_state.stream_error.take() {
                    let error = if context::is_context_length_error(&message) {
                        context_full_error()
                    } else {
                        UiError {
                            message,
                            action: Some("重试".to_string()),
                            retry_after_seconds: None,
                        }
                    };
                    ("error", Some(error))
                } else if stream_state.got_text || stream_state.done {
                    ("done", None)
                } else {
                    (
                        "error",
                        Some(UiError {
                            message: "服务返回了空响应".to_string(),
                            action: Some("重试".to_string()),
                            retry_after_seconds: None,
                        }),
                    )
                }
            }
        }
    };
    push_event_wake(
        Event::AiWorker(WorkerEvent::Finished {
            session_id,
            state: outcome.0.to_string(),
            error: outcome.1,
            usage,
        }),
        main_thread,
    );
}

fn execute_chat_request(
    url: &super::config::HttpUrl,
    headers: &[(&str, &str)],
    body: &str,
    session_id: &str,
    cancel: &Arc<AtomicBool>,
    main_thread: u32,
) -> (Result<ResponseHead, HttpError>, StreamState) {
    let mut parser = SseParser::new();
    let mut stream_state = StreamState::default();
    let result = http::request(
        "POST",
        url,
        headers,
        Some(body.as_bytes()),
        HttpTimeouts::default(),
        http::RedirectPolicy::Never,
        cancel,
        |head, chunk| {
            if cancel.load(Ordering::Relaxed) {
                return Err(HttpError::cancelled());
            }
            if !(200..300).contains(&head.status) {
                append_limited(&mut stream_state.error_body, chunk, ERROR_BODY_LIMIT);
                return Ok(());
            }
            if stream_state.stream_error.is_some() {
                return Ok(());
            }
            for event in parser.feed(chunk) {
                process_sse_event(event, &mut stream_state, session_id, cancel, main_thread);
                if stream_state.stream_error.is_some() {
                    break;
                }
            }
            Ok(())
        },
    );
    if matches!(&result, Ok(head) if (200..300).contains(&head.status)) {
        if let Some(event) = parser.finish() {
            if event.data == "[DONE]" {
                stream_state.done = true;
            } else if !event.data.is_empty() {
                process_sse_event(event, &mut stream_state, session_id, cancel, main_thread);
            }
        }
    }
    (result, stream_state)
}

#[derive(Debug, Clone, Default)]
struct StreamState {
    error_body: Vec<u8>,
    done: bool,
    got_text: bool,
    stream_error: Option<String>,
    prompt_tokens: Option<u32>,
}

fn process_sse_event(
    event: super::sse::SseEvent,
    state: &mut StreamState,
    session_id: &str,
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
        state.stream_error = Some(sanitize_error_text(message));
        return;
    }
    if let Some(prompt_tokens) = context::extract_prompt_tokens(&value) {
        state.prompt_tokens = Some(prompt_tokens);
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
            if !delta.is_empty() {
                state.got_text = true;
                push_event_wake(
                    Event::AiWorker(WorkerEvent::Delta {
                        session_id: session_id.to_string(),
                        delta: delta.to_string(),
                    }),
                    main_thread,
                );
            }
        }
    }
}

fn fetch_model_list(base_url: &str, key: &str) -> ModelListResult {
    let models_url = match config::models_url_for_base(base_url) {
        Ok(url) => url,
        Err(err) => return model_list_failure(&err),
    };
    let authorization = format!("Bearer {key}");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("Accept", "application/json"),
    ];
    let cancel = AtomicBool::new(false);
    let mut body = Vec::new();
    let response = http::request(
        "GET",
        &models_url,
        &headers,
        None,
        HttpTimeouts::default(),
        http::RedirectPolicy::Never,
        &cancel,
        |head, chunk| {
            if head.status == 200 {
                append_limited(&mut body, chunk, BODY_LIMIT_BYTES);
            } else {
                append_limited(&mut body, chunk, ERROR_BODY_LIMIT);
            }
            Ok(())
        },
    );
    match response {
        Err(error) => model_list_failure(&http_error_to_ui(&error).message),
        Ok(head) if head.status == 200 => match extract_model_ids(&body) {
            None => model_list_failure("无法解析模型列表"),
            Some(ids) if ids.is_empty() => model_list_failure("接口未返回可用模型"),
            Some(ids) => {
                let truncated = ids.len() > MAX_MODEL_LIST_ITEMS;
                let models: Vec<String> = ids.into_iter().take(MAX_MODEL_LIST_ITEMS).collect();
                ModelListResult {
                    ok: true,
                    message: format!("已获取 {} 个模型", models.len()),
                    models,
                    truncated,
                }
            }
        },
        Ok(head) if head.status == 404 || head.status == 405 => {
            model_list_failure(&format!("接口不支持模型列表（HTTP {}）", head.status))
        }
        Ok(head) => model_list_failure(&status_error(&head, &body).message),
    }
}

fn model_list_failure(message: &str) -> ModelListResult {
    ModelListResult {
        ok: false,
        models: Vec::new(),
        truncated: false,
        message: message.to_string(),
    }
}

fn test_connection(config: &AiConfig, key: &str) -> TestResult {
    let started = Instant::now();
    let https = config.chat_url().map(|url| url.secure).unwrap_or(false);
    let models_url = match config.models_url() {
        Ok(url) => url,
        Err(err) => return test_failure_at(&err, https, started),
    };
    let authorization = format!("Bearer {key}");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("Accept", "application/json"),
    ];
    let cancel = AtomicBool::new(false);
    let mut body = Vec::new();
    let response = http::request(
        "GET",
        &models_url,
        &headers,
        None,
        HttpTimeouts::default(),
        http::RedirectPolicy::Never,
        &cancel,
        |head, chunk| {
            if (200..300).contains(&head.status) {
                append_limited(&mut body, chunk, BODY_LIMIT_BYTES);
            } else {
                append_limited(&mut body, chunk, ERROR_BODY_LIMIT);
            }
            Ok(())
        },
    );
    match response {
        Err(error) => test_failure_at_ui(http_error_to_ui(&error), https, started),
        Ok(head) if head.status == 200 => {
            if models_contain(&body, &config.model) {
                test_success(&config.model, https, started)
            } else if models_parse_ok(&body) {
                test_failure_at("模型列表中未找到该模型", https, started)
            } else {
                test_failure_at("无法解析模型列表", https, started)
            }
        }
        Ok(head) if head.status == 404 || head.status == 405 => {
            test_fallback_chat(config, key, https, started)
        }
        Ok(head) => {
            let error = status_error(&head, &body);
            test_failure_at_ui(error, https, started)
        }
    }
}

fn test_fallback_chat(config: &AiConfig, key: &str, https: bool, started: Instant) -> TestResult {
    let chat_url = match config.chat_url() {
        Ok(url) => url,
        Err(err) => return test_failure_at(&err, https, started),
    };
    let authorization = format!("Bearer {key}");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("Content-Type", "application/json"),
        ("Accept", "application/json"),
    ];
    let body = json!({
        "model": config.model,
        "messages": [{ "role": "user", "content": "ping" }],
        "max_tokens": 1,
        "stream": false,
    })
    .to_string();
    let cancel = AtomicBool::new(false);
    let mut response_body = Vec::new();
    let response = http::request(
        "POST",
        &chat_url,
        &headers,
        Some(body.as_bytes()),
        HttpTimeouts::default(),
        http::RedirectPolicy::Never,
        &cancel,
        |head, chunk| {
            if (200..300).contains(&head.status) {
                append_limited(&mut response_body, chunk, BODY_LIMIT_BYTES);
            } else {
                append_limited(&mut response_body, chunk, ERROR_BODY_LIMIT);
            }
            Ok(())
        },
    );
    match response {
        Err(error) => test_failure_at_ui(http_error_to_ui(&error), https, started),
        Ok(head) if (200..300).contains(&head.status) => {
            test_success(&config.model, https, started)
        }
        Ok(head) => {
            let error = status_error(&head, &response_body);
            test_failure_at_ui(error, https, started)
        }
    }
}

fn test_success(model: &str, https: bool, started: Instant) -> TestResult {
    TestResult {
        ok: true,
        model: Some(model.to_string()),
        latency_ms: started.elapsed().as_millis() as u64,
        https,
        message: "连接成功".to_string(),
        action: None,
        retry_after_seconds: None,
    }
}

fn test_failure(message: &str, https: bool, latency_ms: u64) -> TestResult {
    TestResult {
        ok: false,
        model: None,
        latency_ms,
        https,
        message: message.to_string(),
        action: Some("重试".to_string()),
        retry_after_seconds: None,
    }
}

fn test_failure_at(message: &str, https: bool, started: Instant) -> TestResult {
    test_failure(message, https, started.elapsed().as_millis() as u64)
}

fn test_failure_at_ui(error: UiError, https: bool, started: Instant) -> TestResult {
    TestResult {
        ok: false,
        model: None,
        latency_ms: started.elapsed().as_millis() as u64,
        https,
        message: error.message,
        action: error.action,
        retry_after_seconds: error.retry_after_seconds,
    }
}

fn models_parse_ok(body: &[u8]) -> bool {
    extract_model_ids(body).is_some()
}

fn models_contain(body: &[u8], model: &str) -> bool {
    extract_model_ids(body).is_some_and(|ids| ids.iter().any(|id| id == model))
}

fn extract_model_ids(body: &[u8]) -> Option<Vec<String>> {
    let value: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let items = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.as_array())?;
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(raw) = item
            .as_str()
            .or_else(|| item.get("id").and_then(Value::as_str))
        else {
            continue;
        };
        let id = raw.trim();
        if id.is_empty()
            || id.chars().count() > config::MAX_MODEL_CHARS
            || id.chars().any(|c| c.is_control())
        {
            continue;
        }
        if seen.insert(id.to_string()) {
            ids.push(id.to_string());
        }
    }
    Some(ids)
}

pub(crate) fn append_limited(buffer: &mut Vec<u8>, chunk: &[u8], limit: usize) {
    let remaining = limit.saturating_sub(buffer.len());
    if remaining > 0 {
        let take = remaining.min(chunk.len());
        buffer.extend_from_slice(&chunk[..take]);
    }
}

pub(crate) fn sanitize_error_text(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return "服务返回了错误".to_string();
    }
    let mut result: String = collapsed.chars().take(ERROR_TEXT_CHARS).collect();
    if result.is_empty() {
        result = "服务返回了错误".to_string();
    }
    result
}

fn error_detail(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let message = value
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .or_else(|| value.get("message").and_then(Value::as_str))?;
    let text = sanitize_error_text(message);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn context_full_error() -> UiError {
    UiError {
        message: "上下文已满，请新建会话继续".to_string(),
        action: Some("新会话".to_string()),
        retry_after_seconds: None,
    }
}

pub(crate) fn status_error(head: &ResponseHead, body: &[u8]) -> UiError {
    let status = head.status;
    if matches!(status, 400 | 413) {
        let raw_body = String::from_utf8_lossy(body);
        if context::is_context_length_error(&raw_body) {
            return context_full_error();
        }
    }
    match status {
        401 | 403 => UiError {
            message: "密钥无效或无权限".to_string(),
            action: Some("检查密钥".to_string()),
            retry_after_seconds: None,
        },
        429 => {
            let retry_after_seconds = head.retry_after_seconds.map(|seconds| seconds.min(3600));
            let message = match retry_after_seconds {
                Some(seconds) if seconds > 0 => {
                    format!("请求过于频繁，请 {seconds} 秒后重试")
                }
                _ => "请求过于频繁，请稍后重试".to_string(),
            };
            UiError {
                message,
                action: Some("重试".to_string()),
                retry_after_seconds,
            }
        }
        400 => {
            let message = match error_detail(body) {
                Some(detail) => format!("请求被拒绝：{detail}"),
                None => "请求被拒绝，请检查配置或模型".to_string(),
            };
            UiError {
                message,
                action: Some("检查配置".to_string()),
                retry_after_seconds: None,
            }
        }
        404 => UiError {
            message: "接口地址或模型不存在".to_string(),
            action: Some("检查配置".to_string()),
            retry_after_seconds: None,
        },
        500..=599 => UiError {
            message: format!("服务暂时不可用（HTTP {status}）"),
            action: Some("重试".to_string()),
            retry_after_seconds: None,
        },
        _ => UiError {
            message: format!("接口返回错误（HTTP {status}）"),
            action: Some("重试".to_string()),
            retry_after_seconds: None,
        },
    }
}

pub(crate) fn http_error_to_ui(error: &HttpError) -> UiError {
    let (message, action) = match &error.kind {
        HttpErrorKind::Timeout => ("请求超时".to_string(), "重试"),
        HttpErrorKind::CannotConnect => ("无法连接到接口地址".to_string(), "检查网络或接口地址"),
        HttpErrorKind::ConnectionError => ("连接已中断".to_string(), "重试"),
        HttpErrorKind::Tls => ("HTTPS 证书校验失败".to_string(), "检查接口地址"),
        HttpErrorKind::TooLarge => ("请求内容过大".to_string(), "缩短消息"),
        HttpErrorKind::Cancelled => ("已停止生成".to_string(), "重试"),
        HttpErrorKind::WinHttp(code) => (format!("网络请求失败（错误 {code}）"), "重试"),
    };
    UiError {
        message,
        action: Some(action.to_string()),
        retry_after_seconds: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_ask_rejects_invalid_handoff_before_network() {
        let mut service = AiService::new();
        let events = service.start_ask("", "回答", "追问", 0);
        assert!(matches!(
            events.as_slice(),
            [AiEvent::Error { op, message }] if op == "send" && message == "缺少首次提问内容"
        ));
        let events = service.start_ask("任务", "回答", "   ", 0);
        assert!(matches!(
            events.as_slice(),
            [AiEvent::Error { op, message }] if op == "send" && message == "请输入问题"
        ));
    }

    #[test]
    fn pending_png_is_available_only_for_current_attachment_id() {
        let mut service = AiService::new();
        let png = vec![137, 80, 78, 71];
        let events =
            service.set_pending_image(png.clone(), 2, 2, "data:image/png;base64,AA==".into());
        let id = match &events[0] {
            AiEvent::Attachment {
                attachment: Some(attachment),
            } => attachment.id.clone(),
            other => panic!("unexpected event: {other:?}"),
        };
        assert_eq!(service.pending_png(&id), Some(png));
        assert_eq!(service.pending_png("img-0"), None);
        service.clear_pending();
        assert_eq!(service.pending_png(&id), None);
    }

    #[test]
    fn resolves_search_query_and_reuses_previous_on_retry() {
        fn message(role: Role, content: &str) -> Message {
            Message {
                role,
                content: content.into(),
                status: MessageStatus::Done,
                created_at: 1,
                image: None,
                sources: Vec::new(),
            }
        }

        let retry = vec![
            message(Role::User, "北京天气怎么样"),
            message(Role::Assistant, "晴"),
            message(Role::User, "重试联网搜索"),
        ];
        assert_eq!(
            search_query_for_messages(&retry).as_deref(),
            Some("北京天气")
        );

        let fresh = vec![message(Role::User, "你能联网搜索吗")];
        assert_eq!(
            search_query_for_messages(&fresh).as_deref(),
            Some("联网搜索")
        );

        // 重试是第一条消息时没有可复用的上一问。
        let first_retry = vec![message(Role::User, "重试联网搜索")];
        assert!(search_query_for_messages(&first_retry).is_none());

        // 不是重试命令，即使清洗后为空也不应偷用上一问。
        let punctuation = vec![message(Role::User, "...")];
        assert!(search_query_for_messages(&punctuation).is_none());

        // 「重试机制是什么」是正常问题，不是重试命令。
        let mechanism = vec![
            message(Role::User, "天气"),
            message(Role::Assistant, "晴"),
            message(Role::User, "重试机制是什么"),
        ];
        assert_eq!(
            search_query_for_messages(&mechanism).as_deref(),
            Some("重试机制")
        );
    }

    #[test]
    fn builds_chat_body_from_visible_messages() {
        let config = AiConfig {
            base_url: "https://api.example.com/v1".into(),
            model: "m".into(),
            context_limit: None,
            web_search: false,
        };
        let session = Session {
            id: "s".into(),
            title: "t".into(),
            created_at: 1,
            updated_at: 1,
            messages: vec![
                Message {
                    role: Role::User,
                    content: "问".into(),
                    status: MessageStatus::Done,
                    created_at: 1,
                    image: None,
                    sources: Vec::new(),
                },
                Message {
                    role: Role::Assistant,
                    content: "答".into(),
                    status: MessageStatus::Done,
                    created_at: 2,
                    image: None,
                    sources: Vec::new(),
                },
                Message {
                    role: Role::User,
                    content: "再问".into(),
                    status: MessageStatus::Done,
                    created_at: 3,
                    image: None,
                    sources: Vec::new(),
                },
            ],
            origin: None,
        };
        let history = HistoryStore::new(std::env::temp_dir());
        let raw = build_chat_body(&history, &config, &session, true, None).unwrap();
        let body: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(body["model"], "m");
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
        let raw_no_usage = build_chat_body(&history, &config, &session, false, None).unwrap();
        let body_no_usage: Value = serde_json::from_str(&raw_no_usage).unwrap();
        assert!(body_no_usage.get("stream_options").is_none());
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["role"], "system");
        assert!(messages[0]["content"]
            .as_str()
            .unwrap()
            .contains("回答格式要求"));
        assert_eq!(messages[1]["role"], "user");
        assert_eq!(messages[1]["content"], "问");
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(messages[2]["content"], "答");
        assert_eq!(messages[3]["content"], "再问");
    }

    #[test]
    fn merges_answer_style_and_search_injection_into_one_system_message() {
        let config = AiConfig {
            base_url: "https://api.example.com/v1".into(),
            model: "m".into(),
            context_limit: None,
            web_search: true,
        };
        let session = Session {
            id: "s".into(),
            title: "t".into(),
            created_at: 1,
            updated_at: 1,
            messages: vec![Message {
                role: Role::User,
                content: "问".into(),
                status: MessageStatus::Done,
                created_at: 1,
                image: None,
                sources: Vec::new(),
            }],
            origin: None,
        };
        let history = HistoryStore::new(std::env::temp_dir());
        let raw = build_chat_body(&history, &config, &session, false, Some("检索资料块")).unwrap();
        let body: Value = serde_json::from_str(&raw).unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "system");
        let system = messages[0]["content"].as_str().unwrap();
        assert!(system.contains("回答格式要求"));
        assert!(system.contains("检索资料块"));
        assert_eq!(messages[1]["role"], "user");
    }

    #[test]
    fn builds_multimodal_body_for_image_messages() {
        let dir = std::env::temp_dir().join(format!(
            "floatlite-engine-test-{}-{}",
            std::process::id(),
            history::now_millis()
        ));
        let service = AiService {
            config_path: PathBuf::new(),
            history: HistoryStore::new(dir.clone()),
            active: None,
            test_running: false,
            models_running: false,
            last_session_id: None,
            pending: None,
            pending_seq: 0,
            context_usage: HashMap::new(),
        };
        let config = AiConfig {
            base_url: "https://api.example.com/v1".into(),
            model: "m".into(),
            context_limit: None,
            web_search: false,
        };
        let mut session = service.history.create_session("解释图片");
        let file = "msg-0.png".to_string();
        service
            .history
            .save_image(&session.id, &file, &[1, 2, 3])
            .unwrap();
        session.messages.push(Message {
            role: Role::User,
            content: "解释图片".into(),
            status: MessageStatus::Done,
            created_at: 1,
            image: Some(ImageMeta {
                file,
                width: 2,
                height: 2,
                thumbnail: "data:image/png;base64,AA==".into(),
            }),
            sources: Vec::new(),
        });
        let raw = build_chat_body(&service.history, &config, &session, false, None).unwrap();
        let body: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(body["messages"][0]["role"], "system");
        let content = body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[1]["type"], "image_url");
        assert!(content[1]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        service.history.delete_image(&session.id, "msg-0.png");
        let err = build_chat_body(&service.history, &config, &session, false, None).unwrap_err();
        assert!(err.contains("会话图片缺失"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn maps_http_statuses_to_one_line_errors() {
        let unauthorized = status_error(&head(401, None), b"{}");
        assert_eq!(unauthorized.message, "密钥无效或无权限");
        let limited = status_error(&head(429, Some(7)), b"{}");
        assert_eq!(limited.retry_after_seconds, Some(7));
        assert!(limited.message.contains("7"));
        let body = br#"{"error":{"message":"bad model\ncheck"}}"#;
        let bad = status_error(&head(400, None), body);
        assert!(bad.message.contains("bad model check"));
        assert_eq!(
            status_error(&head(500, None), b"{}").message,
            "服务暂时不可用（HTTP 500）"
        );
        let full = status_error(
            &head(400, None),
            br#"{"error":{"message":"This model's maximum context length is 8192 tokens."}}"#,
        );
        assert_eq!(full.message, "上下文已满，请新建会话继续");
        assert_eq!(full.action.as_deref(), Some("新会话"));
    }

    fn head(status: u16, retry_after_seconds: Option<u64>) -> ResponseHead {
        ResponseHead {
            status,
            retry_after_seconds,
            https: true,
        }
    }

    #[test]
    fn parses_model_lists() {
        assert!(models_contain(br#"{"data":[{"id":"m"},{"id":"x"}]}"#, "m"));
        assert!(!models_contain(br#"{"data":[{"id":"x"}]}"#, "m"));
        assert!(models_contain(br#"["m"]"#, "m"));
        assert!(models_parse_ok(br#"{"data":[]}"#));
        assert!(!models_parse_ok(b"not json"));
        assert_eq!(
            extract_model_ids(
                br#"{"data":[{"id":" b "},{"id":"a"},{"name":"x"},{"id":"b"},{"id":""},7]}"#
            ),
            Some(vec!["b".to_string(), "a".to_string()])
        );
        assert_eq!(
            extract_model_ids(br#"[{"id":"x"},"y"]"#),
            Some(vec!["x".to_string(), "y".to_string()])
        );
    }

    #[test]
    fn maps_transport_errors() {
        let error = HttpError {
            kind: HttpErrorKind::Timeout,
            code: None,
        };
        assert_eq!(http_error_to_ui(&error).message, "请求超时");
        let error = HttpError {
            kind: HttpErrorKind::Tls,
            code: None,
        };
        assert!(http_error_to_ui(&error).message.contains("证书"));
    }
}
