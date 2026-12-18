//! 悬浮球几何与像素绘制（纯函数，无 Win32 依赖，便于单测）。
//!
//! 视觉基线来自 `frontend/design/screens/native.html` §04 与 `tokens.css`：
//! 64 逻辑 px 松石圆 + 白色双气泡（改版应用图标徽标），五种状态（静息/悬停/按下/拖动/展开）。
//! 窗口比可见圆大一圈透明边距，用来容纳 CSS box-shadow 与展开环；
//! 透明区域通过命中测试透传给下层窗口。

/// 悬浮球逻辑尺寸（96 DPI 下的可见圆直径）。
const ORB_LOGICAL: f32 = 64.0;
/// 透明边距（逻辑 px）：容纳 hover 阴影（offset 14 + blur 34）与展开环。
const ORB_PADDING_LOGICAL: f32 = 48.0;
/// 气泡 SVG 的 viewBox 边长与在球内的显示尺寸。
const SVG_VIEWBOX: f32 = 24.0;
const SVG_DRAW_LOGICAL: f32 = 58.0;
const SVG_INSET_LOGICAL: f32 = (ORB_LOGICAL - SVG_DRAW_LOGICAL) * 0.5;

/// 悬浮球状态；CSS 中 `drag` 与 `hover` 阴影相同，`pressed` 带 brightness(.96)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OrbState {
    #[default]
    Idle,
    Hover,
    Pressed,
    Dragging,
    Open,
}

pub(crate) fn pixel_size(dpi: u32) -> i32 {
    ((ORB_LOGICAL * dpi as f32 / 96.0).round() as i32).max(16)
}

/// 窗口四周透明边距（设备像素）。
pub(crate) fn window_padding(dpi: u32) -> i32 {
    ((ORB_PADDING_LOGICAL * dpi as f32 / 96.0).round() as i32).max(12)
}

/// 悬浮球窗口边长（可见圆 + 两侧透明边距）。
pub(crate) fn window_size(dpi: u32) -> i32 {
    pixel_size(dpi) + 2 * window_padding(dpi)
}

/// 命中测试：坐标相对窗口客户区左上角，命中区为可见圆（不含阴影透明边距）。
pub(crate) fn inside_orb(x: f32, y: f32, window: i32, visual: i32) -> bool {
    let center = window as f32 * 0.5;
    let radius = visual as f32 * 0.5;
    let dx = x - center;
    let dy = y - center;
    dx * dx + dy * dy <= radius * radius
}

/// 逐像素绘制悬浮球，输出预乘 BGRA（`UpdateLayeredWindow` 的 32bpp DIB 布局）。
/// `window` 为整个分层窗口边长，`visual` 为可见圆直径；`window` 与 `visual` 的
/// 中间差即透明边距。
pub(crate) fn paint(pixels: &mut [u32], window: i32, visual: i32, state: OrbState) {
    assert_eq!(
        pixels.len(),
        (window as usize) * (window as usize),
        "像素缓冲区长度必须等于 window_size * window_size"
    );
    let center = window as f32 * 0.5;
    let logical_scale = visual as f32 / ORB_LOGICAL;
    let (translate_y, scale) = state_transform(state);
    let subsamples = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    let sample_count = subsamples.len() as f32;
    for y in 0..window {
        for x in 0..window {
            let mut acc = Rgba::TRANSPARENT;
            for (offset_x, offset_y) in subsamples {
                let px = x as f32 + offset_x;
                let py = y as f32 + offset_y;
                // 逆变换回未平移/缩放的 64 逻辑 px 元素坐标系，再统一按 CSS 值着色。
                let local_x = (px - center) / (logical_scale * scale) + ORB_LOGICAL * 0.5;
                let local_y = (py - center - translate_y * logical_scale) / (logical_scale * scale)
                    + ORB_LOGICAL * 0.5;
                let sample = shade(local_x, local_y, state);
                acc.add(sample);
            }
            let alpha = ((acc.a / sample_count) * 255.0).round().clamp(0.0, 255.0) as u32;
            let channel = |value: f32| -> u32 {
                ((value / sample_count) * 255.0)
                    .round()
                    .clamp(0.0, alpha as f32) as u32
            };
            let red = channel(acc.r);
            let green = channel(acc.g);
            let blue = channel(acc.b);
            let index = (y * window + x) as usize;
            pixels[index] = (alpha << 24) | (red << 16) | (green << 8) | blue;
        }
    }
}

