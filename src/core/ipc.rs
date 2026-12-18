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
                text: "hi".into()
            }))
        );
        for body in [
            r#"{"cmd":"ai"}"#,
            r#"{"cmd":"ai","request":{}}"#,
            r#"{"cmd":"ai","request":{"op":"send","text":""}}"#,
            r#"{"cmd":"ai","request":{"op":"status","extra":1}}"#,
        ] {
            assert_eq!(parse_command(body), None, "{body}");
        }
    }
}
