//! AI 配置读写与字段校验（本地 `config.json`，不含密钥；密钥在 `credentials.rs`）。
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const VERSION: u64 = 1;
const MAX_URL_CHARS: usize = 2048;
pub(crate) const MAX_MODEL_CHARS: usize = 200;
pub(crate) const MIN_CONTEXT_LIMIT: u32 = 1024;
pub(crate) const MAX_CONTEXT_LIMIT: u32 = 2_000_000;
const REQUIRED_KEYS: [&str; 3] = ["version", "base_url", "model"];
const OPTIONAL_KEYS: [&str; 2] = ["context_limit", "web_search"];

/// 用户配置；只包含接口地址、模型名、可选上下文上限与联网搜索开关，永不包含密钥。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AiConfig {
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) context_limit: Option<u32>,
    /// 联网搜索开关（默认关闭；仅记住上次选择，真正检索只在用户开启时发生）。
    pub(crate) web_search: bool,
}

impl AiConfig {
    pub(crate) fn chat_url(&self) -> Result<HttpUrl, String> {
        let mut url = parse_http_url(&self.base_url)?;
        if !url.path.ends_with("/chat/completions") {
            url.path = if url.path == "/" {
                "/chat/completions".to_string()
            } else {
                format!("{}/chat/completions", url.path)
            };
        }
        Ok(url)
    }

    pub(crate) fn models_url(&self) -> Result<HttpUrl, String> {
        models_url_for_base(&self.base_url)
    }
}

/// 校验并规范化接口地址（不要求模型名），供获取模型列表等操作使用。
pub(crate) fn validate_base_url(base_url: &str) -> Result<String, String> {
    let trimmed_url = base_url.trim();
    if trimmed_url.is_empty() {
        return Err("请填写接口地址".to_string());
    }
    if trimmed_url.chars().count() > MAX_URL_CHARS {
        return Err("接口地址过长".to_string());
    }
    if trimmed_url.chars().any(|c| !c.is_ascii_graphic()) {
        return Err("接口地址包含不支持的字符".to_string());
    }
    if trimmed_url.contains('?') || trimmed_url.contains('#') {
        return Err("接口地址不能包含查询参数或片段".to_string());
    }
    parse_http_url(trimmed_url)?;
    let normalized = trimmed_url.trim_end_matches('/').to_string();
    if normalized.is_empty() || normalized.ends_with("://") {
        return Err("接口地址格式不正确".to_string());
    }
    Ok(normalized)
}

/// 由原始接口地址推导模型列表地址。
pub(crate) fn models_url_for_base(base_url: &str) -> Result<HttpUrl, String> {
    let normalized = validate_base_url(base_url)?;
    let mut url = parse_http_url(&normalized)?;
    if let Some(prefix) = url.path.strip_suffix("/chat/completions") {
        url.path = format!("{prefix}/models");
    } else if url.path == "/" {
        url.path = "/models".to_string();
    } else {
        url.path = format!("{}/models", url.path);
    }
    Ok(url)
}

/// 校验并规范化后的接口地址。主机名小写；IPv6 字面量保留方括号。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpUrl {
    pub(crate) secure: bool,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) path: String,
}

pub(crate) fn validate_context_limit(value: Option<u32>) -> Result<Option<u32>, String> {
    match value {
        None => Ok(None),
        Some(limit) if (MIN_CONTEXT_LIMIT..=MAX_CONTEXT_LIMIT).contains(&limit) => Ok(Some(limit)),
        Some(_) => Err(format!(
            "上下文上限需在 {MIN_CONTEXT_LIMIT} 到 {MAX_CONTEXT_LIMIT} 之间"
        )),
    }
}

pub(crate) fn validate_config(base_url: &str, model: &str) -> Result<AiConfig, String> {
    validate_config_with_limit(base_url, model, None)
}

pub(crate) fn validate_config_with_limit(
    base_url: &str,
    model: &str,
    context_limit: Option<u32>,
) -> Result<AiConfig, String> {
    validate_config_full(base_url, model, context_limit, false)
}

