//! 纯函数：面板定位与尺寸夹紧（悬浮球锚点 / 工作区边界 / 最小尺寸）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

pub(crate) const PANEL_WIDTH: i32 = 420;
pub(crate) const PANEL_HEIGHT: i32 = 600;
pub(crate) const PANEL_GAP: i32 = 12;
pub(crate) const MIN_PANEL_WIDTH: i32 = 360;
pub(crate) const MIN_PANEL_HEIGHT: i32 = 480;

/// 把逻辑像素按 DPI 缩放；96 DPI 视为基线。
pub(crate) fn scale(dpi: u32, logical: i32) -> i32 {
    let dpi = i64::from(dpi.max(96));
    ((i64::from(logical) * dpi + 48) / 96) as i32
}

/// 把物理像素换回逻辑像素；用于把用户拖动后的窗口尺寸存成与 DPI 无关的逻辑尺寸。
pub(crate) fn unscale(dpi: u32, physical: i32) -> i32 {
    let dpi = i64::from(dpi.max(96));
    ((i64::from(physical) * 96 + dpi / 2) / dpi) as i32
}

/// 面板逻辑尺寸 420x600，按 DPI 换算成物理像素。
pub(crate) fn panel_size(dpi: u32) -> (i32, i32) {
    (scale(dpi, PANEL_WIDTH), scale(dpi, PANEL_HEIGHT))
}

/// 面板可拖动缩放到的最小逻辑尺寸 360x480。
pub(crate) fn min_panel_size(dpi: u32) -> (i32, i32) {
    (scale(dpi, MIN_PANEL_WIDTH), scale(dpi, MIN_PANEL_HEIGHT))
}

/// 把保存/拖动得到的窗口矩形限制在 work 内：不小于最小逻辑尺寸（工作区更小时以工作区为准）、
/// 不大于工作区，位置夹回可见区域。
pub(crate) fn clamp_panel_rect(rect: Rect, work: Rect, dpi: u32) -> Rect {
    let (min_w, min_h) = min_panel_size(dpi);
    let work_w = (work.right - work.left).max(1);
    let work_h = (work.bottom - work.top).max(1);
    let width = (rect.right - rect.left)
        .max(1)
        .clamp(min_w.min(work_w), work_w);
    let height = (rect.bottom - rect.top)
        .max(1)
        .clamp(min_h.min(work_h), work_h);
    let left = rect.left.clamp(work.left, work.right - width);
    let top = rect.top.clamp(work.top, work.bottom - height);
    Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// 面板优先放在悬浮球左侧；左侧放不下改右侧；最后限制在工作区内。
pub(crate) fn panel_position(
    orb: Rect,
    work: Rect,
    width: i32,
    height: i32,
    gap: i32,
) -> (i32, i32) {
    let mut x = orb.left - gap - width;
    if x < work.left {
        x = orb.right + gap;
    }
    let x = x.clamp(work.left, (work.right - width).max(work.left));
    let y = (orb.bottom - height).clamp(work.top, (work.bottom - height).max(work.top));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn places_panel_left_of_orb_at_144_dpi() {
        let orb = rect(2428, 1396, 2524, 1492);
        let work = rect(0, 0, 2560, 1600);
        assert_eq!(panel_position(orb, work, 630, 900, 18), (1780, 592));
    }

    #[test]
    fn flips_to_right_when_left_side_overflows() {
        let orb = rect(10, 100, 106, 196);
        let work = rect(0, 0, 1920, 1080);
        assert_eq!(panel_position(orb, work, 420, 600, 12), (118, 0));
    }

    #[test]
    fn clamps_to_work_area_when_panel_is_larger() {
        let orb = rect(10, 10, 74, 74);
        let work = rect(0, 0, 500, 400);
        assert_eq!(panel_position(orb, work, 800, 600, 12), (0, 0));
    }

    #[test]
    fn supports_negative_monitor_coordinates() {
        let orb = rect(-100, 800, -4, 900);
        let work = rect(-1920, -200, 0, 880);
        assert_eq!(panel_position(orb, work, 420, 600, 12), (-532, 280));
    }

    #[test]
    fn scales_panel_size_by_dpi() {
        assert_eq!(panel_size(96), (420, 600));
        assert_eq!(panel_size(120), (525, 750));
        assert_eq!(panel_size(144), (630, 900));
        assert_eq!(panel_size(192), (840, 1200));
    }

    #[test]
    fn clamps_absurd_dpi_to_baseline() {
        assert_eq!(scale(1, 420), 420);
        assert_eq!(scale(0, 44), 44);
    }

    #[test]
    fn min_panel_size_scales_with_dpi() {
        assert_eq!(min_panel_size(96), (360, 480));
        assert_eq!(min_panel_size(144), (540, 720));
    }

    #[test]
    fn converts_physical_panel_size_to_logical_pixels() {
        assert_eq!(unscale(96, 420), 420);
        assert_eq!(unscale(120, 525), 420);
        assert_eq!(unscale(144, 630), 420);
        assert!(unscale(0, 420) > 0);
    }

    #[test]
    fn clamps_saved_rect_into_work_area() {
        let work = rect(0, 0, 2560, 1600);
        let saved = rect(2500, 1500, 3130, 2400);
        assert_eq!(
            clamp_panel_rect(saved, work, 144),
            rect(1930, 700, 2560, 1600)
        );
    }

    #[test]
    fn enforces_min_and_max_panel_size() {
        let work = rect(0, 0, 2560, 1600);
        assert_eq!(
            clamp_panel_rect(rect(100, 100, 300, 300), work, 96),
            rect(100, 100, 460, 580)
        );
        assert_eq!(
            clamp_panel_rect(rect(2540, 1580, 2560, 1600), work, 96),
            rect(2200, 1120, 2560, 1600)
        );
        assert_eq!(
            clamp_panel_rect(rect(-100, -100, 5000, 5000), work, 96),
            rect(0, 0, 2560, 1600)
        );
        let tiny_work = rect(0, 0, 300, 400);
        assert_eq!(
            clamp_panel_rect(rect(10, 10, 20, 20), tiny_work, 96),
            rect(0, 0, 300, 400)
        );
    }
}
