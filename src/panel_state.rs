//! 面板位置/尺寸持久化（`%LOCALAPPDATA%\FloatLite\panel.json`）。
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::core::layout::{self, Rect};

const VERSION: u64 = 1;
const MAX_LOGICAL_DIMENSION: i32 = 10_000;
const KEYS: [&str; 5] = ["version", "left", "top", "width_logical", "height_logical"];

/// 面板位置与逻辑尺寸。位置保存为屏幕物理坐标，尺寸保存为逻辑像素，换 DPI 时尺寸仍按逻辑值恢复。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PanelGeometry {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width_logical: i32,
    pub(crate) height_logical: i32,
}

impl PanelGeometry {
    pub(crate) fn from_rect(rect: Rect, dpi: u32) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            width_logical: layout::unscale(dpi, rect.right - rect.left),
            height_logical: layout::unscale(dpi, rect.bottom - rect.top),
        }
    }

    pub(crate) fn to_rect(self, dpi: u32) -> Rect {
        let width = layout::scale(dpi, self.width_logical);
        let height = layout::scale(dpi, self.height_logical);
        Rect {
            left: self.left,
            top: self.top,
            right: self.left.saturating_add(width),
            bottom: self.top.saturating_add(height),
        }
    }
}

pub(crate) fn default_path() -> PathBuf {
    let base = match std::env::var_os("LOCALAPPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("FloatLite"),
        _ => std::env::temp_dir().join("FloatLite"),
    };
    base.join("panel.json")
}

pub(crate) fn encode(geometry: &PanelGeometry) -> String {
    json!({
        "version": VERSION,
        "left": geometry.left,
        "top": geometry.top,
        "width_logical": geometry.width_logical,
        "height_logical": geometry.height_logical,
    })
    .to_string()
}

pub(crate) fn decode(text: &str) -> Option<PanelGeometry> {
    let value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    if object.len() != KEYS.len() || KEYS.iter().any(|key| !object.contains_key(*key)) {
        return None;
    }
    if value.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let left = i32::try_from(value.get("left")?.as_i64()?).ok()?;
    let top = i32::try_from(value.get("top")?.as_i64()?).ok()?;
    let width_logical = i32::try_from(value.get("width_logical")?.as_i64()?).ok()?;
    let height_logical = i32::try_from(value.get("height_logical")?.as_i64()?).ok()?;
    if !(1..=MAX_LOGICAL_DIMENSION).contains(&width_logical)
        || !(1..=MAX_LOGICAL_DIMENSION).contains(&height_logical)
    {
        return None;
    }
    Some(PanelGeometry {
        left,
        top,
        width_logical,
        height_logical,
    })
}

pub(crate) fn load(path: &Path) -> Option<PanelGeometry> {
    match fs::read_to_string(path) {
        Ok(text) => match decode(&text) {
            Some(geometry) => Some(geometry),
            None => {
                log::warn!("panel: 忽略无法解析的窗口几何文件 {}", path.display());
                None
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            log::warn!("panel: 读取窗口几何文件 {} 失败：{err}", path.display());
            None
        }
    }
}

pub(crate) fn save(path: &Path, geometry: &PanelGeometry) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建配置目录 {} 失败：{err}", parent.display()))?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, encode(geometry))
        .map_err(|err| format!("写入窗口几何临时文件 {} 失败：{err}", temp.display()))?;
    fs::rename(&temp, path)
        .map_err(|err| format!("替换窗口几何文件 {} 失败：{err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PanelGeometry {
        PanelGeometry {
            left: 1780,
            top: 592,
            width_logical: 420,
            height_logical: 600,
        }
    }

    #[test]
    fn geometry_round_trips_through_json() {
        let geometry = sample();
        assert_eq!(decode(&encode(&geometry)), Some(geometry));
    }

    #[test]
    fn converts_between_physical_rect_and_logical_size() {
        let rect = Rect {
            left: 1780,
            top: 592,
            right: 2410,
            bottom: 1492,
        };
        let geometry = PanelGeometry::from_rect(rect, 144);
        assert_eq!(geometry, sample());
        assert_eq!(geometry.to_rect(144), rect);
        assert_eq!(geometry.to_rect(96).right - geometry.to_rect(96).left, 420);
    }

    #[test]
    fn rejects_malformed_or_incomplete_geometry() {
        for text in [
            "",
            "not json",
            r#"{"version":2,"left":0,"top":0,"width_logical":420,"height_logical":600}"#,
            r#"{"version":1,"left":0,"top":0,"width_logical":420}"#,
            r#"{"version":1,"left":0,"top":0,"width_logical":0,"height_logical":600}"#,
            r#"{"version":1,"left":0,"top":0,"width_logical":420,"height_logical":600,"extra":1}"#,
        ] {
            assert_eq!(decode(text), None, "{text}");
        }
    }

    #[test]
    fn saves_and_loads_geometry_file() {
        let dir =
            std::env::temp_dir().join(format!("floatlite-panel-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("panel.json");
        let geometry = sample();
        save(&path, &geometry).unwrap();
        assert_eq!(load(&path), Some(geometry));
        assert!(!path.with_extension("json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
