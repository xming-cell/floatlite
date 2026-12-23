//! 面板 IPC 校验：命令白名单、缩放边、`AiRequest` 入参校验（前端数据一律不可信）。
use crate::ai::history::valid_id;
use crate::ai::protocol::{decode_request, valid_attachment_id, AiRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeEdge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    Close,
    Ping,
    Drag,
    /// 页面已挂载并注册好显示回调；若面板可见，Rust 立即补发显示通知。
    PageReady,
    Resize(ResizeEdge),
    /// AI 请求：严格解析后转给壳进程的 AI 引擎。
    Ai(AiRequest),
    /// 打开全屏选区截图。
    Capture,
    /// 直接截取全屏作为待发图片。
    ShareScreen,
    /// 选择本地图片文件作为待发图片。
    Upload,
    /// 把会话里的某条图片消息另存为用户选择的文件。
    SaveImage {
        session_id: String,
        index: usize,
    },
    /// 用系统浏览器打开引用链接；只放行 `http` / `https`。
    OpenUrl {
        url: String,
    },
    /// 打开图片预览：历史消息原图或待发送附件。
    ImagePreview {
        source: PreviewSource,
    },
    /// 关闭预览并清掉子进程里的原图缓存。
    CloseImagePreview,
    /// 把当前预览的原图复制到剪贴板。
    CopyPreviewImage,
    /// 把当前预览的原图另存为本地 PNG。
    SavePreviewImage,
}

/// 图片预览来源；面板只能按会话+消息下标或当前待发附件 id 请求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreviewSource {
    Message { session_id: String, index: usize },
    Pending { attachment_id: String },
}

/// 校验待打开的链接：只允许 `http` / `https`，拒绝控制字符、空白与超长地址。
pub(crate) fn validate_open_url(url: &str) -> Option<String> {
    const MAX_URL_CHARS: usize = 2048;
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_URL_CHARS {
        return None;
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return None;
    }
    // 必须有主机名，避免 `https://` 这种空地址。
    let rest = trimmed.split_once("://")?.1;
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    Some(trimmed.to_string())
}