/// 完整校验：含联网搜索开关（`ConfigSave` 不传该字段，保持原值由调用方处理）。
pub(crate) fn validate_config_full(
    base_url: &str,
    model: &str,
    context_limit: Option<u32>,
    web_search: bool,
) -> Result<AiConfig, String> {
    let normalized = validate_base_url(base_url)?;

    let trimmed_model = model.trim();
    if trimmed_model.is_empty() {
        return Err("请填写模型名称".to_string());
    }
    if trimmed_model.chars().count() > MAX_MODEL_CHARS {
        return Err("模型名称过长".to_string());
    }
    if trimmed_model.chars().any(|c| c.is_control()) {
        return Err("模型名称包含控制字符".to_string());
    }
    let context_limit = validate_context_limit(context_limit)?;
    Ok(AiConfig {
        base_url: normalized,
        model: trimmed_model.to_string(),
        context_limit,
        web_search,
    })
}

pub(crate) fn parse_http_url(input: &str) -> Result<HttpUrl, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("请填写接口地址".to_string());
    }
    if text.chars().count() > MAX_URL_CHARS {
        return Err("接口地址过长".to_string());
    }
    if text.chars().any(|c| !c.is_ascii_graphic()) {
        return Err("接口地址包含不支持的字符".to_string());
    }
    let Some((scheme, remainder)) = text.split_once("://") else {
        return Err("接口地址需以 http:// 或 https:// 开头".to_string());
    };
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "http" => false,
        "https" => true,
        _ => return Err("只支持 http:// 或 https:// 接口地址".to_string()),
    };
    if remainder.is_empty() {
        return Err("接口地址缺少主机名".to_string());
    }

    let (authority, tail) = match remainder.split_once('/') {
        Some((authority, tail)) => (authority, tail),
        None => (remainder, ""),
    };
    if authority.is_empty() {
        return Err("接口地址缺少主机名".to_string());
    }
    let (host, port) = parse_authority(authority, secure)?;
    let mut path = format!("/{tail}");
    if path == "/" {
        path = "/".to_string();
    }
    Ok(HttpUrl {
        secure,
        host,
        port,
        path,
    })
}

fn parse_authority(authority: &str, secure: bool) -> Result<(String, u16), String> {
    let default_port = if secure { 443 } else { 80 };
    if authority.contains('@') {
        return Err("接口地址不能包含用户名或密码".to_string());
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let Some(end) = rest.find(']') else {
            return Err("接口地址的 IPv6 主机格式不正确".to_string());
        };
        let inside = &rest[..end];
        if inside.is_empty()
            || !inside
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
        {
            return Err("接口地址的主机名格式不正确".to_string());
        }
        let after = &rest[end + 1..];
        let port = parse_port_suffix(after, default_port)?;
        return Ok((format!("[{}]", inside.to_ascii_lowercase()), port));
    }
    let (host, port_text) = match authority.rsplit_once(':') {
        Some((host, port)) => {
            if host.contains(':') {
                return Err("接口地址的主机名格式不正确".to_string());
            }
            (host, Some(port))
        }
        None => (authority, None),
    };
    if host.is_empty() {
        return Err("接口地址缺少主机名".to_string());
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_')
    {
        return Err("接口地址的主机名格式不正确".to_string());
    }
    let port = match port_text {
        Some(text) => parse_port(text)?,
        None => default_port,
    };
    Ok((host.to_ascii_lowercase(), port))
}

fn parse_port_suffix(suffix: &str, default_port: u16) -> Result<u16, String> {
    if suffix.is_empty() {
        return Ok(default_port);
    }
    let Some(port) = suffix.strip_prefix(':') else {
        return Err("接口地址的主机格式不正确".to_string());
    };
    parse_port(port)
}

fn parse_port(text: &str) -> Result<u16, String> {
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
        return Err("接口地址的端口格式不正确".to_string());
    }
    let port: u32 = text
        .parse()
        .map_err(|_| "接口地址的端口格式不正确".to_string())?;
    if port == 0 || port > u16::MAX as u32 {
        return Err("接口地址的端口超出范围".to_string());
    }
    Ok(port as u16)
}