/// 预乘 RGBA（0..=1）。
#[derive(Clone, Copy, Default)]
struct Rgba {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Rgba {
    const TRANSPARENT: Rgba = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    fn add(&mut self, other: Rgba) {
        self.r += other.r;
        self.g += other.g;
        self.b += other.b;
        self.a += other.a;
    }
}

/// 以直通色 + 透明度把一层颜色 source-over 到预乘底色上。
fn source_over(dst: &mut Rgba, red: f32, green: f32, blue: f32, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let keep = 1.0 - alpha;
    dst.r = red / 255.0 * alpha + dst.r * keep;
    dst.g = green / 255.0 * alpha + dst.g * keep;
    dst.b = blue / 255.0 * alpha + dst.b * keep;
    dst.a = alpha + dst.a * keep;
}

/// 颜色 + 透明度（CSS `rgba(...)`）。
#[derive(Clone, Copy)]
struct Layer {
    offset_x: f32,
    offset_y: f32,
    blur: f32,
    spread: f32,
    color: [f32; 3],
    alpha: f32,
}

/// 内阴影（CSS `inset`）：投影孔洞向下/向上偏移，形成顶部高光或底部暗边。
#[derive(Clone, Copy)]
struct InsetShadow {
    offset_y: f32,
    blur: f32,
    color: [f32; 3],
    alpha: f32,
}

const CLEAR: [f32; 3] = [20.0, 35.0, 30.0];
const RING: [f32; 3] = [14.0, 124.0, 107.0];
const INSET_DARK: [f32; 3] = [9.0, 67.0, 57.0];
const WHITE: [f32; 3] = [255.0, 255.0, 255.0];

const BASE_SHADOWS: [Layer; 2] = [
    Layer {
        offset_x: 0.0,
        offset_y: 10.0,
        blur: 28.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.24,
    },
    Layer {
        offset_x: 0.0,
        offset_y: 2.0,
        blur: 5.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.12,
    },
];
const HOVER_SHADOWS: [Layer; 2] = [
    Layer {
        offset_x: 0.0,
        offset_y: 14.0,
        blur: 34.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.28,
    },
    Layer {
        offset_x: 0.0,
        offset_y: 3.0,
        blur: 6.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.14,
    },
];
const PRESSED_SHADOWS: [Layer; 2] = [
    Layer {
        offset_x: 0.0,
        offset_y: 4.0,
        blur: 12.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.20,
    },
    Layer {
        offset_x: 0.0,
        offset_y: 1.0,
        blur: 2.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.14,
    },
];
const OPEN_SHADOWS: [Layer; 3] = [
    Layer {
        offset_x: 0.0,
        offset_y: 0.0,
        blur: 0.0,
        spread: 4.0,
        color: RING,
        alpha: 0.10,
    },
    Layer {
        offset_x: 0.0,
        offset_y: 10.0,
        blur: 28.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.24,
    },
    Layer {
        offset_x: 0.0,
        offset_y: 2.0,
        blur: 5.0,
        spread: 0.0,
        color: CLEAR,
        alpha: 0.12,
    },
];

const BASE_INSETS: [InsetShadow; 2] = [
    InsetShadow {
        offset_y: 1.0,
        blur: 0.0,
        color: WHITE,
        alpha: 0.26,
    },
    InsetShadow {
        offset_y: -2.0,
        blur: 6.0,
        color: INSET_DARK,
        alpha: 0.16,
    },
];
const HOVER_INSETS: [InsetShadow; 1] = [InsetShadow {
    offset_y: 1.0,
    blur: 0.0,
    color: WHITE,
    alpha: 0.30,
}];
const PRESSED_INSETS: [InsetShadow; 1] = [InsetShadow {
    offset_y: -2.0,
    blur: 4.0,
    color: INSET_DARK,
    alpha: 0.20,
}];

fn outer_shadows(state: OrbState) -> &'static [Layer] {
    match state {
        OrbState::Idle => &BASE_SHADOWS,
        OrbState::Hover | OrbState::Dragging => &HOVER_SHADOWS,
        OrbState::Pressed => &PRESSED_SHADOWS,
        OrbState::Open => &OPEN_SHADOWS,
    }
}

