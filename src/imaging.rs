//! 图片规范化：解码/缩放/PNG 编码、160px 缩略图 data URL、16MB 与最长边限制。
use base64::Engine as _;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder as _, ImageFormat, RgbaImage};

use crate::ai::history::MAX_IMAGE_DIMENSION;

/// 用户上传图片文件的大小上限（与 SPEC 的 16MB 一致）。
pub(crate) const MAX_UPLOAD_BYTES: u64 = 16 * 1024 * 1024;
/// 图片最长边上限（像素）。
pub(crate) const MAX_IMAGE_SIDE: u32 = MAX_IMAGE_DIMENSION;
/// 待发缩略图与历史缩略图的最长边（像素）。
const THUMBNAIL_SIDE: u32 = 160;

/// 规范化后的图片：PNG 原图 + 尺寸 + 小缩略图 data URL。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EncodedImage {
    pub(crate) png: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) thumbnail: String,
}

/// 把截屏得到的 BGRA 像素（自上而下，stride = width * 4）编码成 PNG；不做缩放。
pub(crate) fn encode_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<EncodedImage, String> {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || bgra.len() != expected {
        return Err("截图数据无效".to_string());
    }
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(format!("图片尺寸超过上限 {} 像素", MAX_IMAGE_SIDE));
    }
    let mut rgba = Vec::with_capacity(expected);
    for pixel in bgra.as_chunks::<4>().0 {
        rgba.push(pixel[2]);
        rgba.push(pixel[1]);
        rgba.push(pixel[0]);
        rgba.push(255);
    }
    match RgbaImage::from_raw(width, height, rgba) {
        Some(image) => encode_rgba(image),
        None => Err("截图数据无效".to_string()),
    }
}

/// 解码用户选择的本地图片（PNG/JPG/WebP/BMP），统一转成 PNG 并生成缩略图。
pub(crate) fn decode_upload(bytes: &[u8]) -> Result<EncodedImage, String> {
    if bytes.is_empty() {
        return Err("图片文件为空".to_string());
    }
    if bytes.len() as u64 > MAX_UPLOAD_BYTES {
        return Err("图片不能超过 16MB".to_string());
    }
    let format = image::guess_format(bytes).map_err(|_| "无法识别图片格式".to_string())?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Bmp
    ) {
        return Err("仅支持 PNG、JPG、WebP、BMP 图片".to_string());
    }
    let decoded = image::load_from_memory_with_format(bytes, format)
        .map_err(|_| "图片解码失败".to_string())?;
    let image = decoded.to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("图片尺寸无效".to_string());
    }
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(format!("图片尺寸超过上限 {} 像素", MAX_IMAGE_SIDE));
    }
    encode_rgba(image)
}

fn encode_rgba(image: RgbaImage) -> Result<EncodedImage, String> {
    let (width, height) = image.dimensions();
    let png = encode_png(&image)?;
    let (thumb_w, thumb_h) = thumbnail_size(width, height);
    let thumb = image::imageops::thumbnail(&image, thumb_w, thumb_h);
    let thumb_png = encode_png(&thumb)?;
    Ok(EncodedImage {
        png,
        width,
        height,
        thumbnail: data_url(&thumb_png),
    })
}

/// 把预览用的 PNG 解码为自上而下的 BGRA 像素，供剪贴板 `CF_DIB` 使用。
///
/// `CF_DIB`（BI_RGB）会忽略 alpha，因此先把透明像素合成到白底，再统一写 alpha 255。
pub(crate) fn decode_png_bgra(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if bytes.is_empty() {
        return Err("图片数据为空".to_string());
    }
    let decoded = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|_| "图片解码失败".to_string())?;
    let image = decoded.to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("图片尺寸无效".to_string());
    }
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(format!("图片尺寸超过上限 {} 像素", MAX_IMAGE_SIDE));
    }
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    for pixel in image.as_raw().as_chunks::<4>().0 {
        let alpha = u32::from(pixel[3]);
        let blend = |channel: u8| -> u8 {
            ((u32::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8
        };
        bgra.push(blend(pixel[2]));
        bgra.push(blend(pixel[1]));
        bgra.push(blend(pixel[0]));
        bgra.push(255);
    }
    Ok((width, height, bgra))
}

fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let (width, height) = image.dimensions();
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Up)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgba8)
        .map_err(|err| format!("图片编码失败：{err}"))?;
    Ok(out)
}

fn thumbnail_size(width: u32, height: u32) -> (u32, u32) {
    if width >= height {
        let h = ((u64::from(height) * u64::from(THUMBNAIL_SIDE)) / u64::from(width)).max(1);
        (THUMBNAIL_SIDE.min(width), (h as u32).min(height))
    } else {
        let w = ((u64::from(width) * u64::from(THUMBNAIL_SIDE)) / u64::from(height)).max(1);
        ((w as u32).min(width), THUMBNAIL_SIDE.min(height))
    }
}

/// 把 PNG 字节包装成 data URL（仅当次会话与历史缩略图使用）。
pub(crate) fn data_url(png: &[u8]) -> String {
    let mut text = String::from("data:image/png;base64,");
    text.push_str(&base64_encode(png));
    text
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub(crate) fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| "图片数据无效".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_bgra_and_thumbnail() {
        let image = encode_bgra(4, 2, &[10u8; 4 * 2 * 4]).unwrap();
        assert_eq!((image.width, image.height), (4, 2));
        assert!(image.thumbnail.starts_with("data:image/png;base64,"));
        assert!(decode_upload(&image.png).is_ok());
    }

    #[test]
    fn thumbnail_fits_long_side_and_keeps_aspect() {
        assert_eq!(thumbnail_size(1920, 1080), (160, 90));
        assert_eq!(thumbnail_size(100, 300), (53, 160));
        assert_eq!(thumbnail_size(10, 10), (10, 10));
    }

    #[test]
    fn rejects_bad_uploads() {
        assert!(decode_upload(&[]).is_err());
        assert!(decode_upload(b"not an image").is_err());
        let mut png = Vec::new();
        RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        assert!(decode_upload(&png).is_ok());
    }

    #[test]
    fn decodes_png_to_bgra_for_clipboard() {
        let image = encode_bgra(2, 1, &[10, 20, 30, 255, 40, 50, 60, 255]).unwrap();
        let (width, height, bgra) = decode_png_bgra(&image.png).unwrap();
        assert_eq!((width, height), (2, 1));
        assert_eq!(bgra, vec![10, 20, 30, 255, 40, 50, 60, 255]);
        assert!(decode_png_bgra(b"not a png").is_err());
        assert!(decode_png_bgra(&[]).is_err());
    }

    #[test]
    fn composites_transparent_pixels_on_white_for_clipboard() {
        let mut png = Vec::new();
        RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 0]))
            .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let (_, _, bgra) = decode_png_bgra(&png).unwrap();
        assert_eq!(bgra, vec![255, 255, 255, 255]);
    }
}
