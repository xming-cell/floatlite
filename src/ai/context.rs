//! 上下文 token 粗估、服务端 usage 元数据与超长错误识别（纯逻辑，零 IO）。
use serde_json::{json, Value};

/// 某会话最近一次服务端返回的 `usage.prompt_tokens` 快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContextUsage {
    pub(crate) prompt_tokens: u32,
    /// 发出该次请求时的消息数（不含正在流式生成的空 assistant）。
    pub(crate) request_message_count: usize,
}

impl ContextUsage {
    pub(crate) fn to_value(&self) -> Value {
        json!({
            "prompt_tokens": self.prompt_tokens,
            "request_message_count": self.request_message_count,
        })
    }

    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if object.len() != 2
            || !object.contains_key("prompt_tokens")
            || !object.contains_key("request_message_count")
        {
            return None;
        }
        let prompt_tokens = value.get("prompt_tokens")?.as_u64()?;
        let request_message_count = value.get("request_message_count")?.as_u64()?;
        if prompt_tokens > 10_000_000 || request_message_count > 100_000 {
            return None;
        }
        Some(Self {
            prompt_tokens: prompt_tokens as u32,
            request_message_count: request_message_count as usize,
        })
    }
}

/// 粗估单段文本的 token 数：非 ASCII（含中文）按 1 字符 ≈ 1 token，ASCII 每 4 字符 ≈ 1 token。
/// 运行时粗估目前在前端 `frontend/src/lib/context.ts` 计算；此处保留同口径公式，
/// 供联网检索注入块回传 token 数与单测对照。
pub(crate) fn estimate_text_tokens(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let mut non_ascii: u32 = 0;
    let mut ascii: u32 = 0;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii = ascii.saturating_add(1);
        } else {
            non_ascii = non_ascii.saturating_add(1);
        }
    }
    non_ascii.saturating_add(ascii.div_ceil(4))
}

/// 判断服务端报错是否表示「上下文超长 / token 超限」。
pub(crate) fn is_context_length_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "context_length_exceeded",
        "maximum context length",
        "context length",
        "context window",
        "too many tokens",
        "prompt is too long",
        "input is too long",
        "exceeds the maximum",
        "token limit",
        "max_tokens",
        "reduce the length",
        "request too large",
        "上下文超长",
        "超出上下文",
        "超过上下文",
        "上下文长度",
        "超过最大",
        "输入过长",
    ];
    PATTERNS.iter().any(|pattern| lower.contains(pattern))
}

/// 判断 HTTP 400 是否由不兼容 `stream_options` / `include_usage` 引起。
pub(crate) fn is_include_usage_rejected(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    text.contains("stream_options") || text.contains("include_usage")
}

/// 从 OpenAI 兼容 SSE chunk 的 JSON 对象中提取 `usage.prompt_tokens`。
pub(crate) fn extract_prompt_tokens(value: &Value) -> Option<u32> {
    let raw = value.get("usage")?.get("prompt_tokens")?.as_u64()?;
    if raw == 0 || raw > 10_000_000 {
        return None;
    }
    Some(raw as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_tokens_for_ascii_cjk_and_mixed() {
        assert_eq!(estimate_text_tokens(""), 0);
        assert_eq!(estimate_text_tokens("abcd"), 1);
        assert_eq!(estimate_text_tokens("abcde"), 2);
        assert_eq!(estimate_text_tokens("你好世界"), 4);
        assert_eq!(estimate_text_tokens("你好world"), 2 + 2);
    }

    #[test]
    fn detects_context_length_errors() {
        for msg in [
            "This model's maximum context length is 8192 tokens.",
            "code: context_length_exceeded",
            "Prompt is too long: 140000 tokens",
            "请求超出上下文长度限制",
            "输入过长，请缩短内容",
        ] {
            assert!(is_context_length_error(msg), "{msg}");
        }
        for msg in ["invalid api key", "model not found", "internal error"] {
            assert!(!is_context_length_error(msg), "{msg}");
        }
    }

    #[test]
    fn detects_include_usage_rejection() {
        assert!(is_include_usage_rejected(
            br#"{"error":{"message":"Unknown parameter: 'stream_options'."}}"#
        ));
        assert!(is_include_usage_rejected(
            br#"{"error":{"message":"include_usage is not supported"}}"#
        ));
        assert!(!is_include_usage_rejected(
            br#"{"error":{"message":"bad model"}}"#
        ));
    }

    #[test]
    fn extracts_prompt_tokens_from_usage_chunk() {
        let value = json!({
            "choices": [],
            "usage": { "prompt_tokens": 1234, "completion_tokens": 56, "total_tokens": 1290 }
        });
        assert_eq!(extract_prompt_tokens(&value), Some(1234));
        assert_eq!(extract_prompt_tokens(&json!({ "choices": [] })), None);
        assert_eq!(
            extract_prompt_tokens(&json!({ "usage": { "prompt_tokens": 0 } })),
            None
        );
    }

    #[test]
    fn usage_round_trips_and_rejects_malformed() {
        let usage = ContextUsage {
            prompt_tokens: 512,
            request_message_count: 3,
        };
        assert_eq!(ContextUsage::from_value(&usage.to_value()), Some(usage));
        assert_eq!(ContextUsage::from_value(&json!({})), None);
        assert_eq!(
            ContextUsage::from_value(
                &json!({ "prompt_tokens": 1, "request_message_count": 1, "extra": 1 })
            ),
            None
        );
    }
}