fn inset_shadows(state: OrbState) -> &'static [InsetShadow] {
    match state {
        OrbState::Hover | OrbState::Dragging => &HOVER_INSETS,
        OrbState::Pressed => &PRESSED_INSETS,
        OrbState::Idle | OrbState::Open => &BASE_INSETS,
    }
}

/// CSS transform 的 translateY（逻辑 px）与缩放。
fn state_transform(state: OrbState) -> (f32, f32) {
    match state {
        OrbState::Idle => (0.0, 1.0),
        OrbState::Hover => (-2.0, 1.0),
        OrbState::Pressed => (1.0, 0.97),
        OrbState::Dragging => (0.0, 1.06),
        OrbState::Open => (-1.0, 1.0),
    }
}

fn shade(local_x: f32, local_y: f32, state: OrbState) -> Rgba {
    let mut out = Rgba::TRANSPARENT;
    // CSS 列表里第一个阴影在最上层，所以自底向上合成。
    for layer in outer_shadows(state).iter().rev() {
        let alpha = shadow_alpha(local_x, local_y, *layer);
        source_over(
            &mut out,
            layer.color[0],
            layer.color[1],
            layer.color[2],
            alpha,
        );
    }
    let dx = local_x - ORB_LOGICAL * 0.5;
    let dy = local_y - ORB_LOGICAL * 0.5;
    if dx * dx + dy * dy <= ORB_LOGICAL * 0.5 * ORB_LOGICAL * 0.5 {
        let brightness = if state == OrbState::Pressed {
            0.96
        } else {
            1.0
        };
        let (red, green, blue) = orb_fill(local_x, local_y, state);
        source_over(
            &mut out,
            red * brightness,
            green * brightness,
            blue * brightness,
            1.0,
        );
        if bubble_contains(local_x, local_y) {
            let white = 255.0 * brightness;
            source_over(&mut out, white, white, white, 1.0);
        }
        for inset in inset_shadows(state).iter().rev() {
            let alpha = inset_alpha(local_x, local_y, *inset);
            source_over(
                &mut out,
                inset.color[0],
                inset.color[1],
                inset.color[2],
                alpha,
            );
        }
    }
    out
}

/// 预乘阴影的覆盖率：圆盘高斯模糊 = 到圆边有符号距离的正态分布。
fn shadow_alpha(local_x: f32, local_y: f32, layer: Layer) -> f32 {
    let center_x = ORB_LOGICAL * 0.5 + layer.offset_x;
    let center_y = ORB_LOGICAL * 0.5 + layer.offset_y;
    let dx = local_x - center_x;
    let dy = local_y - center_y;
    let distance = (dx * dx + dy * dy).sqrt() - (ORB_LOGICAL * 0.5 + layer.spread);
    let coverage = if layer.blur <= 0.0 {
        if distance <= 0.0 {
            1.0
        } else {
            0.0
        }
    } else {
        norm_cdf(-distance / (layer.blur * 0.5))
    };
    layer.alpha * coverage
}

fn inset_alpha(local_x: f32, local_y: f32, inset: InsetShadow) -> f32 {
    let center_x = ORB_LOGICAL * 0.5;
    let center_y = ORB_LOGICAL * 0.5 + inset.offset_y;
    let dx = local_x - center_x;
    let dy = local_y - center_y;
    let distance = (dx * dx + dy * dy).sqrt() - ORB_LOGICAL * 0.5;
    let coverage = if inset.blur <= 0.0 {
        if distance > 0.0 {
            1.0
        } else {
            0.0
        }
    } else {
        norm_cdf(distance / (inset.blur * 0.5))
    };
    inset.alpha * coverage
}

/// `radial-gradient(120% 120% at 32% 24%, #1A927E 0%, #0E7C6B 48%, #0A6255 100%)`
/// 以及拖动态的 `--orb-fill-drag`（中段 50%，首色略亮）。
fn orb_fill(local_x: f32, local_y: f32, state: OrbState) -> (f32, f32, f32) {
    let center_x = ORB_LOGICAL * 0.32;
    let center_y = ORB_LOGICAL * 0.24;
    let radius = ORB_LOGICAL * 1.2;
    let dx = (local_x - center_x) / radius;
    let dy = (local_y - center_y) / radius;
    let t = (dx * dx + dy * dy).sqrt().min(1.0);
    let (start, mid_stop) = if state == OrbState::Dragging {
        ([28.0, 154.0, 133.0], 0.50)
    } else {
        ([26.0, 146.0, 126.0], 0.48)
    };
    let end = [10.0, 98.0, 85.0];
    let middle = [14.0, 124.0, 107.0];
    if t <= mid_stop {
        lerp_color(start, middle, t / mid_stop)
    } else {
        lerp_color(middle, end, (t - mid_stop) / (1.0 - mid_stop))
    }
}

