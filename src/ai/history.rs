//! 每会话 JSON 历史：会话/消息模型、图片元数据、读写与校验。
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const VERSION: u64 = 1;
const MAX_MESSAGES: usize = 5000;
const MAX_CONTENT_CHARS: usize = 2_000_000;
const MAX_TITLE_CHARS: usize = 200;
const MAX_ID_CHARS: usize = 64;
const TITLE_PREVIEW_CHARS: usize = 20;
const SESSION_KEYS: [&str; 6] = [
    "version",
    "id",
    "title",
    "created_at",
    "updated_at",
    "messages",
];
const SESSION_OPTIONAL_KEYS: [&str; 1] = ["origin"];
const MESSAGE_KEYS: [&str; 4] = ["role", "content", "status", "created_at"];
const IMAGE_KEYS: [&str; 4] = ["file", "width", "height", "thumbnail"];
const SOURCE_KEYS: [&str; 3] = ["title", "url", "snippet"];
const MAX_SOURCES: usize = 8;
pub(crate) const MAX_TOOL_TRACES: usize = 8;
const TOOL_TRACE_KEYS: [&str; 4] = ["name", "status", "input", "output"];
const MAX_TOOL_NAME_CHARS: usize = 32;
const MAX_TOOL_INPUT_CHARS: usize = 600;
const MAX_TOOL_OUTPUT_CHARS: usize = 1200;
pub(crate) const MAX_SOURCE_TITLE_CHARS: usize = 200;
pub(crate) const MAX_SOURCE_SNIPPET_CHARS: usize = 600;
pub(crate) const MAX_SOURCE_URL_CHARS: usize = 2048;
pub(crate) const MAX_IMAGE_DIMENSION: u32 = 16_000;
pub(crate) const MAX_IMAGE_THUMBNAIL_CHARS: usize = 2_000_000;

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    User,
    Assistant,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "user" => Some(Self::User),
            "assistant" => Some(Self::Assistant),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessageStatus {
    Done,
    Streaming,
    Error,
    Interrupted,
}

impl MessageStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Streaming => "streaming",
            Self::Error => "error",
            Self::Interrupted => "interrupted",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "done" => Some(Self::Done),
            "streaming" => Some(Self::Streaming),
            "error" => Some(Self::Error),
            "interrupted" => Some(Self::Interrupted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) role: Role,
    pub(crate) content: String,
    pub(crate) status: MessageStatus,
    pub(crate) created_at: u64,
    /// 用户消息附带的图片元数据；图片本体另存于 history/images/<session_id>/<file>。
    pub(crate) image: Option<ImageMeta>,
    /// 助手消息的联网检索来源（按回答里的 [n] 顺序）；不写日志、不参与上下文。
    pub(crate) sources: Vec<Source>,
    /// 助手消息的本地只读工具痕迹；仅用于展示，不参与请求上下文或日志。
    pub(crate) tools: Vec<ToolTrace>,
}

/// 一条检索来源元数据，随助手消息保存以便重开历史后还原行内来源。
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) snippet: String,
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Source")
            .field("title_chars", &self.title.chars().count())
            .field("url_chars", &self.url.chars().count())
            .field("snippet_chars", &self.snippet.chars().count())
            .finish()
    }
}

impl Source {
    pub(crate) fn to_value(&self) -> Value {
        json!({
            "title": self.title,
            "url": self.url,
            "snippet": self.snippet,
        })
    }

