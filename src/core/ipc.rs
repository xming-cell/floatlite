#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    Close,
    Ping,
    Drag,
}

/// 解析 IPC 载荷并映射到白名单命令；未知、非法或非字符串 cmd 一律忽略。
pub(crate) fn parse_command(body: &str) -> Option<Command> {
    let payload: serde_json::Value = serde_json::from_str(body).ok()?;
    match payload.get("cmd")?.as_str()? {
        "close" => Some(Command::Close),
        "ping" => Some(Command::Ping),
        "drag" => Some(Command::Drag),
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
}
