//! 壳进程 ↔ `--panel` 子进程 JSON 协议：`ShellToChild` / `ChildToShell` 编解码与校验。
use serde_json::{json, Value};

use crate::ai::protocol::{
    decode_event, decode_request, encode_event, encode_request, valid_attachment_id, AiEvent,
    AiRequest,
};
use crate::core::layout::Rect;

/// 壳进程发给 `--panel` 子进程的命令（标准输入，一行一个 JSON）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShellToChild {
    Prepare {
        rect: Rect,
        dpi: u32,
    },
    Show,
    Hide,
    Quit,
    /// 打开 AI 配置页（划词结果“去配置”）。
    OpenConfig,
    /// 划词追问已通过校验，交给面板新建会话：首次任务、沿用回答与追问。
    StartAsk {
        prompt: String,
        answer: String,
        question: String,
    },
    /// 壳回传待发图片的 PNG 字节（base64），供子进程展示原图；无此附件时为 `None`。
    ImageData {
        attachment_id: String,
        data: Option<String>,
    },
    AiEvent(Box<AiEvent>),
}

/// `--panel` 子进程发给壳事件（标准输出，一行一个 JSON）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChildToShell {
    Ready,
    Shown,
    CloseRequested,
    /// 用户拖动/缩放结束后，子进程上报窗口的物理矩形与当前 DPI，供壳持久化。
    Geometry {
        rect: Rect,
        dpi: u32,
    },
    Failed {
        message: String,
    },
    AiRequest(AiRequest),
    /// 用户在输入框菜单选择「截图提问」。
    Capture,
    /// 用户选择「共享屏幕」：直接全屏截图作为待发图片。
    ShareScreen,
    /// 子进程读到的本地图片字节（base64 原始文件），交给壳解码为待发图片。
    UploadImage {
        data: String,
    },
    /// 子进程请求当前待发附件的原图。
    ImageRequest {
        attachment_id: String,
    },
}

const MAX_MESSAGE_CHARS: usize = 4096;
const MAX_DIMENSION: i64 = 20_000;
/// 16MB 图片按 base64 编码后的上限（16 * 1024 * 1024 * 4 / 3 上取整）。
const MAX_UPLOAD_CHARS: usize = 24_000_000;

pub(crate) fn encode_shell(message: &ShellToChild) -> String {
    let value = match message {
        ShellToChild::Prepare { rect, dpi } => json!({
            "type": "prepare",
            "rect": {
                "left": rect.left,
                "top": rect.top,
                "right": rect.right,
                "bottom": rect.bottom,
            },
            "dpi": dpi,
        }),
        ShellToChild::Show => json!({ "type": "show" }),
        ShellToChild::Hide => json!({ "type": "hide" }),
        ShellToChild::Quit => json!({ "type": "quit" }),
        ShellToChild::OpenConfig => json!({ "type": "open_config" }),
        ShellToChild::StartAsk {
            prompt,
            answer,
            question,
        } => json!({
            "type": "start_ask",
            "prompt": prompt,
            "answer": answer,
            "question": question,
        }),
        ShellToChild::AiEvent(event) => json!({
            "type": "ai_event",
            "event": encode_event(event),
        }),
        ShellToChild::ImageData {
            attachment_id,
            data,
        } => json!({
            "type": "image_data",
            "attachment_id": attachment_id,
            "data": data,
        }),
    };
    encode_line(&value)
}

pub(crate) fn encode_child(message: &ChildToShell) -> String {
    let value = match message {
        ChildToShell::Ready => json!({ "type": "ready" }),
        ChildToShell::Shown => json!({ "type": "shown" }),
        ChildToShell::CloseRequested => json!({ "type": "close_requested" }),
        ChildToShell::Geometry { rect, dpi } => json!({
            "type": "geometry",
            "rect": {
                "left": rect.left,
                "top": rect.top,
                "right": rect.right,
                "bottom": rect.bottom,
            },
            "dpi": dpi,
        }),
        ChildToShell::Failed { message } => {
            json!({ "type": "failed", "message": truncate(message, MAX_MESSAGE_CHARS) })
        }
        ChildToShell::AiRequest(request) => json!({
            "type": "ai_request",
            "request": encode_request(request),
        }),
        ChildToShell::Capture => json!({ "type": "capture" }),
        ChildToShell::ShareScreen => json!({ "type": "share_screen" }),
        ChildToShell::UploadImage { data } => json!({
            "type": "upload_image",
            "data": data,
        }),
        ChildToShell::ImageRequest { attachment_id } => json!({
            "type": "image_request",
            "attachment_id": attachment_id,
        }),
    };
    encode_line(&value)
}

