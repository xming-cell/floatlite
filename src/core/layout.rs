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

/// 把逻辑像素按 DPI 缩放；96 DPI 视为基线。
pub(crate) fn scale(dpi: u32, logical: i32) -> i32 {
    let dpi = i64::from(dpi.max(96));
    ((i64::from(logical) * dpi + 48) / 96) as i32
}

/// 面板逻辑尺寸 420x600，按 DPI 换算成物理像素。
pub(crate) fn panel_size(dpi: u32) -> (i32, i32) {
    (scale(dpi, PANEL_WIDTH), scale(dpi, PANEL_HEIGHT))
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
}
