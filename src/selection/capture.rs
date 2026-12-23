//! 只用 UI Automation 读取当前选区；不访问剪贴板，不写日志中的文本。
use std::thread;

use windows::core::IUnknown;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextRange, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
    TextUnit_Line, TextUnit_Paragraph, UIA_TextPatternId,
};

use crate::core::layout::Rect;
use crate::core::selection::{ContextMode, ContextSnippet, MAX_SELECTION_CHARS};
use crate::core::selection_cards::{clamp_after, clamp_before};
use crate::events::{push_event_wake, Event};
use crate::selection::{CaptureOutcome, SelectionSnapshot, SelectionWorkerEvent};

const MAX_PARENTS: usize = 6;

/// 在短命工作线程里读取选区；钩子回调和主线程都不做 UIA 重活。
pub(crate) fn spawn_capture(seq: u64, point: POINT, mode: ContextMode, main_thread: u32) {
    let spawned = thread::Builder::new()
        .name("selection-uia".to_string())
        .spawn(move || {
            let outcome = capture_at(point, mode);
            log_capture(&outcome);
            push_event_wake(
                Event::SelectionWorker(SelectionWorkerEvent::Captured { seq, outcome }),
                main_thread,
            );
        });
    if spawned.is_err() {
        log::warn!("selection: 无法创建选区捕获线程");
        push_event_wake(
            Event::SelectionWorker(SelectionWorkerEvent::Captured {
                seq,
                outcome: CaptureOutcome::Failed("无法创建选区捕获线程".to_string()),
            }),
            main_thread,
        );
    }
}

/// 在短命线程里核对焦点元素的选区是否仍是划词时那一段；不记录文本，不读剪贴板。
pub(crate) fn spawn_selection_check(seq: u64, expected: String, main_thread: u32) {
    let spawned = thread::Builder::new()
        .name("selection-check".to_string())
        .spawn(move || {
            let present = check_selection_text(&expected);
            push_event_wake(
                Event::SelectionWorker(SelectionWorkerEvent::SelectionCheck { seq, present }),
                main_thread,
            );
        });
    if spawned.is_err() {
        push_event_wake(
            Event::SelectionWorker(SelectionWorkerEvent::SelectionCheck { seq, present: None }),
            main_thread,
        );
    }
}

fn check_selection_text(expected: &str) -> Option<bool> {
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if init.is_err() {
        return None;
    }
    let _guard = ComGuard;
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None::<&IUnknown>, CLSCTX_INPROC_SERVER) }
            .ok()?;
    let current = read_focused_selection_text(&automation)?;
    Some(selection_text_matches(expected, &current))
}

fn read_focused_selection_text(automation: &IUIAutomation) -> Option<String> {
    let mut element = unsafe { automation.GetFocusedElement() }.ok()?;
    let walker = unsafe { automation.ControlViewWalker() }.ok();
    for _ in 0..MAX_PARENTS {
        if let Ok(pattern) =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
        {
            return selection_text(&pattern);
        }
        element = walker
            .as_ref()
            .and_then(|walker| unsafe { walker.GetParentElement(&element) }.ok())?;
    }
    None
}

fn selection_text(pattern: &IUIAutomationTextPattern) -> Option<String> {
    let selection = unsafe { pattern.GetSelection() }.ok()?;
    let count = unsafe { selection.Length() }.ok()?;
    let mut text = String::new();
    for index in 0..count.max(0) {
        let range = unsafe { selection.GetElement(index) }.ok()?;
        let raw = unsafe { range.GetText(-1) }.ok()?;
        let piece = raw.display().to_string();
        if !piece.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&piece);
        }
    }
    Some(text)
}

fn selection_text_matches(expected: &str, current: &str) -> bool {
    normalize_selection_text(expected) == normalize_selection_text(current)
}

fn normalize_selection_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string()
}

