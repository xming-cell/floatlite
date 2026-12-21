//! 截图抓屏：GDI BitBlt（保留 CAPTUREBLT）、DIB 转换、剪贴板写入与耗时日志。
use std::ffi::c_void;
use std::ptr;
use std::time::Instant;

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HGDIOBJ,
    ROP_CODE, SRCCOPY,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::imaging::MAX_IMAGE_SIDE;

const CF_DIB: u32 = 8;

/// 截屏得到的整块屏幕像素：BGRA、自上而下、stride = width * 4。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CapturedImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgra: Vec<u8>,
    pub(crate) origin_x: i32,
    pub(crate) origin_y: i32,
}

impl CapturedImage {
    /// 按图片内坐标裁剪；越界会被夹到图片范围内。
    pub(crate) fn crop(&self, x: i32, y: i32, width: i32, height: i32) -> Option<CapturedImage> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let x0 = x.max(0).min(self.width as i32);
        let y0 = y.max(0).min(self.height as i32);
        let x1 = (x + width).max(0).min(self.width as i32);
        let y1 = (y + height).max(0).min(self.height as i32);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut bgra = Vec::with_capacity(cw * ch * 4);
        for row in y0 as usize..y1 as usize {
            let start = (row * self.width as usize + x0 as usize) * 4;
            bgra.extend_from_slice(&self.bgra[start..start + cw * 4]);
        }
        Some(CapturedImage {
            width: cw as u32,
            height: ch as u32,
            bgra,
            origin_x: self.origin_x + x0,
            origin_y: self.origin_y + y0,
        })
    }
}

/// 抓取整个虚拟屏幕（多显示器时为所有屏幕的并集）。调用方需已设置 DPI 感知。
pub(crate) fn capture_screen() -> Result<CapturedImage, String> {
    unsafe {
        let origin_x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let origin_y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if width <= 0 || height <= 0 {
            return Err("无法读取屏幕尺寸".to_string());
        }
        if width as u32 > MAX_IMAGE_SIDE || height as u32 > MAX_IMAGE_SIDE {
            return Err("屏幕尺寸超过图片上限".to_string());
        }
        let screen_dc = GetDC(None);
        let memory_dc = CreateCompatibleDC(Some(screen_dc));
        let mut bits: *mut c_void = ptr::null_mut();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bitmap =
            match CreateDIBSection(Some(memory_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(err) => {
                    let _ = DeleteDC(memory_dc);
                    ReleaseDC(None, screen_dc);
                    return Err(format!("截屏失败：{err}"));
                }
            };
        let previous = SelectObject(memory_dc, HGDIOBJ(bitmap.0));
        let blit_started = Instant::now();
        let result = BitBlt(
            memory_dc,
            0,
            0,
            width,
            height,
            Some(screen_dc),
            origin_x,
            origin_y,
            ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
        );
        let blit_ms = blit_started.elapsed().as_millis();
        let copy_started = Instant::now();
        let captured = if result.is_ok() && !bits.is_null() {
            let len = width as usize * height as usize * 4;
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
            log::info!(
                "capture: bitblt {} ms, copy {} ms",
                blit_ms,
                copy_started.elapsed().as_millis()
            );
            Ok(CapturedImage {
                width: width as u32,
                height: height as u32,
                bgra: pixels,
                origin_x,
                origin_y,
            })
        } else {
            Err(format!(
                "截屏失败：{}",
                result.err().map(|e| e.to_string()).unwrap_or_default()
            ))
        };
        SelectObject(memory_dc, previous);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory_dc);
        ReleaseDC(None, screen_dc);
        captured
    }
}

/// 把图片以 CF_DIB 写入剪贴板。
pub(crate) fn copy_to_clipboard(owner: HWND, image: &CapturedImage) -> Result<(), String> {
    let width = image.width as usize;
    let height = image.height as usize;
    if width == 0 || height == 0 || image.bgra.len() != width * height * 4 {
        return Err("图片数据无效".to_string());
    }
    let pixel_bytes = width * height * 4;
    let mut dib = Vec::with_capacity(40 + pixel_bytes);
    let header = BITMAPINFOHEADER {
        biSize: 40,
        biWidth: image.width as i32,
        biHeight: image.height as i32,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: pixel_bytes as u32,
        ..Default::default()
    };
    let header_bytes = unsafe {
        std::slice::from_raw_parts(
            (&header as *const BITMAPINFOHEADER).cast::<u8>(),
            std::mem::size_of::<BITMAPINFOHEADER>(),
        )
    };
    dib.extend_from_slice(header_bytes);
    for row in (0..height).rev() {
        let start = row * width * 4;
        dib.extend_from_slice(&image.bgra[start..start + width * 4]);
    }
    unsafe {
        OpenClipboard(Some(owner)).map_err(|err| format!("复制失败：{err}"))?;
        let result = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|err| format!("复制失败：{err}"))?;
            let handle =
                GlobalAlloc(GMEM_MOVEABLE, dib.len()).map_err(|err| format!("复制失败：{err}"))?;
            let target = GlobalLock(handle);
            if target.is_null() {
                return Err("复制失败：无法分配剪贴板内存".to_string());
            }
            ptr::copy_nonoverlapping(dib.as_ptr(), target.cast::<u8>(), dib.len());
            let _ = GlobalUnlock(handle);
            SetClipboardData(CF_DIB, Some(HANDLE(handle.0)))
                .map_err(|err| format!("复制失败：{err}"))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CapturedImage {
        CapturedImage {
            width: 3,
            height: 2,
            bgra: vec![
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
                24,
            ],
            origin_x: 10,
            origin_y: 20,
        }
    }

    #[test]
    fn crops_with_origin_and_clamps() {
        let image = sample();
        let cropped = image.crop(1, 1, 5, 5).unwrap();
        assert_eq!((cropped.width, cropped.height), (2, 1));
        assert_eq!((cropped.origin_x, cropped.origin_y), (11, 21));
        assert_eq!(cropped.bgra, vec![17, 18, 19, 20, 21, 22, 23, 24]);
        assert!(image.crop(0, 0, 0, 1).is_none());
        assert!(image.crop(10, 10, 2, 2).is_none());
    }
}