    pub(crate) fn is_valid(&self) -> bool {
        let title_len = self.title.chars().count();
        let url_len = self.url.chars().count();
        title_len > 0
            && title_len <= MAX_SOURCE_TITLE_CHARS
            && !self.title.contains('\0')
            && self.snippet.chars().count() <= MAX_SOURCE_SNIPPET_CHARS
            && !self.snippet.contains('\0')
            && url_len > 0
            && url_len <= MAX_SOURCE_URL_CHARS
            && !self.url.contains('\0')
            && valid_source_url(&self.url)
    }

    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if !has_exact_keys(object, &SOURCE_KEYS) {
            return None;
        }
        let source = Self {
            title: object.get("title")?.as_str()?.to_string(),
            url: object.get("url")?.as_str()?.to_string(),
            snippet: object.get("snippet")?.as_str()?.to_string(),
        };
        source.is_valid().then_some(source)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolTraceStatus {
    Ok,
    Error,
}

impl ToolTraceStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "ok" => Some(Self::Ok),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

/// 一条本地工具执行痕迹：只含工具名、状态与截断后的输入/输出，不存网页查询或正文。
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ToolTrace {
    pub(crate) name: String,
    pub(crate) status: ToolTraceStatus,
    pub(crate) input: String,
    pub(crate) output: String,
}

impl std::fmt::Debug for ToolTrace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolTrace")
            .field("name", &self.name)
            .field("status", &self.status.as_str())
            .field("input_chars", &self.input.chars().count())
            .field("output_chars", &self.output.chars().count())
            .finish()
    }
}

impl ToolTrace {
    /// 构造持久化/协议用的痕迹：控制字符归一化，超长内容截断，避免日志/历史校验失败。
    pub(crate) fn new(name: &str, status: ToolTraceStatus, input: &str, output: &str) -> Self {
        let name = clean_trace_text(name, MAX_TOOL_NAME_CHARS);
        let name = if name.trim().is_empty() {
            "tool".to_string()
        } else {
            name.trim().to_string()
        };
        Self {
            name,
            status,
            input: clean_trace_text(input, MAX_TOOL_INPUT_CHARS),
            output: clean_trace_text(output, MAX_TOOL_OUTPUT_CHARS),
        }
    }

    pub(crate) fn from_fields(name: &str, status: &str, input: &str, output: &str) -> Option<Self> {
        let trace = Self {
            name: name.to_string(),
            status: ToolTraceStatus::parse(status)?,
            input: input.to_string(),
            output: output.to_string(),
        };
        trace.is_valid().then_some(trace)
    }

    pub(crate) fn to_value(&self) -> Value {
        json!({
            "name": self.name,
            "status": self.status.as_str(),
            "input": self.input,
            "output": self.output,
        })
    }

    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if !has_exact_keys(object, &TOOL_TRACE_KEYS) {
            return None;
        }
        Self::from_fields(
            object.get("name")?.as_str()?,
            object.get("status")?.as_str()?,
            object.get("input")?.as_str()?,
            object.get("output")?.as_str()?,
        )
    }

    pub(crate) fn is_valid(&self) -> bool {
        let name_len = self.name.chars().count();
        name_len > 0
            && name_len <= MAX_TOOL_NAME_CHARS
            && !self.name.chars().any(char::is_control)
            && super::local_tools::is_local_tool(&self.name)
            && valid_trace_text(&self.input, MAX_TOOL_INPUT_CHARS)
            && valid_trace_text(&self.output, MAX_TOOL_OUTPUT_CHARS)
    }
}

fn clean_trace_text(text: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max_chars * 4));
    let mut chars = text.chars().peekable();
    let mut count = 0usize;
    while let Some(ch) = chars.next() {
        if count >= max_chars {
            break;
        }
        let normalized = if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            '\n'
        } else if ch == '\0' || (ch.is_control() && ch != '\n' && ch != '\t') {
            ' '
        } else {
            ch
        };
        out.push(normalized);
        count += 1;
    }
    out
}

fn valid_trace_text(text: &str, max_chars: usize) -> bool {
    text.chars().count() <= max_chars
        && !text
            .chars()
            .any(|ch| ch == '\0' || (ch.is_control() && ch != '\n' && ch != '\t'))
}

fn valid_source_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    match rest {
        Some(rest) => {
            !rest.is_empty()
                && !rest.starts_with('/')
                && !url.chars().any(|c| c.is_control() || c.is_whitespace())
        }
        None => false,
    }
}

/// 会话来源；普通会话为 None。`selection_ask` 表示由划词追问创建。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionOrigin {
    SelectionAsk,
}

impl SessionOrigin {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::SelectionAsk => "selection_ask",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "selection_ask" => Some(Self::SelectionAsk),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ImageMeta {
    pub(crate) file: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// 小尺寸 data URL，供重开历史时直接显示缩略图。
    pub(crate) thumbnail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) created_at: u64,
    pub(crate) updated_at: u64,
    pub(crate) messages: Vec<Message>,
    pub(crate) origin: Option<SessionOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionSummary {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) created_at: u64,
    pub(crate) updated_at: u64,
    pub(crate) message_count: usize,
    pub(crate) origin: Option<SessionOrigin>,
}