fn log_capture(outcome: &CaptureOutcome) {
    match outcome {
        CaptureOutcome::Captured(snapshot) => {
            log::info!(
                "selection: captured chars={} context_before={} context_after={}",
                snapshot.text.chars().count(),
                snapshot.context.before.chars().count(),
                snapshot.context.after.chars().count()
            );
        }
        CaptureOutcome::TooLong { chars, .. } => {
            log::info!("selection: captured too long chars={chars}");
        }
        CaptureOutcome::Empty => log::debug!("selection: no selected text"),
        CaptureOutcome::Failed(_) => log::debug!("selection: capture unavailable"),
    }
}

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn capture_at(point: POINT, mode: ContextMode) -> CaptureOutcome {
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if init.is_err() {
        return CaptureOutcome::Failed("无法初始化 UI Automation".to_string());
    }
    let _guard = ComGuard;
    let automation: IUIAutomation = match unsafe {
        CoCreateInstance(&CUIAutomation, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
    } {
        Ok(automation) => automation,
        Err(_) => return CaptureOutcome::Failed("无法创建 UI Automation".to_string()),
    };

    let mut candidates: Vec<IUIAutomationElement> = Vec::new();
    if let Ok(element) = unsafe { automation.ElementFromPoint(point) } {
        candidates.push(element);
    }
    if let Ok(element) = unsafe { automation.GetFocusedElement() } {
        // 焦点元素只作为补充：点击位置必须落在它的范围内，避免在应用的非文本区域
        // 点击时把编辑框里残留的旧选区误当成新选区。
        if point_in_element(point, &element) {
            candidates.push(element);
        }
    }
    let walker = unsafe { automation.ControlViewWalker() }.ok();

    for start in candidates {
        let mut element = Some(start);
        for _ in 0..MAX_PARENTS {
            let Some(current) = element else { break };
            if let Ok(pattern) = unsafe {
                current.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            } {
                match read_pattern(&pattern, point, mode) {
                    ReadResult::Selection(outcome) => return outcome,
                    ReadResult::Empty => {}
                }
            }
            element = walker
                .as_ref()
                .and_then(|walker| unsafe { walker.GetParentElement(&current) }.ok());
        }
    }
    CaptureOutcome::Empty
}

enum ReadResult {
    Selection(CaptureOutcome),
    Empty,
}

fn read_pattern(pattern: &IUIAutomationTextPattern, point: POINT, mode: ContextMode) -> ReadResult {
    let Ok(selection) = (unsafe { pattern.GetSelection() }) else {
        return ReadResult::Empty;
    };
    let Ok(count) = (unsafe { selection.Length() }) else {
        return ReadResult::Empty;
    };
    let mut text = String::new();
    let mut bounds: Option<Rect> = None;
    let mut context = ContextSnippet::default();
    let mut context_taken = false;
    for index in 0..count.max(0) {
        let Ok(range) = (unsafe { selection.GetElement(index) }) else {
            continue;
        };
        let Ok(raw) = (unsafe { range.GetText(-1) }) else {
            continue;
        };
        let piece = raw.display().to_string();
        if !piece.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&piece);
        }
        if let Some(range_bounds) = range_bounds(&range) {
            bounds = Some(match bounds {
                Some(current) => union(current, range_bounds),
                None => range_bounds,
            });
        }
        if mode == ContextMode::Smart && !context_taken && !piece.trim().is_empty() {
            context = smart_context(&range);
            context_taken = true;
        }
    }
    if text.trim().is_empty() {
        return ReadResult::Empty;
    }
    // 保留选区原文（含首尾空白/换行），复制与 AI 请求都使用同一份文本。
    let anchor = bounds.unwrap_or_else(|| fallback_anchor(point));
    let chars = text.chars().count();
    if chars > MAX_SELECTION_CHARS {
        return ReadResult::Selection(CaptureOutcome::TooLong { chars, anchor });
    }
    ReadResult::Selection(CaptureOutcome::Captured(SelectionSnapshot {
        text,
        anchor,
        context,
    }))
}

/// 智能扩展：把选区范围扩到所在段落（失败退所在行），再用端点范围取选区前后文。
/// 拿不到上下文（或段落里只有选区本身）时返回空片段，由调用方按严格选区展示。
fn smart_context(range: &IUIAutomationTextRange) -> ContextSnippet {
    let Ok(enclosing) = (unsafe { range.Clone() }) else {
        return ContextSnippet::default();
    };
    let paragraph = unsafe { enclosing.ExpandToEnclosingUnit(TextUnit_Paragraph) }.is_ok();
    let line = if paragraph {
        true
    } else {
        unsafe { enclosing.ExpandToEnclosingUnit(TextUnit_Line) }.is_ok()
    };
    if !line {
        return ContextSnippet::default();
    }
    let before = endpoint_text(&enclosing, range, true).unwrap_or_default();
    let after = endpoint_text(&enclosing, range, false).unwrap_or_default();
    ContextSnippet {
        before: clamp_before(before.trim_end()),
        after: clamp_after(after.trim_start()),
    }
}