fn lerp_color(from: [f32; 3], to: [f32; 3], factor: f32) -> (f32, f32, f32) {
    (
        from[0] + (to[0] - from[0]) * factor,
        from[1] + (to[1] - from[1]) * factor,
        from[2] + (to[2] - from[2]) * factor,
    )
}

/// 双气泡徽标（viewBox 24×24，绘制 58 逻辑 px 居中）：右上小气泡 + 左下主气泡，
/// 主气泡外扩 1.12 倍作为松石色分隔缝。几何与 `scripts/gen_icon.py` 的
/// double-bubble 变体一致（小气泡 transform(15.0, 2.2, 0.40)，主气泡
/// transform(2.8, 7.6, 0.80) 再按质心外扩 1.12）。
fn bubble_contains(local_x: f32, local_y: f32) -> bool {
    const SMALL: [(f32, f32); 7] = [
        (15.0, 2.2),
        (21.4, 2.2),
        (21.4, 7.2),
        (17.96, 7.2),
        (16.2, 8.8),
        (16.2, 7.2),
        (15.0, 7.2),
    ];
    const FRONT: [(f32, f32); 7] = [
        (2.8, 7.6),
        (15.6, 7.6),
        (15.6, 17.6),
        (8.72, 17.6),
        (5.2, 20.8),
        (5.2, 17.6),
        (2.8, 17.6),
    ];
    const FRONT_EXPANDED: [(f32, f32); 7] = [
        (2.177, 6.825),
        (16.513, 6.825),
        (16.513, 18.025),
        (8.808, 18.025),
        (4.865, 21.609),
        (4.865, 18.025),
        (2.177, 18.025),
    ];
    let scale = SVG_DRAW_LOGICAL / SVG_VIEWBOX;
    let vx = (local_x - SVG_INSET_LOGICAL) / scale;
    let vy = (local_y - SVG_INSET_LOGICAL) / scale;
    point_in_polygon(vx, vy, &FRONT)
        || (point_in_polygon(vx, vy, &SMALL) && !point_in_polygon(vx, vy, &FRONT_EXPANDED))
}