impl Session {
    pub(crate) fn summary(&self) -> SessionSummary {
        SessionSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            created_at: self.created_at,
            updated_at: self.updated_at,
            message_count: self.messages.len(),
            origin: self.origin,
        }
    }

    pub(crate) fn recover_interrupted(&mut self) -> bool {
        let mut changed = false;
        for message in &mut self.messages {
            if message.role == Role::Assistant && message.status == MessageStatus::Streaming {
                message.status = MessageStatus::Interrupted;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn to_value(&self) -> Value {
        let mut value = json!({
            "version": VERSION,
            "id": self.id,
            "title": self.title,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
            "messages": self.messages.iter().map(|message| {
                let image = match &message.image {
                    Some(image) => json!({
                        "file": image.file,
                        "width": image.width,
                        "height": image.height,
                        "thumbnail": image.thumbnail,
                    }),
                    None => Value::Null,
                };
                let mut value = json!({
                    "role": message.role.as_str(),
                    "content": message.content,
                    "status": message.status.as_str(),
                    "created_at": message.created_at,
                    "image": image,
                });
                if !message.sources.is_empty() {
                    value["sources"] = Value::Array(
                        message.sources.iter().map(Source::to_value).collect(),
                    );
                }
                if !message.tools.is_empty() {
                    value["tools"] = Value::Array(
                        message.tools.iter().map(ToolTrace::to_value).collect(),
                    );
                }
                value
            }).collect::<Vec<_>>(),
        });
        if let Some(origin) = self.origin {
            value["origin"] = json!(origin.as_str());
        }
        value
    }

    pub(crate) fn encode(&self) -> String {
        self.to_value().to_string()
    }

    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if !has_allowed_keys(object, &SESSION_KEYS, &SESSION_OPTIONAL_KEYS) {
            return None;
        }
        let origin = match value.get("origin") {
            None => None,
            Some(raw) => Some(SessionOrigin::parse(raw.as_str()?)?),
        };
        if value.get("version")?.as_u64()? != VERSION {
            return None;
        }
        let id = value.get("id")?.as_str()?;
        if !valid_id(id) {
            return None;
        }
        let title = value.get("title")?.as_str()?;
        if title.chars().count() > MAX_TITLE_CHARS || title.contains('\0') {
            return None;
        }
        let created_at = value.get("created_at")?.as_u64()?;
        let updated_at = value.get("updated_at")?.as_u64()?;
        let raw_messages = value.get("messages")?.as_array()?;
        if raw_messages.len() > MAX_MESSAGES {
            return None;
        }
        let mut messages = Vec::with_capacity(raw_messages.len());
        for raw in raw_messages {
            let message = raw.as_object()?;
            if !has_allowed_keys(message, &MESSAGE_KEYS, &["image", "sources", "tools"]) {
                return None;
            }
            let role = Role::parse(raw.get("role")?.as_str()?)?;
            let status = MessageStatus::parse(raw.get("status")?.as_str()?)?;
            if role == Role::User && status != MessageStatus::Done {
                return None;
            }
            let content = raw.get("content")?.as_str()?;
            if content.chars().count() > MAX_CONTENT_CHARS {
                return None;
            }
            let image = match raw.get("image") {
                None | Some(Value::Null) => None,
                Some(value) => {
                    let object = value.as_object()?;
                    if !has_exact_keys(object, &IMAGE_KEYS) {
                        return None;
                    }
                    let file = object.get("file")?.as_str()?;
                    if !valid_image_file(file) {
                        return None;
                    }
                    let width = object.get("width")?.as_u64()?;
                    let height = object.get("height")?.as_u64()?;
                    if width == 0
                        || height == 0
                        || width > u64::from(MAX_IMAGE_DIMENSION)
                        || height > u64::from(MAX_IMAGE_DIMENSION)
                    {
                        return None;
                    }
                    let thumbnail = object.get("thumbnail")?.as_str()?;
                    if !thumbnail.starts_with("data:image/")
                        || thumbnail.chars().count() > MAX_IMAGE_THUMBNAIL_CHARS
                    {
                        return None;
                    }
                    Some(ImageMeta {
                        file: file.to_string(),
                        width: width as u32,
                        height: height as u32,
                        thumbnail: thumbnail.to_string(),
                    })
                }
            };
            if role != Role::User && image.is_some() {
                return None;
            }
            if role == Role::User && message.contains_key("sources") {
                return None;
            }
            if role == Role::User && message.contains_key("tools") {
                return None;
            }
            let sources = match message.get("sources") {
                None => Vec::new(),
                Some(value) => {
                    let items = value.as_array()?;
                    if items.len() > MAX_SOURCES {
                        return None;
                    }
                    items
                        .iter()
                        .map(Source::from_value)
                        .collect::<Option<Vec<_>>>()?
                }
            };
            let tools = match message.get("tools") {
                None => Vec::new(),
                Some(value) => {
                    let items = value.as_array()?;
                    if items.len() > MAX_TOOL_TRACES {
                        return None;
                    }
                    items
                        .iter()
                        .map(ToolTrace::from_value)
                        .collect::<Option<Vec<_>>>()?
                }
            };
            messages.push(Message {
                role,
                content: content.to_string(),
                status,
                created_at: raw.get("created_at")?.as_u64()?,
                image,
                sources,
                tools,
            });
        }
        Some(Self {
            id: id.to_string(),
            title: title.to_string(),
            created_at,
            updated_at,
            messages,
            origin,
        })
    }

    pub(crate) fn decode(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        Self::from_value(&value)
    }
}

fn has_exact_keys(object: &serde_json::Map<String, Value>, expected: &[&str]) -> bool {
    object.len() == expected.len() && expected.iter().all(|key| object.contains_key(*key))
}

fn has_allowed_keys(
    object: &serde_json::Map<String, Value>,
    required: &[&str],
    optional: &[&str],
) -> bool {
    required.iter().all(|key| object.contains_key(*key))
        && object
            .keys()
            .all(|key| required.contains(&key.as_str()) || optional.contains(&key.as_str()))
}

pub(crate) fn valid_image_file(file: &str) -> bool {
    file.strip_suffix(".png").is_some_and(valid_id)
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub(crate) fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn title_from_text(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return "新会话".to_string();
    }
    collapsed.chars().take(TITLE_PREVIEW_CHARS).collect()
}

pub(crate) fn default_dir() -> PathBuf {
    let base = match std::env::var_os("LOCALAPPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("FloatLite"),
        _ => std::env::temp_dir().join("FloatLite"),
    };
    base.join("history")
}

#[derive(Debug, Clone)]
pub(crate) struct HistoryStore {
    dir: PathBuf,
}

impl HistoryStore {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub(crate) fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    pub(crate) fn create_session(&self, first_text: &str) -> Session {
        let created_at = now_millis();
        let title = title_from_text(first_text);
        let mut id;
        loop {
            let counter = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
            id = format!("{:x}{:x}{:x}", created_at, std::process::id(), counter);
            if invalid_id_fallback(&id) {
                id = format!("{:x}", created_at);
            }
            if !self.path_for(&id).exists() {
                break;
            }
        }
        Session {
            id,
            title,
            created_at,
            updated_at: created_at,
            messages: Vec::new(),
            origin: None,
        }
    }

    pub(crate) fn create_session_for_ask(&self, question: &str) -> Session {
        let mut session = self.create_session(question);
        session.title = format!("划词追问：{}", title_from_text(question));
        session.origin = Some(SessionOrigin::SelectionAsk);
        session
    }

    pub(crate) fn load(&self, id: &str) -> Option<Session> {
        if !valid_id(id) {
            return None;
        }
        let path = self.path_for(id);
        match fs::read_to_string(&path) {
            Ok(text) => match Session::decode(&text) {
                Some(mut session) => {
                    session.recover_interrupted();
                    Some(session)
                }
                None => {
                    log::warn!("history: 忽略无法解析的会话文件 {}", path.display());
                    None
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                log::warn!("history: 读取会话文件 {} 失败：{err}", path.display());
                None
            }
        }
    }

    pub(crate) fn save(&self, session: &Session) -> Result<(), String> {
        if !valid_id(&session.id) {
            return Err("无效的会话 ID".to_string());
        }
        fs::create_dir_all(&self.dir).map_err(|err| format!("创建历史目录失败：{err}"))?;
        let path = self.path_for(&session.id);
        let temp = self.dir.join(format!("{}.json.tmp", session.id));
        fs::write(&temp, session.encode()).map_err(|err| format!("写入历史失败：{err}"))?;
        fs::rename(&temp, &path).map_err(|err| format!("替换历史失败：{err}"))?;
        Ok(())
    }

    pub(crate) fn list(&self) -> Vec<SessionSummary> {
        let mut sessions = self
            .all_sessions()
            .into_iter()
            .map(|session| session.summary())
            .collect::<Vec<_>>();
        sort_summaries(&mut sessions);
        sessions
    }

    pub(crate) fn search(&self, query: &str) -> Vec<SessionSummary> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return self.list();
        }
        let mut sessions = self
            .all_sessions()
            .into_iter()
            .filter(|session| {
                session.title.to_lowercase().contains(&needle)
                    || session
                        .messages
                        .iter()
                        .any(|message| message.content.to_lowercase().contains(&needle))
            })
            .map(|session| session.summary())
            .collect::<Vec<_>>();
        sort_summaries(&mut sessions);
        sessions
    }

    fn all_sessions(&self) -> Vec<Session> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(err) => {
                log::warn!("history: 读取历史目录 {} 失败：{err}", self.dir.display());
                return Vec::new();
            }
        };
        let mut sessions = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if !valid_id(id) {
                continue;
            }
            if let Some(session) = self.load(id) {
                sessions.push(session);
            }
        }
        sessions
    }

    pub(crate) fn delete(&self, id: &str) -> Result<bool, String> {
        if !valid_id(id) {
            return Err("无效的会话 ID".to_string());
        }
        let removed_file = match fs::remove_file(self.path_for(id)) {
            Ok(()) => true,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
            Err(err) => return Err(format!("删除会话失败：{err}")),
        };
        let images = self.images_dir(id);
        let removed_images = match fs::remove_dir_all(&images) {
            Ok(()) => true,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
            Err(err) => return Err(format!("删除会话图片失败：{err}")),
        };
        Ok(removed_file || removed_images)
    }

    pub(crate) fn clear(&self) -> Result<usize, String> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(err) => return Err(format!("读取历史目录失败：{err}")),
        };
        let mut removed = 0;
        let mut first_error = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(format!("删除历史文件 {} 失败：{err}", path.display()));
                    }
                }
            }
        }
        if let Err(err) = fs::remove_dir_all(self.dir.join("images")) {
            if err.kind() != std::io::ErrorKind::NotFound && first_error.is_none() {
                first_error = Some(format!("删除历史图片目录失败：{err}"));
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(removed),
        }
    }

    pub(crate) fn images_dir(&self, session_id: &str) -> PathBuf {
        self.dir.join("images").join(session_id)
    }

    pub(crate) fn image_path(&self, session_id: &str, file: &str) -> Option<PathBuf> {
        if !valid_id(session_id) || !valid_image_file(file) {
            return None;
        }
        Some(self.images_dir(session_id).join(file))
    }

    pub(crate) fn save_image(
        &self,
        session_id: &str,
        file: &str,
        bytes: &[u8],
    ) -> Result<(), String> {
        let path = self
            .image_path(session_id, file)
            .ok_or_else(|| "无效的图片路径".to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("创建图片目录失败：{err}"))?;
        }
        fs::write(&path, bytes).map_err(|err| format!("保存图片失败：{err}"))?;
        Ok(())
    }

    pub(crate) fn load_image(&self, session_id: &str, file: &str) -> Option<Vec<u8>> {
        let path = self.image_path(session_id, file)?;
        match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(err) => {
                log::warn!("history: 读取图片 {} 失败：{err}", path.display());
                None
            }
        }
    }

    pub(crate) fn delete_image(&self, session_id: &str, file: &str) {
        let Some(path) = self.image_path(session_id, file) else {
            return;
        };
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => log::warn!("history: 删除图片 {} 失败：{err}", path.display()),
        }
        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

