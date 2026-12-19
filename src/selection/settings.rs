//! 划词助手开关持久化：`%LOCALAPPDATA%\FloatLite\selection.json`，默认关闭。
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const VERSION: u64 = 1;
const KEYS: [&str; 2] = ["version", "enabled"];

pub(crate) fn default_path() -> PathBuf {
    crate::ai::config::default_path().with_file_name("selection.json")
}

pub(crate) fn encode(enabled: bool) -> String {
    json!({ "version": VERSION, "enabled": enabled }).to_string()
}

pub(crate) fn decode(text: &str) -> Option<bool> {
    let value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    if object.len() != KEYS.len() || KEYS.iter().any(|key| !object.contains_key(*key)) {
        return None;
    }
    if value.get("version")?.as_u64()? != VERSION {
        return None;
    }
    value.get("enabled")?.as_bool()
}

/// 文件不存在、损坏或版本不符时一律按默认关闭处理。
pub(crate) fn load(path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(text) => match decode(&text) {
            Some(enabled) => enabled,
            None => {
                log::warn!("selection: 忽略无法解析的设置文件 {}", path.display());
                false
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
        Err(err) => {
            log::warn!("selection: 读取设置文件 {} 失败：{err}", path.display());
            false
        }
    }
}

pub(crate) fn save(path: &Path, enabled: bool) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建设置目录 {} 失败：{err}", parent.display()))?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, encode(enabled))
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
    fn missing_file_means_off() {
        assert!(!load(&temp_path("missing")));
    }

    #[test]
    fn persisted_state_round_trips() {
        let path = temp_path("roundtrip");
        save(&path, true).unwrap();
        assert!(load(&path));
        save(&path, false).unwrap();
        assert!(!load(&path));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn rejects_unknown_or_malformed_files() {
        assert_eq!(decode("{\"version\":1,\"enabled\":true,\"extra\":1}"), None);
        assert_eq!(decode("{\"version\":2,\"enabled\":true}"), None);
        assert_eq!(decode("{\"enabled\":true}"), None);
        assert_eq!(decode("{\"version\":1,\"enabled\":\"yes\"}"), None);
        assert_eq!(decode("not json"), None);
        assert_eq!(decode(&encode(true)), Some(true));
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
