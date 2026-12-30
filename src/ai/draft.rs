//! Composer draft persistence in `%LOCALAPPDATA%\FloatLite\draft.json`.
//! Only the Rust shell reads/writes it; the text is never logged.
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::protocol::MAX_PROMPT_CHARS;

const VERSION: u64 = 1;
const KEYS: [&str; 2] = ["version", "text"];
/// Same upper bound as a sendable prompt; longer input is not persisted.
pub(crate) const MAX_DRAFT_CHARS: usize = MAX_PROMPT_CHARS;

pub(crate) fn default_path() -> PathBuf {
    let base = match std::env::var_os("LOCALAPPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("FloatLite"),
        _ => std::env::temp_dir().join("FloatLite"),
    };
    base.join("draft.json")
}

pub(crate) fn is_valid(text: &str) -> bool {
    text.chars().count() <= MAX_DRAFT_CHARS && !text.contains('\0')
}

pub(crate) fn encode(text: &str) -> String {
    json!({
        "version": VERSION,
        "text": text,
    })
    .to_string()
}

pub(crate) fn decode(raw: &str) -> Option<String> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let object = value.as_object()?;
    if object.len() != KEYS.len() || KEYS.iter().any(|key| !object.contains_key(*key)) {
        return None;
    }
    if value.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let text = value.get("text")?.as_str()?;
    is_valid(text).then(|| text.to_string())
}

/// Missing, unreadable or invalid files fall back to an empty draft; the content is never logged.
pub(crate) fn load(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(raw) => match decode(&raw) {
            Some(text) => text,
            None => {
                log::warn!("draft: ignoring unreadable draft file {}", path.display());
                String::new()
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            log::warn!("draft: failed to read draft file {}: {err}", path.display());
            String::new()
        }
    }
}

pub(crate) fn save(path: &Path, text: &str) -> Result<(), String> {
    if !is_valid(text) {
        return Err("草稿过长或包含无效字符".to_string());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建草稿目录 {} 失败：{err}", parent.display()))?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, encode(text))
        .map_err(|err| format!("写入草稿临时文件 {} 失败：{err}", temp.display()))?;
    fs::rename(&temp, path)
        .map_err(|err| format!("替换草稿文件 {} 失败：{err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "floatlite-draft-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        dir.join("draft.json")
    }

    #[test]
    fn round_trips_unicode_and_multiline_drafts() {
        for text in ["", "翻译一下：hello\nsecond line", "中文🙂\t空格  "] {
            assert_eq!(decode(&encode(text)), Some(text.to_string()));
        }
    }

    #[test]
    fn rejects_invalid_or_foreign_shapes() {
        for raw in [
            "",
            "not json",
            r#"{"version":1}"#,
            r#"{"version":1,"text":5}"#,
            r#"{"version":2,"text":"x"}"#,
            r#"{"version":1,"text":"x","extra":1}"#,
            r#"{"version":1,"text":"a\u0000b"}"#,
        ] {
            assert_eq!(decode(raw), None, "{raw}");
        }
        let long = "a".repeat(MAX_DRAFT_CHARS + 1);
        assert_eq!(decode(&encode(&long)), None);
    }

    #[test]
    fn saves_and_loads_without_leaving_a_temp_file() {
        let path = temp_path("save");
        save(&path, "unsent text").unwrap();
        assert_eq!(load(&path), "unsent text");
        assert!(!path.with_extension("json.tmp").exists());
        save(&path, "").unwrap();
        assert_eq!(load(&path), "");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_or_corrupt_file_loads_empty() {
        let path = temp_path("corrupt");
        assert_eq!(load(&path), "");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{broken").unwrap();
        assert_eq!(load(&path), "");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
