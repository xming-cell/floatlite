//! 划词助手设置持久化：`%LOCALAPPDATA%\FloatLite\selection.json`，默认关闭、上下文模式默认智能扩展。
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::core::selection::ContextMode;

const VERSION: u64 = 1;
const KEYS: [&str; 3] = ["version", "enabled", "context_mode"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SelectionSettings {
    pub(crate) enabled: bool,
    pub(crate) context_mode: ContextMode,
}

impl Default for SelectionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            context_mode: ContextMode::Smart,
        }
    }
}

pub(crate) fn default_path() -> PathBuf {
    crate::ai::config::default_path().with_file_name("selection.json")
}

pub(crate) fn encode(settings: &SelectionSettings) -> String {
    json!({
        "version": VERSION,
        "enabled": settings.enabled,
        "context_mode": settings.context_mode.key(),
    })
    .to_string()
}

/// 旧文件没有 context_mode 字段时按默认智能扩展处理；未知字段、版本不符或类型错误一律拒绝。
pub(crate) fn decode(text: &str) -> Option<SelectionSettings> {
    let value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    if object.keys().any(|key| !KEYS.contains(&key.as_str())) {
        return None;
    }
    if value.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let enabled = value.get("enabled")?.as_bool()?;
    let context_mode = match value.get("context_mode") {
        None => ContextMode::Smart,
        Some(raw) => ContextMode::parse(raw.as_str()?)?,
    };
    Some(SelectionSettings {
        enabled,
        context_mode,
    })
}

/// 文件不存在、损坏或版本不符时一律按默认关闭、智能扩展处理。
pub(crate) fn load(path: &Path) -> SelectionSettings {
    match fs::read_to_string(path) {
        Ok(text) => match decode(&text) {
            Some(settings) => settings,
            None => {
                log::warn!("selection: 忽略无法解析的设置文件 {}", path.display());
                SelectionSettings::default()
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => SelectionSettings::default(),
        Err(err) => {
            log::warn!("selection: 读取设置文件 {} 失败：{err}", path.display());
            SelectionSettings::default()
        }
    }
}

pub(crate) fn save(path: &Path, settings: &SelectionSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建设置目录 {} 失败：{err}", parent.display()))?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, encode(settings))
        .map_err(|err| format!("写入设置临时文件 {} 失败：{err}", temp.display()))?;
    fs::rename(&temp, path)
        .map_err(|err| format!("替换设置文件 {} 失败：{err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "floatlite-selection-{}-{}-{}.json",
            std::process::id(),
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn missing_file_means_off_and_smart() {
        let loaded = load(&temp_path("missing"));
        assert!(!loaded.enabled);
        assert_eq!(loaded.context_mode, ContextMode::Smart);
    }

    #[test]
    fn persisted_state_round_trips_including_context_mode() {
        let path = temp_path("roundtrip");
        let on = SelectionSettings {
            enabled: true,
            context_mode: ContextMode::Smart,
        };
        save(&path, &on).unwrap();
        assert_eq!(load(&path), on);
        let strict = SelectionSettings {
            enabled: true,
            context_mode: ContextMode::Strict,
        };
        save(&path, &strict).unwrap();
        assert_eq!(load(&path), strict);
        let off = SelectionSettings {
            enabled: false,
            context_mode: ContextMode::Strict,
        };
        save(&path, &off).unwrap();
        assert_eq!(load(&path), off);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn legacy_file_without_context_mode_reads_as_smart() {
        let legacy = decode("{\"version\":1,\"enabled\":true}").unwrap();
        assert!(legacy.enabled);
        assert_eq!(legacy.context_mode, ContextMode::Smart);
        assert!(
            !decode(&encode(&SelectionSettings::default()))
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn rejects_unknown_or_malformed_files() {
        assert_eq!(
            decode("{\"version\":1,\"enabled\":true,\"context_mode\":\"smart\",\"extra\":1}"),
            None
        );
        assert_eq!(decode("{\"version\":2,\"enabled\":true}"), None);
        assert_eq!(decode("{\"enabled\":true}"), None);
        assert_eq!(decode("{\"version\":1,\"enabled\":\"yes\"}"), None);
        assert_eq!(
            decode("{\"version\":1,\"enabled\":true,\"context_mode\":\"loose\"}"),
            None
        );
        assert_eq!(
            decode("{\"version\":1,\"enabled\":true,\"context_mode\":3}"),
            None
        );
        assert_eq!(decode("not json"), None);
    }

    #[test]
    fn default_path_is_beside_ai_config() {
        assert_eq!(default_path().file_name().unwrap(), "selection.json");
        assert_eq!(
            default_path().parent(),
            crate::ai::config::default_path().parent()
        );
    }
}
