/// 悬浮球逻辑尺寸（96 DPI 下的像素数）。
const ORB_LOGICAL: f32 = 64.0;

pub(crate) fn pixel_size(dpi: u32) -> i32 {
    ((ORB_LOGICAL * dpi as f32 / 96.0).round() as i32).max(16)
}

/// 逐像素画悬浮球：外圈是蓝色渐变圆 + 白色聊天气泡 + 三个蓝点，2x2 采样抗锯齿。
pub(crate) fn paint(pixels: &mut [u32], size: i32) {
    assert_eq!(
        pixels.len(),
        (size as usize) * (size as usize),
        "像素缓冲区长度必须等于 size * size"
    );
    let scale = size as f32;
    let subsamples = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    for y in 0..size {
        for x in 0..size {
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut covered = 0.0f32;
            for (offset_x, offset_y) in subsamples {
                let px = x as f32 + offset_x;
                let py = y as f32 + offset_y;
                if !inside_circle(px, py, scale) {
                    continue;
                }
                let (mut red, mut green, mut blue) = gradient(px, py, scale);
                if inside_bubble(px, py, scale) {
                    if inside_dot(px, py, scale) {
                        (red, green, blue) = (29.0, 78.0, 216.0);
                    } else {
                        (red, green, blue) = (255.0, 255.0, 252.0);
                    }
                }
                sum_r += red;
                sum_g += green;
                sum_b += blue;
                covered += 1.0;
            }
            let index = (y * size + x) as usize;
            if covered == 0.0 {
                pixels[index] = 0;
                continue;
            }
            let alpha = covered / 4.0;
            let premultiply = |channel: f32| -> u32 {
                ((channel / covered) * alpha).round().clamp(0.0, 255.0) as u32
            };
            let red = premultiply(sum_r);
            let green = premultiply(sum_g);
            let blue = premultiply(sum_b);
            let alpha_u8 = (alpha * 255.0).round() as u32;
            pixels[index] = (alpha_u8 << 24) | (red << 16) | (green << 8) | blue;
        }
    }
}

pub(crate) fn inside_circle(x: f32, y: f32, size: f32) -> bool {
    let center = size * 0.5;
    let radius = size * 0.46;
    let dx = x - center;
    let dy = y - center;
    dx * dx + dy * dy <= radius * radius
}

fn gradient(x: f32, y: f32, size: f32) -> (f32, f32, f32) {
    let t = (((x + y) / size - 0.35) / 0.85).clamp(0.0, 1.0);
    let mix = |top: f32, bottom: f32| top + (bottom - top) * t;
    (mix(96.0, 37.0), mix(165.0, 99.0), mix(250.0, 235.0))
}

fn inside_bubble(x: f32, y: f32, size: f32) -> bool {
    let center_x = size * 0.5;
    let center_y = size * 0.455;
    let half_width = size * 0.215;
    let half_height = size * 0.145;
    let radius = size * 0.085;
    let qx = (x - center_x).abs() - (half_width - radius);
    let qy = (y - center_y).abs() - (half_height - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
    if outside <= 0.0 {
        return true;
    }
    let tail = [(0.365, 0.585), (0.345, 0.705), (0.485, 0.605)];
    point_in_triangle(x / size, y / size, tail)
}

fn point_in_triangle(x: f32, y: f32, points: [(f32, f32); 3]) -> bool {
    let sign = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        (a.0 - c.0) * (b.1 - c.1) - (b.0 - c.0) * (a.1 - c.1)
    };
    let d1 = sign((x, y), points[0], points[1]);
    let d2 = sign((x, y), points[1], points[2]);
    let d3 = sign((x, y), points[2], points[0]);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

fn inside_dot(x: f32, y: f32, size: f32) -> bool {
    let center_y = size * 0.455;
    let radius = size * 0.027;
    [0.405f32, 0.5, 0.595].iter().any(|column| {
        let dx = x - column * size;
        let dy = y - center_y;
        dx * dx + dy * dy <= radius * radius
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_size_scales_with_dpi_and_has_floor() {
        assert_eq!(pixel_size(96), 64);
        assert_eq!(pixel_size(144), 96);
        assert_eq!(pixel_size(72), 48);
        assert_eq!(pixel_size(0), 16);
    }

    #[test]
    fn circle_and_bubble_geometry() {
        let size = 64.0;
        assert!(inside_circle(size * 0.5, size * 0.5, size));
        assert!(!inside_circle(0.0, 0.0, size));
        assert!(inside_bubble(size * 0.5, size * 0.455, size));
        assert!(inside_dot(size * 0.5, size * 0.455, size));
        assert!(!inside_bubble(0.0, 0.0, size));
    }

    #[test]
    fn paint_has_transparent_corner_and_premultiplied_alpha() {
        let size = 64;
        let mut pixels = vec![0u32; (size * size) as usize];
        paint(&mut pixels, size);
        assert_eq!(pixels[0] >> 24, 0);
        let center = pixels[(32 * size + 32) as usize];
        assert_eq!(center >> 24, 255);
        for &pixel in &pixels {
            let alpha = pixel >> 24;
            let red = (pixel >> 16) & 0xff;
            let green = (pixel >> 8) & 0xff;
            let blue = pixel & 0xff;
            assert!(red <= alpha && green <= alpha && blue <= alpha);
        }
    }

    #[test]
    #[should_panic(expected = "像素缓冲区长度必须等于 size * size")]
    fn paint_rejects_mismatched_buffer() {
        let mut pixels = vec![0u32; 10];
        paint(&mut pixels, 4);
    }
}