fn endpoint_text(
    enclosing: &IUIAutomationTextRange,
    selection: &IUIAutomationTextRange,
    before: bool,
) -> Option<String> {
    let range = unsafe { enclosing.Clone() }.ok()?;
    let result = if before {
        unsafe {
            range.MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                selection,
                TextPatternRangeEndpoint_Start,
            )
        }
    } else {
        unsafe {
            range.MoveEndpointByRange(
                TextPatternRangeEndpoint_Start,
                selection,
                TextPatternRangeEndpoint_End,
            )
        }
    };
    result.ok()?;
    let raw = unsafe { range.GetText(-1) }.ok()?;
    let text = raw.display().to_string();
    Some(text)
}

fn range_bounds(range: &IUIAutomationTextRange) -> Option<Rect> {
    if let Ok(array) = unsafe { range.GetBoundingRectangles() } {
        if !array.is_null() {
            return unsafe { union_safearray(array) };
        }
    }
    None
}

fn element_bounds(element: &IUIAutomationElement) -> Option<Rect> {
    let native = unsafe { element.CurrentBoundingRectangle() }.ok()?;
    normalize(native.left, native.top, native.right, native.bottom)
}

fn point_in_element(point: POINT, element: &IUIAutomationElement) -> bool {
    element_bounds(element).is_none_or(|rect| {
        point.x >= rect.left
            && point.x <= rect.right
            && point.y >= rect.top
            && point.y <= rect.bottom
    })
}

fn fallback_anchor(point: POINT) -> Rect {
    Rect {
        left: point.x - 20,
        top: point.y - 8,
        right: point.x + 20,
        bottom: point.y + 8,
    }
}

unsafe fn union_safearray(array: *mut windows::Win32::System::Com::SAFEARRAY) -> Option<Rect> {
    use windows::Win32::System::Ole::{
        SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
        SafeArrayUnaccessData,
    };
    let result = (|| {
        let lower = SafeArrayGetLBound(array, 1).ok()?;
        let upper = SafeArrayGetUBound(array, 1).ok()?;
        if upper < lower {
            return None;
        }
        let count = (upper - lower + 1) as usize;
        let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
        SafeArrayAccessData(array, &mut data).ok()?;
        if data.is_null() {
            return None;
        }
        let values = std::slice::from_raw_parts(data as *const f64, count);
        let mut union: Option<Rect> = None;
        for chunk in values.as_chunks::<4>().0 {
            let (left, top, width, height) = (chunk[0], chunk[1], chunk[2], chunk[3]);
            if !(left.is_finite() && top.is_finite() && width.is_finite() && height.is_finite()) {
                continue;
            }
            if width <= 0.5 || height <= 0.5 {
                continue;
            }
            let Some(rect) = normalize(
                left as i32,
                top as i32,
                (left + width) as i32,
                (top + height) as i32,
            ) else {
                continue;
            };
            union = Some(match union {
                Some(current) => self::union(current, rect),
                None => rect,
            });
        }
        let _ = SafeArrayUnaccessData(array);
        union
    })();
    let _ = SafeArrayDestroy(array);
    result
}

fn normalize(left: i32, top: i32, right: i32, bottom: i32) -> Option<Rect> {
    let rect = Rect {
        left,
        top,
        right,
        bottom,
    };
    (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

fn union(a: Rect, b: Rect) -> Rect {
    Rect {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_text_comparison_normalizes_line_endings_and_whitespace() {
        assert!(selection_text_matches("  alpha\r\nbeta ", "alpha\nbeta"));
        assert!(selection_text_matches("alpha", " alpha "));
        assert!(!selection_text_matches("alpha", "alpha beta"));
        assert!(!selection_text_matches("alpha", "beta"));
    }
}