fn point_in_polygon(x: f32, y: f32, points: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut previous = points[points.len() - 1];
    for &current in points {
        let crosses = (current.1 > y) != (previous.1 > y)
            && x < (previous.0 - current.0) * (y - current.1) / (previous.1 - current.1)
                + current.0;
        if crosses {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

/// 标准正态分布 CDF（误差函数近似）。
fn norm_cdf(x: f32) -> f32 {
    0.5 * (1.0 + erf(x * std::f32::consts::FRAC_1_SQRT_2))
}

/// Abramowitz & Stegun 7.1.26，最大误差约 1.5e-7。
fn erf(x: f32) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let poly = ((((1.061_405_4 * t - 1.453_152_1) * t + 1.421_413_8) * t - 0.284_496_72) * t
        + 0.254_829_6)
        * t;
    sign * (1.0 - poly * (-x * x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint_buffer(window: i32, visual: i32, state: OrbState) -> Vec<u32> {
        let mut pixels = vec![0u32; (window * window) as usize];
        paint(&mut pixels, window, visual, state);
        pixels
    }

    fn channel(pixel: u32, shift: u32) -> u32 {
        (pixel >> shift) & 0xff
    }

    #[test]
    fn pixel_size_scales_with_dpi_and_has_floor() {
        assert_eq!(pixel_size(96), 64);
        assert_eq!(pixel_size(144), 96);
        assert_eq!(pixel_size(72), 48);
        assert_eq!(pixel_size(0), 16);
    }

    #[test]
    fn window_pads_visual_circle_for_shadows() {
        assert_eq!(window_padding(96), 48);
        assert_eq!(window_size(96), 160);
        assert_eq!(window_padding(144), 72);
        assert_eq!(window_size(144), 240);
    }

    #[test]
    fn hit_test_covers_visual_circle_only() {
        let window = window_size(96);
        let visual = pixel_size(96);
        assert!(inside_orb(80.0, 80.0, window, visual));
        assert!(inside_orb(80.0, 49.0, window, visual));
        assert!(!inside_orb(80.0, 40.0, window, visual));
        assert!(!inside_orb(0.0, 0.0, window, visual));
    }

    #[test]
    fn paint_has_transparent_corner_premultiplied_alpha_and_turquoise_fill() {
        let window = window_size(96);
        let visual = pixel_size(96);
        for state in [
            OrbState::Idle,
            OrbState::Hover,
            OrbState::Pressed,
            OrbState::Dragging,
            OrbState::Open,
        ] {
            let pixels = paint_buffer(window, visual, state);
            assert_eq!(pixels[0] >> 24, 0, "{state:?} corner must be transparent");
            let center = pixels[(80 * window + 80) as usize];
            assert_eq!(center >> 24, 255, "{state:?} center must be opaque");
            for &pixel in &pixels {
                let alpha = pixel >> 24;
                let red = (pixel >> 16) & 0xff;
                let green = (pixel >> 8) & 0xff;
                let blue = pixel & 0xff;
                assert!(red <= alpha && green <= alpha && blue <= alpha);
            }
        }
        let idle = paint_buffer(window, visual, OrbState::Idle);
        // 圆内、气泡下方的一点，用于取松石底色（圆心被白色气泡覆盖）。
        let center = idle[(102 * window + 80) as usize];
        let (red, green, blue) = (channel(center, 16), channel(center, 8), channel(center, 0));
        assert!(
            green > blue && blue > red,
            "松石色应为 g > b > r: {red},{green},{blue}"
        );
    }

    #[test]
    fn bubble_is_white_and_pressed_is_darker() {
        let window = window_size(96);
        let visual = pixel_size(96);
        let idle = paint_buffer(window, visual, OrbState::Idle);
        let pressed = paint_buffer(window, visual, OrbState::Pressed);
        let bubble = (75 * window + 80) as usize;
        assert_eq!(idle[bubble], 0xffff_ffff);
        let pressed_red = channel(pressed[bubble], 16);
        assert!(
            (240..250).contains(&pressed_red),
            "pressed red={pressed_red}"
        );
        // 右上小气泡也应为白色，且与主气泡之间留有松石色分隔缝。
        let small_bubble = (60 * window + 94) as usize;
        assert_eq!(idle[small_bubble], 0xffff_ffff);
        let gap = (68 * window + 90) as usize;
        let (red, green, blue) = (
            channel(idle[gap], 16),
            channel(idle[gap], 8),
            channel(idle[gap], 0),
        );
        assert!(
            green > blue && blue > red,
            "分隔缝应为松石色: {red},{green},{blue}"
        );
    }

    #[test]
    fn states_have_distinct_transforms_shadows_and_ring() {
        let window = window_size(96);
        let visual = pixel_size(96);
        let idle = paint_buffer(window, visual, OrbState::Idle);
        let hover = paint_buffer(window, visual, OrbState::Hover);
        let pressed = paint_buffer(window, visual, OrbState::Pressed);
        let drag = paint_buffer(window, visual, OrbState::Dragging);
        let open = paint_buffer(window, visual, OrbState::Open);
        assert_ne!(idle, hover);
        assert_ne!(idle, pressed);
        assert_ne!(idle, drag);
        assert_ne!(idle, open);
        // 悬停上移 2px：原圆顶上方一像素由阴影变为不透明球体。
        let top = (47 * window + 80) as usize;
        assert!(idle[top] >> 24 < 128);
        assert_eq!(hover[top] >> 24, 255);
        // 拖动填充更亮（取气泡左下方、圆内的一点）。
        let drag_center = drag[(94 * window + 62) as usize];
        let idle_center = idle[(94 * window + 62) as usize];
        assert!(channel(drag_center, 8) > channel(idle_center, 8));
        // 展开环在圆外 3px 处带松石色。
        let ring = (45 * window + 80) as usize;
        assert!(channel(open[ring], 8) > channel(idle[ring], 8) + 10);
    }

    #[test]
    fn paint_rejects_mismatched_buffer() {
        let mut pixels = vec![0u32; 10];
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            paint(&mut pixels, 4, 4, OrbState::Idle);
        }));
        assert!(result.is_err());
    }
}