pub(crate) fn default_path() -> PathBuf {
    let base = match std::env::var_os("LOCALAPPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("FloatLite"),
        _ => std::env::temp_dir().join("FloatLite"),
    };
    base.join("config.json")
}

pub(crate) fn encode(config: &AiConfig) -> String {
    let mut value = json!({
        "version": VERSION,
        "base_url": config.base_url,
        "model": config.model,
    });
    if let Some(limit) = config.context_limit {
        value["context_limit"] = json!(limit);
    }
    // 默认关闭不写字段，保持旧配置与新配置同一形状。
    if config.web_search {
        value["web_search"] = json!(true);
    }
    value.to_string()
}

pub(crate) fn decode(text: &str) -> Option<AiConfig> {
    let value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    if REQUIRED_KEYS.iter().any(|key| !object.contains_key(*key)) {
        return None;
    }
    if object
        .keys()
        .any(|key| !REQUIRED_KEYS.contains(&key.as_str()) && !OPTIONAL_KEYS.contains(&key.as_str()))
    {
        return None;
    }
    if value.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let base_url = value.get("base_url")?.as_str()?;
    let model = value.get("model")?.as_str()?;
    let context_limit = match value.get("context_limit") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let n = raw.as_u64()?;
            if n > u32::MAX as u64 {
                return None;
            }
            Some(n as u32)
        }
    };
    // 缺字段或 null 按关闭兼容旧配置；非布尔值视为损坏。
    let web_search = match value.get("web_search") {
        None | Some(Value::Null) => false,
        Some(raw) => raw.as_bool()?,
    };
    validate_config_full(base_url, model, context_limit, web_search).ok()
}