fn invalid_id_fallback(id: &str) -> bool {
    !valid_id(id)
}

fn sort_summaries(sessions: &mut [SessionSummary]) {
    sessions.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> HistoryStore {
        let dir = std::env::temp_dir().join(format!(
            "floatlite-ai-history-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        HistoryStore::new(dir)
    }

    #[test]
    fn session_round_trip_and_recovery() {
        let session = Session {
            id: "abc123".into(),
            title: "标题".into(),
            created_at: 10,
            updated_at: 20,
            messages: vec![
                Message {
                    role: Role::User,
                    content: "问".into(),
                    status: MessageStatus::Done,
                    created_at: 10,
                    image: None,
                    sources: Vec::new(),
                    tools: Vec::new(),
                },
                Message {
                    role: Role::Assistant,
                    content: "答".into(),
                    status: MessageStatus::Streaming,
                    created_at: 11,
                    image: None,
                    sources: Vec::new(),
                    tools: Vec::new(),
                },
            ],
            origin: None,
        };
        let text = session.encode();
        assert!(!text.contains("key"));
        let mut decoded = Session::decode(&text).unwrap();
        assert_eq!(decoded, session);
        assert!(decoded.recover_interrupted());
        assert_eq!(decoded.messages[1].status, MessageStatus::Interrupted);
        assert!(!decoded.recover_interrupted());
    }

    #[test]
    fn rejects_malformed_sessions() {
        let base =
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[]}"#;
        assert!(Session::decode(base).is_some());
        for text in [
            r#"{}"#,
            r#"{"version":2,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[]}"#,
            r#"{"version":1,"id":"../x","title":"t","created_at":1,"updated_at":2,"messages":[]}"#,
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[],"extra":1}"#,
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{"role":"user","content":"x","status":"streaming","created_at":1}]}"#,
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[],"origin":"other"}"#,
        ] {
            assert!(Session::decode(text).is_none(), "{text}");
        }
        let legacy = Session::decode(base).unwrap();
        assert_eq!(legacy.origin, None);
        let ask = Session::decode(
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[],"origin":"selection_ask"}"#,
        )
        .unwrap();
        assert_eq!(ask.origin, Some(SessionOrigin::SelectionAsk));
        assert_eq!(Session::decode(&ask.encode()).unwrap().origin, ask.origin);
    }

    #[test]
    fn ask_session_has_origin_and_prefixed_title() {
        let store = temp_store("ask");
        let session = store.create_session_for_ask("  这段  文字是什么意思  ");
        assert_eq!(session.title, "划词追问：这段 文字是什么意思");
        assert_eq!(session.origin, Some(SessionOrigin::SelectionAsk));
        assert_eq!(session.summary().origin, Some(SessionOrigin::SelectionAsk));
        assert!(session.messages.is_empty());
        let normal = store.create_session("普通问题");
        assert_eq!(normal.origin, None);
        assert_eq!(normal.title, "普通问题");
    }

    #[test]
    fn title_collapses_whitespace_and_truncates() {
        assert_eq!(title_from_text("  hello   world\n"), "hello world");
        assert_eq!(title_from_text(&"字".repeat(25)), "字".repeat(20));
        assert_eq!(title_from_text("   "), "新会话");
    }

    #[test]
    fn store_lists_searches_deletes_and_clears() {
        let store = temp_store("ops");
        let mut a = store.create_session("第一个问题");
        a.messages.push(Message {
            role: Role::User,
            content: "第一个问题".into(),
            status: MessageStatus::Done,
            created_at: 1,
            image: None,
            sources: Vec::new(),
            tools: Vec::new(),
        });
        a.updated_at = 100;
        store.save(&a).unwrap();
        let mut b = store.create_session("second question about rust");
        b.messages.push(Message {
            role: Role::Assistant,
            content: "answer contains 关键字".into(),
            status: MessageStatus::Done,
            created_at: 2,
            image: None,
            sources: Vec::new(),
            tools: Vec::new(),
        });
        b.updated_at = 200;
        store.save(&b).unwrap();

        let listed = store.list();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, b.id);
        assert_eq!(store.search("question").len(), 1);
        assert_eq!(store.search("关键字")[0].id, b.id);
        assert_eq!(store.search("不存在").len(), 0);
        assert_eq!(store.search("").len(), 2);

        assert!(store.delete(&a.id).unwrap());
        assert!(!store.delete(&a.id).unwrap());
        assert_eq!(store.clear().unwrap(), 1);
        assert!(store.list().is_empty());
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn corrupt_files_are_skipped() {
        let store = temp_store("corrupt");
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(store.dir().join("bad.json"), "not json").unwrap();
        fs::write(store.dir().join("bad2.json"), "{}").unwrap();
        let good = store.create_session("ok");
        store.save(&good).unwrap();
        assert_eq!(store.list().len(), 1);
        assert_eq!(store.list()[0].id, good.id);
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn assistant_sources_round_trip_and_are_optional() {
        let legacy = Session::decode(
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{"role":"assistant","content":"答","status":"done","created_at":3}]}"#,
        )
        .unwrap();
        assert!(legacy.messages[0].sources.is_empty());
        assert!(legacy.messages[0].tools.is_empty());
        assert!(!legacy.encode().contains("sources"));
        assert!(!legacy.encode().contains("tools"));

        let source = Source {
            title: "标题".into(),
            url: "https://example.com/a".into(),
            snippet: "摘要".into(),
        };
        let session = Session {
            id: "abc".into(),
            title: "标题".into(),
            created_at: 10,
            updated_at: 20,
            messages: vec![Message {
                role: Role::Assistant,
                content: "答 [1]".into(),
                status: MessageStatus::Done,
                created_at: 11,
                image: None,
                sources: vec![source.clone()],
                tools: Vec::new(),
            }],
            origin: None,
        };
        let text = session.encode();
        assert!(text.contains("sources"));
        let decoded = Session::decode(&text).unwrap();
        assert_eq!(decoded, session);
        assert_eq!(decoded.messages[0].sources[0], source);
        // Source 的 Debug 不泄漏标题/摘要/URL 正文。
        let debug = format!("{source:?}");
        assert!(!debug.contains("标题"));
        assert!(!debug.contains("example.com"));
    }

    #[test]
    fn assistant_tools_round_trip_and_are_strictly_validated() {
        let legacy = Session::decode(
            r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{"role":"assistant","content":"答","status":"done","created_at":3}]}"#,
        )
        .unwrap();
        assert!(legacy.messages[0].tools.is_empty());

        let trace = ToolTrace::new("calculate", ToolTraceStatus::Ok, "1+2", "1+2 = 3\n第二行");
        assert!(trace.is_valid());
        let session = Session {
            id: "abc".into(),
            title: "标题".into(),
            created_at: 10,
            updated_at: 20,
            messages: vec![Message {
                role: Role::Assistant,
                content: "答".into(),
                status: MessageStatus::Done,
                created_at: 11,
                image: None,
                sources: Vec::new(),
                tools: vec![trace.clone()],
            }],
            origin: None,
        };
        let encoded = session.encode();
        assert!(encoded.contains("\"tools\""));
        assert_eq!(Session::decode(&encoded).unwrap(), session);
        let debug = format!("{trace:?}");
        assert!(!debug.contains("1+2"));
        assert!(!debug.contains("第二行"));

        let message = |extra: &str| {
            format!(
                r#"{{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{{"role":"assistant","content":"x","status":"done","created_at":3{extra}}}]}}"#
            )
        };
        let valid = r#"{"name":"calculate","status":"ok","input":"1+2","output":"3"}"#;
        assert!(Session::decode(&message(&format!(",\"tools\":[{valid}]"))).is_some());
        assert!(Session::decode(&message(
            r#","tools":[{"name":"calculate","status":"ok","input":"1+2","output":"a\u000bb"}]"#
        ))
        .is_none());
        let user = r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{"role":"user","content":"x","status":"done","created_at":3,"tools":[{"name":"calculate","status":"ok","input":"1","output":"1"}]}]}"#;
        assert!(Session::decode(user).is_none());
        let many = (0..MAX_TOOL_TRACES + 1)
            .map(|i| {
                format!(r#"{{"name":"calculate","status":"ok","input":"1+{i}","output":"{i}"}}"#)
            })
            .collect::<Vec<_>>()
            .join(",");
        let long_output = "字".repeat(MAX_TOOL_OUTPUT_CHARS + 1);
        let long_input = "字".repeat(MAX_TOOL_INPUT_CHARS + 1);
        let bad_extras = vec![
            format!(r#","tools":[{many}]"#),
            r#","tools":[{"name":"calculate","status":"running","input":"1","output":"1"}]"#
                .to_string(),
            r#","tools":[{"name":"calculate","status":"ok","input":"1","output":"1","extra":1}]"#
                .to_string(),
            r#","tools":[{"name":"calculate","status":"ok","input":"1"}]"#.to_string(),
            r#","tools":[{"name":"","status":"ok","input":"1","output":"1"}]"#.to_string(),
            r#","tools":[{"name":"web_search","status":"ok","input":"q","output":"o"}]"#
                .to_string(),
            r#","tools":[{"name":"calculate","status":"ok","input":7,"output":"1"}]"#.to_string(),
            r#","tools":{}}"#.to_string(),
            format!(
                r#","tools":[{{"name":"calculate","status":"ok","input":"1","output":"{long_output}"}}]"#
            ),
            format!(
                r#","tools":[{{"name":"calculate","status":"ok","input":"{long_input}","output":"1"}}]"#
            ),
        ];
        for extra in bad_extras {
            assert!(Session::decode(&message(&extra)).is_none(), "{extra}");
        }
        let sanitized = ToolTrace::new("calculate", ToolTraceStatus::Error, "a\u{7}b", "x\r\ny");
        assert!(sanitized.is_valid());
        assert!(sanitized.input.contains('a') && sanitized.input.contains('b'));
        assert!(sanitized.output.contains('\n'));
        assert!(!sanitized.output.contains('\r'));
    }

    #[test]
    fn rejects_invalid_sources() {
        let message = |extra: &str| {
            format!(
                r#"{{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{{"role":"assistant","content":"x","status":"done","created_at":3{extra}}}]}}"#
            )
        };
        let user = r#"{"version":1,"id":"abc","title":"t","created_at":1,"updated_at":2,"messages":[{"role":"user","content":"x","status":"done","created_at":3,"sources":[{"title":"t","url":"https://example.com","snippet":"s"}]}]}"#;
        assert!(Session::decode(user).is_none());
        let valid = r#"{"title":"标题","url":"https://example.com/a","snippet":"摘要"}"#;
        assert!(Session::decode(&message(&format!(",\"sources\":[{valid}]"))).is_some());
        let many = (0..9)
            .map(|i| format!(r#"{{"title":"t{i}","url":"https://example.com/{i}","snippet":"s"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let title_long = "字".repeat(MAX_SOURCE_TITLE_CHARS + 1);
        let snippet_long = "字".repeat(MAX_SOURCE_SNIPPET_CHARS + 1);
        let url_long = format!("https://example.com/{}", "a".repeat(MAX_SOURCE_URL_CHARS));
        let bad_extras = vec![
            format!(r#","sources":[{many}]"#),
            r#","sources":[{"title":"","url":"https://example.com","snippet":"s"}]"#.to_string(),
            r#","sources":[{"title":"t","url":"javascript:alert(1)","snippet":"s"}]"#.to_string(),
            r#","sources":[{"title":"t","url":"http://","snippet":"s"}]"#.to_string(),
            r#","sources":[{"title":"t","url":"https://example.com","snippet":"s","extra":1}]"#
                .to_string(),
            r#","sources":[{"title":"t","url":"https://example.com"}]"#.to_string(),
            r#","sources":{}}"#.to_string(),
            format!(
                r#","sources":[{{"title":"{title_long}","url":"https://example.com","snippet":"s"}}]"#
            ),
            format!(
                r#","sources":[{{"title":"t","url":"https://example.com","snippet":"{snippet_long}"}}]"#
            ),
            format!(r#","sources":[{{"title":"t","url":"{url_long}","snippet":"s"}}]"#),
        ];
        for extra in bad_extras {
            assert!(Session::decode(&message(&extra)).is_none(), "{extra}");
        }
    }
}