fn encode_line(value: &Value) -> String {
    let mut line = value.to_string();
    line.push('\n');
    line
}

fn truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

pub(crate) fn decode_shell(line: &str) -> Option<ShellToChild> {
    let value: Value = serde_json::from_str(line).ok()?;
    match value.get("type")?.as_str()? {
        "prepare" => {
            exact_keys(&value, &["type", "rect", "dpi"])?;
            let rect = value.get("rect")?;
            exact_keys(rect, &["left", "top", "right", "bottom"])?;
            let rect = Rect {
                left: rect_i32(rect.get("left")?)?,
                top: rect_i32(rect.get("top")?)?,
                right: rect_i32(rect.get("right")?)?,
                bottom: rect_i32(rect.get("bottom")?)?,
            };
            if !valid_rect(&rect) {
                return None;
            }
            let dpi = value.get("dpi")?.as_u64()?;
            if !(48..=960).contains(&dpi) {
                return None;
            }
            Some(ShellToChild::Prepare {
                rect,
                dpi: dpi as u32,
            })
        }
        "show" => {
            exact_keys(&value, &["type"])?;
            Some(ShellToChild::Show)
        }
        "hide" => {
            exact_keys(&value, &["type"])?;
            Some(ShellToChild::Hide)
        }
        "quit" => {
            exact_keys(&value, &["type"])?;
            Some(ShellToChild::Quit)
        }
        "open_config" => {
            exact_keys(&value, &["type"])?;
            Some(ShellToChild::OpenConfig)
        }
        "start_ask" => {
            exact_keys(&value, &["type", "prompt", "answer", "question"])?;
            let prompt = value.get("prompt")?.as_str()?;
            let answer = value.get("answer")?.as_str()?;
            let question = value.get("question")?.as_str()?;
            crate::core::selection_cards::ask_handoff(prompt, answer, question).ok()?;
            Some(ShellToChild::StartAsk {
                prompt: prompt.to_string(),
                answer: answer.to_string(),
                question: question.to_string(),
            })
        }
        "ai_event" => {
            exact_keys(&value, &["type", "event"])?;
            Some(ShellToChild::AiEvent(Box::new(decode_event(
                value.get("event")?,
            )?)))
        }
        "image_data" => {
            exact_keys(&value, &["type", "attachment_id", "data"])?;
            let attachment_id = value.get("attachment_id")?.as_str()?;
            if !valid_attachment_id(attachment_id) {
                return None;
            }
            let data = match value.get("data")? {
                Value::Null => None,
                Value::String(text) => {
                    if !valid_image_base64(text) {
                        return None;
                    }
                    Some(text.clone())
                }
                _ => return None,
            };
            Some(ShellToChild::ImageData {
                attachment_id: attachment_id.to_string(),
                data,
            })
        }
        _ => None,
    }
}

pub(crate) fn decode_child(line: &str) -> Option<ChildToShell> {
    let value: Value = serde_json::from_str(line).ok()?;
    match value.get("type")?.as_str()? {
        "ready" => {
            exact_keys(&value, &["type"])?;
            Some(ChildToShell::Ready)
        }
        "shown" => {
            exact_keys(&value, &["type"])?;
            Some(ChildToShell::Shown)
        }
        "close_requested" => {
            exact_keys(&value, &["type"])?;
            Some(ChildToShell::CloseRequested)
        }
        "geometry" => {
            exact_keys(&value, &["type", "rect", "dpi"])?;
            let rect = value.get("rect")?;
            exact_keys(rect, &["left", "top", "right", "bottom"])?;
            let rect = Rect {
                left: rect_i32(rect.get("left")?)?,
                top: rect_i32(rect.get("top")?)?,
                right: rect_i32(rect.get("right")?)?,
                bottom: rect_i32(rect.get("bottom")?)?,
            };
            if !valid_rect(&rect) {
                return None;
            }
            let dpi = value.get("dpi")?.as_u64()?;
            if !(48..=960).contains(&dpi) {
                return None;
            }
            Some(ChildToShell::Geometry {
                rect,
                dpi: dpi as u32,
            })
        }
        "failed" => {
            exact_keys(&value, &["type", "message"])?;
            let message = value.get("message")?.as_str()?;
            Some(ChildToShell::Failed {
                message: truncate(message, MAX_MESSAGE_CHARS),
            })
        }
        "ai_request" => {
            exact_keys(&value, &["type", "request"])?;
            Some(ChildToShell::AiRequest(decode_request(
                value.get("request")?,
            )?))
        }
        "capture" => {
            exact_keys(&value, &["type"])?;
            Some(ChildToShell::Capture)
        }
        "share_screen" => {
            exact_keys(&value, &["type"])?;
            Some(ChildToShell::ShareScreen)
        }
        "upload_image" => {
            exact_keys(&value, &["type", "data"])?;
            let data = value.get("data")?.as_str()?;
            if !valid_image_base64(data) {
                return None;
            }
            Some(ChildToShell::UploadImage {
                data: data.to_string(),
            })
        }
        "image_request" => {
            exact_keys(&value, &["type", "attachment_id"])?;
            let attachment_id = value.get("attachment_id")?.as_str()?;
            if !valid_attachment_id(attachment_id) {
                return None;
            }
            Some(ChildToShell::ImageRequest {
                attachment_id: attachment_id.to_string(),
            })
        }
        _ => None,
    }
}