/// 解析 IPC 载荷并映射到白名单命令；未知、非法或非字符串 cmd 一律忽略。
pub(crate) fn parse_command(body: &str) -> Option<Command> {
    let payload: serde_json::Value = serde_json::from_str(body).ok()?;
    match payload.get("cmd")?.as_str()? {
        "close" => Some(Command::Close),
        "ping" => Some(Command::Ping),
        "drag" => Some(Command::Drag),
        "ready" => Some(Command::PageReady),
        "ai" => Some(Command::Ai(decode_request(payload.get("request")?)?)),
        "capture" => Some(Command::Capture),
        "share_screen" => Some(Command::ShareScreen),
        "upload" => Some(Command::Upload),
        "save_image" => {
            let session_id = payload.get("session_id")?.as_str()?;
            if !valid_id(session_id) {
                return None;
            }
            let index = payload.get("index")?.as_u64()?;
            if index > 100_000 {
                return None;
            }
            Some(Command::SaveImage {
                session_id: session_id.to_string(),
                index: index as usize,
            })
        }
        "resize" => {
            let edge = match payload.get("edge")?.as_str()? {
                "n" => ResizeEdge::North,
                "s" => ResizeEdge::South,
                "e" => ResizeEdge::East,
                "w" => ResizeEdge::West,
                "ne" => ResizeEdge::NorthEast,
                "nw" => ResizeEdge::NorthWest,
                "se" => ResizeEdge::SouthEast,
                "sw" => ResizeEdge::SouthWest,
                _ => return None,
            };
            Some(Command::Resize(edge))
        }
        "open_url" => {
            let url = payload.get("url")?.as_str()?;
            Some(Command::OpenUrl {
                url: validate_open_url(url)?,
            })
        }
        "image_preview" => {
            let object = payload.as_object()?;
            let source = object.get("source")?.as_str()?;
            let expected: &[&str] = match source {
                "message" => &["cmd", "source", "session_id", "index"],
                "pending" => &["cmd", "source", "attachment_id"],
                _ => return None,
            };
            if object.len() != expected.len()
                || object.keys().any(|key| !expected.contains(&key.as_str()))
            {
                return None;
            }
            match source {
                "message" => {
                    let session_id = object.get("session_id")?.as_str()?;
                    if !valid_id(session_id) {
                        return None;
                    }
                    let index = object.get("index")?.as_u64()?;
                    if index > 100_000 {
                        return None;
                    }
                    Some(Command::ImagePreview {
                        source: PreviewSource::Message {
                            session_id: session_id.to_string(),
                            index: index as usize,
                        },
                    })
                }
                "pending" => {
                    let attachment_id = object.get("attachment_id")?.as_str()?;
                    if !valid_attachment_id(attachment_id) {
                        return None;
                    }
                    Some(Command::ImagePreview {
                        source: PreviewSource::Pending {
                            attachment_id: attachment_id.to_string(),
                        },
                    })
                }
                _ => None,
            }
        }
        "close_image_preview" => Some(Command::CloseImagePreview),
        "copy_preview_image" => Some(Command::CopyPreviewImage),
        "save_preview_image" => Some(Command::SavePreviewImage),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whitelisted_commands() {
        assert_eq!(parse_command(r#"{"cmd":"close"}"#), Some(Command::Close));
        assert_eq!(parse_command(r#"{"cmd":"ping"}"#), Some(Command::Ping));
        assert_eq!(parse_command(r#"{"cmd":"drag"}"#), Some(Command::Drag));
        assert_eq!(
            parse_command(r#"{"cmd":"capture"}"#),
            Some(Command::Capture)
        );
        assert_eq!(
            parse_command(r#"{"cmd":"share_screen"}"#),
            Some(Command::ShareScreen)
        );
        assert_eq!(parse_command(r#"{"cmd":"upload"}"#), Some(Command::Upload));
        assert_eq!(
            parse_command(r#"{"cmd":"save_image","session_id":"s1","index":2}"#),
            Some(Command::SaveImage {
                session_id: "s1".into(),
                index: 2
            })
        );
    }

    #[test]
    fn ignores_unknown_or_malformed_payloads() {
        for body in [
            r#"{"cmd":"quit"}"#,
            r#"{"cmd":1}"#,
            r#"{"other":"ping"}"#,
            r#"[{"cmd":"ping"}]"#,
            "not json",
            "",
        ] {
            assert_eq!(parse_command(body), None, "{body}");
        }
    }

    #[test]
    fn ignores_extra_fields() {
        assert_eq!(
            parse_command(r#"{"cmd":"ping","id":7}"#),
            Some(Command::Ping)
        );
    }

    #[test]
    fn parses_page_ready_and_resize_edges() {
        assert_eq!(
            parse_command(r#"{"cmd":"ready"}"#),
            Some(Command::PageReady)
        );
        for (name, edge) in [
            ("n", ResizeEdge::North),
            ("s", ResizeEdge::South),
            ("e", ResizeEdge::East),
            ("w", ResizeEdge::West),
            ("ne", ResizeEdge::NorthEast),
            ("nw", ResizeEdge::NorthWest),
            ("se", ResizeEdge::SouthEast),
            ("sw", ResizeEdge::SouthWest),
        ] {
            let body = format!(r#"{{"cmd":"resize","edge":"{name}"}}"#);
            assert_eq!(parse_command(&body), Some(Command::Resize(edge)), "{body}");
        }
    }

    #[test]
    fn rejects_resize_without_valid_edge() {
        for body in [
            r#"{"cmd":"resize"}"#,
            r#"{"cmd":"resize","edge":"north"}"#,
            r#"{"cmd":"resize","edge":"nn"}"#,
            r#"{"cmd":"resize","edge":1}"#,
        ] {
            assert_eq!(parse_command(body), None, "{body}");
        }
    }

    #[test]
    fn parses_open_url_and_rejects_unsafe_schemes() {
        assert_eq!(
            parse_command(r#"{"cmd":"open_url","url":"https://example.com/a?b=1"}"#),
            Some(Command::OpenUrl {
                url: "https://example.com/a?b=1".into()
            })
        );
        assert_eq!(
            parse_command(r#"{"cmd":"open_url","url":"http://example.com"}"#),
            Some(Command::OpenUrl {
                url: "http://example.com".into()
            })
        );
        // 只放行 http/https；javascript:、file:、data: 与空地址一律拒绝。
        for body in [
            r#"{"cmd":"open_url","url":"javascript:alert(1)"}"#,
            r#"{"cmd":"open_url","url":"file:///C:/Windows/System32"}"#,
            r#"{"cmd":"open_url","url":"data:text/html,<script>"}"#,
            r#"{"cmd":"open_url","url":"https://"}"#,
            r#"{"cmd":"open_url","url":"https:///path"}"#,
            r#"{"cmd":"open_url","url":""}"#,
            r#"{"cmd":"open_url","url":"https://a b"}"#,
            r#"{"cmd":"open_url","url":"https://a\nb"}"#,
            r#"{"cmd":"open_url"}"#,
            r#"{"cmd":"open_url","url":1}"#,
        ] {
            assert_eq!(parse_command(body), None, "{body}");
        }
        // 超长地址拒绝。
        let long = format!(
            r#"{{"cmd":"open_url","url":"https://a/{}"}}"#,
            "x".repeat(2100)
        );
        assert_eq!(parse_command(&long), None);
    }

    #[test]
    fn parses_ai_requests_only_with_nested_request() {
        assert_eq!(
            parse_command(r#"{"cmd":"ai","request":{"op":"status"}}"#),
            Some(Command::Ai(AiRequest::Status))
        );
        assert_eq!(
            parse_command(r#"{"cmd":"ai","request":{"op":"send","text":"hi"}}"#),
            Some(Command::Ai(AiRequest::Send {
                session_id: None,
                text: "hi".into(),
                attachment_id: None,
                web_search: None,
            }))
        );
        for body in [
            r#"{"cmd":"ai"}"#,
            r#"{"cmd":"ai","request":{}}"#,
            r#"{"cmd":"ai","request":{"op":"send","text":""}}"#,
            r#"{"cmd":"ai","request":{"op":"status","extra":1}}"#,
            r#"{"cmd":"save_image","session_id":"../x","index":0}"#,
            r#"{"cmd":"save_image","session_id":"s1"}"#,
            r#"{"cmd":"save_image","session_id":"s1","index":-1}"#,
        ] {
            assert_eq!(parse_command(body), None, "{body}");
        }
    }

    #[test]
    fn parses_image_preview_commands() {
        assert_eq!(
            parse_command(
                r#"{"cmd":"image_preview","source":"message","session_id":"s1","index":3}"#
            ),
            Some(Command::ImagePreview {
                source: PreviewSource::Message {
                    session_id: "s1".into(),
                    index: 3
                }
            })
        );
        assert_eq!(
            parse_command(r#"{"cmd":"image_preview","source":"pending","attachment_id":"img-12"}"#),
            Some(Command::ImagePreview {
                source: PreviewSource::Pending {
                    attachment_id: "img-12".into()
                }
            })
        );
        for (body, expected) in [
            (
                r#"{"cmd":"close_image_preview"}"#,
                Command::CloseImagePreview,
            ),
            (r#"{"cmd":"copy_preview_image"}"#, Command::CopyPreviewImage),
            (r#"{"cmd":"save_preview_image"}"#, Command::SavePreviewImage),
        ] {
            assert_eq!(parse_command(body), Some(expected), "{body}");
        }
    }

    #[test]
    fn rejects_invalid_image_preview_payloads() {
        for body in [
            r#"{"cmd":"image_preview"}"#,
            r#"{"cmd":"image_preview","source":"other"}"#,
            r#"{"cmd":"image_preview","source":"message"}"#,
            r#"{"cmd":"image_preview","source":"message","session_id":"../x","index":0}"#,
            r#"{"cmd":"image_preview","source":"message","session_id":"s1"}"#,
            r#"{"cmd":"image_preview","source":"message","session_id":"s1","index":-1}"#,
            r#"{"cmd":"image_preview","source":"message","session_id":"s1","index":100001}"#,
            r#"{"cmd":"image_preview","source":"pending"}"#,
            r#"{"cmd":"image_preview","source":"pending","attachment_id":""}"#,
            r#"{"cmd":"image_preview","source":"pending","attachment_id":"img-"}"#,
            r#"{"cmd":"image_preview","source":"pending","attachment_id":"img-x"}"#,
            r#"{"cmd":"image_preview","source":"pending","attachment_id":"img-1-2"}"#,
            r#"{"cmd":"image_preview","source":"pending","attachment_id":"other-1"}"#,
            r#"{"cmd":"image_preview","source":"pending","attachment_id":"img-1","index":0}"#,
        ] {
            assert_eq!(parse_command(body), None, "{body}");
        }
    }
}