pub(crate) fn load(path: &Path) -> Option<AiConfig> {
    match fs::read_to_string(path) {
        Ok(text) => match decode(&text) {
            Some(config) => Some(config),
            None => {
                log::warn!("ai: 忽略无法解析的配置文件 {}", path.display());
                None
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            log::warn!("ai: 读取配置文件 {} 失败：{err}", path.display());
            None
        }
    }
}

pub(crate) fn save(path: &Path, config: &AiConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建配置目录 {} 失败：{err}", parent.display()))?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, encode(config))
        .map_err(|err| format!("写入配置临时文件 {} 失败：{err}", temp.display()))?;
    fs::rename(&temp, path)
        .map_err(|err| format!("替换配置文件 {} 失败：{err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(url: &str, model: &str) -> AiConfig {
        validate_config(url, model).unwrap()
    }

    #[test]
    fn derives_chat_and_models_urls_from_base() {
        let c = config("https://api.example.com/v1/", "gpt-4.1-mini");
        assert_eq!(c.base_url, "https://api.example.com/v1");
        let chat = c.chat_url().unwrap();
        assert_eq!(chat.host, "api.example.com");
        assert_eq!(chat.port, 443);
        assert_eq!(chat.path, "/v1/chat/completions");
        assert!(chat.secure);
        let models = c.models_url().unwrap();
        assert_eq!(models.path, "/v1/models");
    }

    #[test]
    fn accepts_full_chat_endpoint_and_derives_models() {
        let c = config("https://api.example.com/v1/chat/completions", "m");
        assert_eq!(c.chat_url().unwrap().path, "/v1/chat/completions");
        assert_eq!(c.models_url().unwrap().path, "/v1/models");
        let c = config("http://127.0.0.1:8080/chat/completions", "m");
        let chat = c.chat_url().unwrap();
        assert!(!chat.secure);
        assert_eq!(chat.port, 8080);
        assert_eq!(chat.path, "/chat/completions");
        assert_eq!(c.models_url().unwrap().path, "/models");
    }

    #[test]
    fn handles_root_and_ipv6_hosts() {
        let c = config("http://[::1]:11434", "m");
        assert_eq!(c.chat_url().unwrap().path, "/chat/completions");
        assert_eq!(c.models_url().unwrap().path, "/models");
        let url = c.chat_url().unwrap();
        assert_eq!(url.host, "[::1]");
        assert_eq!(url.port, 11434);
    }

    #[test]
    fn rejects_unsafe_or_malformed_urls() {
        for url in [
            "",
            "api.example.com/v1",
            "ftp://api.example.com/v1",
            "https://user:pass@api.example.com/v1",
            "https://api.example.com/v1?x=1",
            "https://api.example.com/v1#frag",
            "https://",
            "https://api.example.com:0/v1",
            "https://api.example.com:70000/v1",
            "https://api.example.com/v 1",
            "https://api.example.com/v1\nx",
            "https://例子.example/v1",
        ] {
            assert!(validate_config(url, "m").is_err(), "{url:?}");
        }
    }

    #[test]
    fn validates_model_name() {
        assert!(validate_config("https://api.example.com", "").is_err());
        assert!(validate_config("https://api.example.com", "m\nx").is_err());
        assert!(validate_config("https://api.example.com", &"x".repeat(201)).is_err());
        assert_eq!(config("https://api.example.com", " m ").model, "m");
    }

    #[test]
    fn round_trips_and_saves_config_without_key_field() {
        let c = config("https://api.example.com/v1", "m");
        assert_eq!(decode(&encode(&c)), Some(c.clone()));
        let text = encode(&c);
        assert!(!text.contains("key"));
        let dir = std::env::temp_dir().join(format!("floatlite-ai-config-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        save(&path, &c).unwrap();
        assert_eq!(load(&path), Some(c));
        assert!(!path.with_extension("json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn round_trips_context_limit_and_keeps_legacy_compatible() {
        let legacy = r#"{"version":1,"base_url":"https://api.example.com/v1","model":"m"}"#;
        let decoded = decode(legacy).unwrap();
        assert_eq!(decoded.context_limit, None);
        assert!(!encode(&decoded).contains("context_limit"));

        let with_limit =
            validate_config_with_limit("https://api.example.com/v1", "m", Some(128_000)).unwrap();
        assert_eq!(decode(&encode(&with_limit)), Some(with_limit.clone()));
        assert!(encode(&with_limit).contains("128000"));

        let null_limit = r#"{"version":1,"base_url":"https://api.example.com/v1","model":"m","context_limit":null}"#;
        assert_eq!(decode(null_limit).unwrap().context_limit, None);

        assert!(validate_config_with_limit("https://a", "m", Some(100)).is_err());
        assert!(validate_config_with_limit("https://a", "m", Some(9_000_000)).is_err());
    }

    #[test]
    fn round_trips_web_search_and_keeps_legacy_compatible() {
        // 旧配置缺字段按关闭兼容，且写回时不产生新字段。
        let legacy = r#"{"version":1,"base_url":"https://api.example.com/v1","model":"m"}"#;
        let decoded = decode(legacy).unwrap();
        assert!(!decoded.web_search);
        assert!(!encode(&decoded).contains("web_search"));

        let enabled = validate_config_full("https://api.example.com/v1", "m", None, true).unwrap();
        assert!(enabled.web_search);
        assert!(encode(&enabled).contains("\"web_search\":true"));
        assert_eq!(decode(&encode(&enabled)), Some(enabled));

        // null 与关闭都按关闭处理。
        let null = r#"{"version":1,"base_url":"https://a","model":"m","web_search":null}"#;
        assert!(!decode(null).unwrap().web_search);
        let off = r#"{"version":1,"base_url":"https://a","model":"m","web_search":false}"#;
        assert!(!decode(off).unwrap().web_search);

        // 非布尔值视为损坏配置。
        let bad = r#"{"version":1,"base_url":"https://a","model":"m","web_search":"yes"}"#;
        assert_eq!(decode(bad), None);
    }

    #[test]
    fn rejects_bad_config_json() {
        for text in [
            "",
            "not json",
            r#"{"version":2,"base_url":"https://a","model":"m"}"#,
            r#"{"version":1,"base_url":"https://a","model":"m","key":"x"}"#,
            r#"{"version":1,"base_url":"ftp://a","model":"m"}"#,
            r#"{"version":1,"base_url":"https://a","model":"m","context_limit":512}"#,
            r#"{"version":1,"base_url":"https://a","model":"m","context_limit":"32k"}"#,
        ] {
            assert_eq!(decode(text), None, "{text}");
        }
    }
}