fn rect_i32(value: &Value) -> Option<i32> {
    let number = value.as_i64()?;
    i32::try_from(number).ok()
}

fn valid_image_base64(data: &str) -> bool {
    !data.is_empty()
        && data.len() <= MAX_UPLOAD_CHARS
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

fn exact_keys(value: &Value, expected: &[&str]) -> Option<()> {
    let object = value.as_object()?;
    if object.len() != expected.len() || object.keys().any(|key| !expected.contains(&key.as_str()))
    {
        return None;
    }
    Some(())
}

fn valid_rect(rect: &Rect) -> bool {
    let width = i64::from(rect.right) - i64::from(rect.left);
    let height = i64::from(rect.bottom) - i64::from(rect.top);
    width > 0 && height > 0 && width <= MAX_DIMENSION && height <= MAX_DIMENSION
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rect() -> Rect {
        Rect {
            left: 100,
            top: 200,
            right: 730,
            bottom: 1100,
        }
    }

    #[test]
    fn shell_round_trips_every_command() {
        let messages = [
            ShellToChild::Prepare {
                rect: sample_rect(),
                dpi: 144,
            },
            ShellToChild::Show,
            ShellToChild::Hide,
            ShellToChild::Quit,
            ShellToChild::OpenConfig,
            ShellToChild::StartAsk {
                prompt: "【任务】\n翻译【选中文字】\n选中的文字".into(),
                answer: "选中的文字".into(),
                question: "这是什么意思？".into(),
            },
            ShellToChild::ImageData {
                attachment_id: "img-7".into(),
                data: Some("iVBORw0KGgo=".into()),
            },
            ShellToChild::ImageData {
                attachment_id: "img-7".into(),
                data: None,
            },
        ];
        for message in messages {
            let line = encode_shell(&message);
            assert!(line.ends_with('\n'));
            assert_eq!(decode_shell(line.trim_end()), Some(message));
        }
    }

    #[test]
    fn child_round_trips_every_event() {
        let messages = [
            ChildToShell::Ready,
            ChildToShell::Shown,
            ChildToShell::CloseRequested,
            ChildToShell::Failed {
                message: "WebView2 初始化失败".to_string(),
            },
            ChildToShell::Geometry {
                rect: sample_rect(),
                dpi: 144,
            },
            ChildToShell::Capture,
            ChildToShell::ShareScreen,
            ChildToShell::UploadImage {
                data: "iVBORw0KGgo=".to_string(),
            },
            ChildToShell::ImageRequest {
                attachment_id: "img-7".to_string(),
            },
        ];
        for message in messages {
            let line = encode_child(&message);
            assert!(line.ends_with('\n'));
            assert_eq!(decode_child(line.trim_end()), Some(message));
        }
    }

    #[test]
    fn rejects_unknown_and_malformed_messages() {
        for line in [
            "",
            "not json",
            "[]",
            r#"{"type":"bogus"}"#,
            r#"{"type":"show","extra":1}"#,
            r#"{"type":"draft"}"#,
            r#"{"type":"draft","text":5}"#,
            r#"{"type":"failed"}"#,
            r#"{"type":"upload_image"}"#,
            r#"{"type":"upload_image","data":""}"#,
            r#"{"type":"upload_image","data":"not base64!"}"#,
            r#"{"type":"capture","extra":1}"#,
            r#"{"type":"start_ask","prompt":"x"}"#,
            r#"{"type":"start_ask","prompt":"x","answer":"y"}"#,
            r#"{"type":"start_ask","prompt":"x","answer":"y","question":"  "}"#,
            r#"{"type":"start_ask","prompt":"x","answer":" ","question":"q"}"#,
            r#"{"type":"start_ask","prompt":"x","answer":"y","question":"q","extra":1}"#,
            r#"{"type":"image_data","attachment_id":"img-7"}"#,
            r#"{"type":"image_data","attachment_id":"img-7","data":""}"#,
            r#"{"type":"image_data","attachment_id":"img-7","data":"not base64!"}"#,
            r#"{"type":"image_data","attachment_id":"img-x","data":"iVBORw0KGgo="}"#,
            r#"{"type":"image_data","attachment_id":"img-7","data":null,"extra":1}"#,
            r#"{"type":"image_request"}"#,
            r#"{"type":"image_request","attachment_id":"img-"}"#,
            r#"{"type":"image_request","attachment_id":"img-7","extra":1}"#,
        ] {
            assert_eq!(decode_shell(line), None, "{line}");
            assert_eq!(decode_child(line), None, "{line}");
        }
    }

    #[test]
    fn start_ask_rejects_invalid_or_over_long_handoff_fields() {
        let prompt = "字".repeat(crate::core::selection_cards::MAX_PROMPT_CHARS + 1);
        let answer = "答".repeat(crate::core::selection::MAX_RESULT_CHARS + 1);
        let question = "问".repeat(crate::core::selection::MAX_QUESTION_CHARS + 1);
        for line in [
            json!({ "type": "start_ask", "prompt": prompt, "answer": "y", "question": "q" })
                .to_string(),
            json!({ "type": "start_ask", "prompt": "x", "answer": answer, "question": "q" })
                .to_string(),
            json!({ "type": "start_ask", "prompt": "x", "answer": "y", "question": question })
                .to_string(),
            json!({ "type": "start_ask", "prompt": "", "answer": "y", "question": "q" })
                .to_string(),
        ] {
            assert_eq!(decode_shell(&line), None);
        }
        let ok = json!({ "type": "start_ask", "prompt": "任务", "answer": "回答", "question": " 追问 " }).to_string();
        assert_eq!(
            decode_shell(&ok),
            Some(ShellToChild::StartAsk {
                prompt: "任务".into(),
                answer: "回答".into(),
                question: " 追问 ".into(),
            })
        );
    }

    #[test]
    fn rejects_invalid_prepare_rect_and_dpi() {
        let bad_rects = [
            r#"{"left":10,"top":10,"right":10,"bottom":20}"#,
            r#"{"left":10,"top":20,"right":20,"bottom":10}"#,
            r#"{"left":0,"top":0,"right":30000,"bottom":600}"#,
        ];
        for rect in bad_rects {
            let line = format!(r#"{{"type":"prepare","rect":{rect},"dpi":96}}"#);
            assert_eq!(decode_shell(&line), None, "{line}");
        }
        for dpi in [0, 47, 961] {
            let line = format!(
                r#"{{"type":"prepare","rect":{{"left":0,"top":0,"right":420,"bottom":600}},"dpi":{dpi}}}"#
            );
            assert_eq!(decode_shell(&line), None, "{line}");
        }
    }

    #[test]
    fn caps_failed_message() {
        let failed = decode_child(&encode_child(&ChildToShell::Failed {
            message: "b".repeat(MAX_MESSAGE_CHARS + 10),
        }));
        match failed {
            Some(ChildToShell::Failed { message }) => {
                assert_eq!(message.chars().count(), MAX_MESSAGE_CHARS)
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn rejects_invalid_geometry_events() {
        for rect in [
            r#"{"left":10,"top":10,"right":10,"bottom":20}"#,
            r#"{"left":0,"top":0,"right":30000,"bottom":600}"#,
        ] {
            let line = format!(r#"{{"type":"geometry","rect":{rect},"dpi":96}}"#);
            assert_eq!(decode_child(&line), None, "{line}");
        }
        for dpi in [0, 47, 961] {
            let line = format!(
                r#"{{"type":"geometry","rect":{{"left":0,"top":0,"right":420,"bottom":600}},"dpi":{dpi}}}"#
            );
            assert_eq!(decode_child(&line), None, "{line}");
        }
        assert_eq!(
            decode_child(
                r#"{"type":"geometry","rect":{"left":0,"top":0,"right":420,"bottom":600}}"#
            ),
            None
        );
    }
}
