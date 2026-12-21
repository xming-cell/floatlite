//! 面板 IPC 校验：命令白名单、缩放边、`AiRequest` 入参校验（前端数据一律不可信）。
use crate::ai::history::valid_id;
use crate::ai::protocol::{decode_request, AiRequest};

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
}
