//! 划词助手 006a 的纯逻辑：文本上限、固定提示、工具条/结果窗布局与命中测试。
//! 这里不读取选区、不访问网络、不写日志；布局全部按 DPI 换算为屏幕物理像素。

use crate::core::layout::{scale, Rect};

/// 单次划词文本上限：超过只提示，不截断、不发送。
pub(crate) const MAX_SELECTION_CHARS: usize = 8000;
/// 追问问题的字符上限（去掉首尾空白后计数）。
pub(crate) const MAX_QUESTION_CHARS: usize = 2000;
/// 单次 AI 结果在内存中的展示上限，防止异常响应占满内存。
pub(crate) const MAX_RESULT_CHARS: usize = 20_000;

pub(crate) const TOOLBAR_WIDTH: i32 = 309;
pub(crate) const TOOLBAR_BODY_HEIGHT: i32 = 38;
pub(crate) const TOOLBAR_CARET_HEIGHT: i32 = 5;
pub(crate) const TOOLBAR_HEIGHT: i32 = TOOLBAR_BODY_HEIGHT + TOOLBAR_CARET_HEIGHT;
pub(crate) const TOOLBAR_PADDING: i32 = 4;
pub(crate) const TOOLBAR_GAP: i32 = 2;
pub(crate) const TOOLBAR_SEPARATOR: i32 = 5;
pub(crate) const TOOLBAR_BUTTON_WIDTHS: [i32; 5] = [66, 56, 56, 56, 56];
pub(crate) const TOOLBAR_SELECTION_GAP: i32 = 8;

pub(crate) const RESULT_WIDTH: i32 = 420;
pub(crate) const RESULT_GAP: i32 = 8;
pub(crate) const RESULT_STATUS_HEIGHT: i32 = 86;
pub(crate) const RESULT_ANSWER_HEIGHT: i32 = 260;
pub(crate) const ASK_HEIGHT: i32 = 196;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionAction {
    AiSearch,
    Translate,
    Summarize,
}

impl SelectionAction {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::AiSearch => "ai-search",
            Self::Translate => "translate",
            Self::Summarize => "summarize",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AiSearch => "AI 搜索",
            Self::Translate => "翻译",
            Self::Summarize => "总结",
        }
    }

    pub(crate) fn busy_label(self) -> String {
        format!("{}中…", self.label())
    }

    pub(crate) fn error_title(self) -> String {
        format!("{}失败", self.label())
    }

    pub(crate) fn system_prompt(self) -> &'static str {
        match self {
            Self::AiSearch => "你是 FloatLite 的划词助手。请根据用户选中的文本，用简体中文解释其含义、补充关键信息并回答可能的问题。当前没有联网搜索能力，涉及实时信息时请明确说明无法获取实时信息。只输出答案，不要复述原文或添加寒暄。",
            Self::Translate => "你是翻译助手。若用户选中的文本主要为中文，则翻译为英文；否则翻译为简体中文。只输出译文，不要解释、不要加引号、不要加前缀。",
            Self::Summarize => "你是摘要助手。请用简洁的简体中文总结用户选中文本的要点。只输出摘要，不要寒暄。",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarButton {
    AiSearch,
    Translate,
    Summarize,
    Ask,
    Copy,
}

impl ToolbarButton {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AiSearch => "AI 搜索",
            Self::Translate => "翻译",
            Self::Summarize => "总结",
            Self::Ask => "追问",
            Self::Copy => "复制",
        }
    }

    pub(crate) fn action(self) -> Option<SelectionAction> {
        match self {
            Self::AiSearch => Some(SelectionAction::AiSearch),
            Self::Translate => Some(SelectionAction::Translate),
            Self::Summarize => Some(SelectionAction::Summarize),
            Self::Ask => None,
            Self::Copy => None,
        }
    }
}

pub(crate) const TOOLBAR_BUTTONS: [ToolbarButton; 5] = [
    ToolbarButton::AiSearch,
    ToolbarButton::Translate,
    ToolbarButton::Summarize,
    ToolbarButton::Ask,
    ToolbarButton::Copy,
];

/// 工具条客户区内的按钮矩形（物理像素，相对窗口左上角）。分隔条位于总结与追问之间。
pub(crate) fn button_rects(dpi: u32) -> Vec<(ToolbarButton, Rect)> {
    let pad = scale(dpi, TOOLBAR_PADDING);
    let gap = scale(dpi, TOOLBAR_GAP);
    let sep = scale(dpi, TOOLBAR_SEPARATOR);
    let top = pad;
    let bottom = pad + scale(dpi, 28);
    let mut x = pad;
    let mut out = Vec::with_capacity(TOOLBAR_BUTTONS.len());
    for (index, button) in TOOLBAR_BUTTONS.into_iter().enumerate() {
        if index == 3 {
            x += sep;
        } else if index > 0 {
            x += gap;
        }
        let w = scale(dpi, TOOLBAR_BUTTON_WIDTHS[index]);
        out.push((
            button,
            Rect {
                left: x,
                top,
                right: x + w,
                bottom,
            },
        ));
        x += w;
    }
    out
}

/// 追问卡的用户消息：固定模板，选区在前、用户问题在后（问题去掉首尾空白）。
pub(crate) fn ask_prompt(selection: &str, question: &str) -> Result<String, String> {
    if selection.is_empty() {
        return Err("选区为空".to_string());
    }
    if selection.chars().count() > MAX_SELECTION_CHARS {
        return Err("选区过长".to_string());
    }
    let question = question.trim();
    if question.is_empty() {
        return Err("请输入问题".to_string());
    }
    if question.chars().count() > MAX_QUESTION_CHARS {
        return Err("问题过长".to_string());
    }
    Ok(format!("选中的这段“{selection}”，{question}"))
}

/// 命中工具条按钮；未命中返回 None。
pub(crate) fn hit_button(x: i32, y: i32, dpi: u32) -> Option<ToolbarButton> {
    button_rects(dpi).into_iter().find_map(|(button, rect)| {
        (x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom).then_some(button)
    })
}

fn clamp_axis(value: i32, min: i32, max: i32) -> i32 {
    if max < min {
        min
    } else {
        value.clamp(min, max)
    }
}

/// 工具条：优先在选区上方 8 逻辑像素，上方放不下改到下方；水平居中并夹在工作区内。
pub(crate) fn toolbar_rect(selection: Rect, work: Rect, dpi: u32) -> Rect {
    let width = scale(dpi, TOOLBAR_WIDTH);
    let height = scale(dpi, TOOLBAR_HEIGHT);
    let gap = scale(dpi, TOOLBAR_SELECTION_GAP);
    let max_x = (work.right - width).max(work.left);
    let center = selection.left + (selection.right - selection.left) / 2;
    let x = clamp_axis(center - width / 2, work.left, max_x);
    let max_y = (work.bottom - height).max(work.top);
    let mut y = selection.top - gap - height;
    if y < work.top {
        y = selection.bottom + gap;
    }
    let y = clamp_axis(y, work.top, max_y);
    Rect {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

/// 结果/状态卡：优先在选区下方 8 逻辑像素；下方放不下改到工具条上方；最后夹在工作区内。
pub(crate) fn result_rect(
    selection: Rect,
    toolbar: Rect,
    work: Rect,
    dpi: u32,
    height_logical: i32,
) -> Rect {
    let width = scale(dpi, RESULT_WIDTH).min((work.right - work.left).max(1));
    let height = scale(dpi, height_logical);
    let gap = scale(dpi, RESULT_GAP);
    let max_x = (work.right - width).max(work.left);
    let center = selection.left + (selection.right - selection.left) / 2;
    let x = clamp_axis(center - width / 2, work.left, max_x);
    let max_y = (work.bottom - height).max(work.top);
    let mut y = selection.bottom + gap;
    if y + height > work.bottom {
        let above = toolbar.top - gap - height;
        y = if above >= work.top { above } else { y };
    }
    let y = clamp_axis(y, work.top, max_y);
    Rect {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

/// 一次性 AI 请求体：固定提示 + 选区原文，只含当前主模型，不带会话历史。
pub(crate) fn quick_chat_body(
    action: SelectionAction,
    text: &str,
    model: &str,
) -> Result<String, String> {
    if text.is_empty() {
        return Err("选区为空".to_string());
    }
    if text.chars().count() > MAX_SELECTION_CHARS {
        return Err("选区过长".to_string());
    }
    if model.trim().is_empty() {
        return Err("请填写模型名称".to_string());
    }
    let body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": action.system_prompt() },
            { "role": "user", "content": text },
        ],
        "stream": true,
    });
    serde_json::to_string(&body).map_err(|_| "构造请求失败".to_string())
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
    fn selection_limit_is_exactly_8000_chars() {
        let text = "汉".repeat(MAX_SELECTION_CHARS);
        assert!(quick_chat_body(SelectionAction::Summarize, &text, "m").is_ok());
        let too_long = "汉".repeat(MAX_SELECTION_CHARS + 1);
        assert!(quick_chat_body(SelectionAction::Summarize, &too_long, "m").is_err());
        assert!(quick_chat_body(SelectionAction::Summarize, "", "m").is_err());
    }

    #[test]
    fn limit_counts_chars_not_bytes() {
        let text = "😀".repeat(MAX_SELECTION_CHARS);
        assert!(text.len() > MAX_SELECTION_CHARS);
        assert!(quick_chat_body(SelectionAction::Translate, &text, "m").is_ok());
    }

    #[test]
    fn quick_body_only_has_fixed_prompt_and_selection() {
        let text = "今天天气不错";
        let body = quick_chat_body(SelectionAction::Translate, text, "demo-model").unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 3);
        assert_eq!(value["model"], "demo-model");
        assert_eq!(value["stream"], true);
        let messages = value["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(
            messages[0]["content"],
            SelectionAction::Translate.system_prompt()
        );
        assert_eq!(messages[1]["role"], "user");
        assert_eq!(messages[1]["content"], text);
        assert!(!body.contains("history"));
    }

    #[test]
    fn search_prompt_is_not_a_web_search_claim() {
        let prompt = SelectionAction::AiSearch.system_prompt();
        assert!(prompt.contains("没有联网搜索能力"));
        assert!(prompt.contains("无法获取实时信息"));
        let translate = SelectionAction::Translate.system_prompt();
        assert!(translate.contains("英文"));
        assert!(translate.contains("简体中文"));
    }

    #[test]
    fn toolbar_buttons_are_hit_testable_at_96_dpi() {
        let rects = button_rects(96);
        assert_eq!(rects.len(), 5);
        assert_eq!(
            rects.iter().map(|(button, _)| *button).collect::<Vec<_>>(),
            TOOLBAR_BUTTONS.to_vec()
        );
        for (button, rect) in &rects {
            let x = (rect.left + rect.right) / 2;
            let y = (rect.top + rect.bottom) / 2;
            assert_eq!(hit_button(x, y, 96), Some(*button));
        }
        assert_eq!(hit_button(0, 0, 96), None);
        assert_eq!(hit_button(rects[0].1.right, rects[0].1.top + 1, 96), None);
        assert_eq!(
            hit_button(rects[2].1.right + 1, rects[2].1.top + 1, 96),
            None
        );
        let last = rects[4].1.right;
        assert!(last <= TOOLBAR_WIDTH - TOOLBAR_PADDING);
    }

    #[test]
    fn button_rects_scale_with_dpi() {
        let rects = button_rects(144);
        assert_eq!(rects[0].1.left, scale(144, TOOLBAR_PADDING));
        assert_eq!(
            rects[4].1.right,
            scale(144, TOOLBAR_WIDTH - TOOLBAR_PADDING)
        );
    }

    #[test]
    fn ask_prompt_uses_fixed_template_and_limits() {
        let prompt = ask_prompt("选中的文字", "  这是什么意思？  ").unwrap();
        assert_eq!(prompt, "选中的这段“选中的文字”，这是什么意思？");
        assert!(ask_prompt("", "问题").is_err());
        assert!(ask_prompt(&"字".repeat(MAX_SELECTION_CHARS + 1), "问题").is_err());
        assert!(ask_prompt("选区", "   ").is_err());
        let long = "问".repeat(MAX_QUESTION_CHARS + 1);
        assert!(ask_prompt("选区", &long).is_err());
        let max = "问".repeat(MAX_QUESTION_CHARS);
        assert!(ask_prompt("选区", &max).is_ok());
    }

    #[test]
    fn toolbar_sits_8_logical_px_above_selection() {
        let selection = rect(500, 300, 700, 340);
        let work = rect(0, 0, 1920, 1080);
        let rect = toolbar_rect(selection, work, 96);
        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (446, 249, 755, 292)
        );
        assert_eq!(selection.top - rect.bottom, 8);
    }

    #[test]
    fn toolbar_stays_inside_work_area_and_flips_below_when_needed() {
        let work = rect(100, 50, 1000, 700);
        let left = toolbar_rect(rect(100, 300, 140, 340), work, 96);
        assert_eq!(left.left, work.left);
        let right = toolbar_rect(rect(950, 300, 980, 340), work, 96);
        assert_eq!(right.right, work.right);
        let top = toolbar_rect(rect(300, 60, 500, 100), work, 96);
        assert_eq!(top.top, 100 + 8);
    }

    #[test]
    fn toolbar_scales_at_150_percent() {
        let work = rect(0, 0, 2880, 1620);
        let selection = rect(1000, 800, 1400, 860);
        let rect = toolbar_rect(selection, work, 144);
        assert_eq!(rect.right - rect.left, scale(144, TOOLBAR_WIDTH));
        assert_eq!(
            selection.top - rect.bottom,
            scale(144, TOOLBAR_SELECTION_GAP)
        );
    }

    #[test]
    fn result_card_goes_below_selection_when_room() {
        let work = rect(0, 0, 1920, 1080);
        let selection = rect(500, 300, 700, 340);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, RESULT_STATUS_HEIGHT);
        assert_eq!(card.top, selection.bottom + 8);
        assert_eq!(card.right - card.left, RESULT_WIDTH);
        assert_eq!(card.bottom - card.top, RESULT_STATUS_HEIGHT);
    }

    #[test]
    fn result_card_moves_above_toolbar_when_bottom_is_full() {
        let work = rect(0, 0, 1920, 1080);
        let selection = rect(500, 1000, 700, 1040);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, RESULT_ANSWER_HEIGHT);
        assert_eq!(card.bottom, toolbar.top - 8);
        assert!(card.top >= work.top);
    }

    #[test]
    fn result_card_clamps_horizontally() {
        let work = rect(0, 0, 1280, 720);
        let selection = rect(0, 200, 50, 240);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, RESULT_STATUS_HEIGHT);
        assert_eq!(card.left, 0);
        let selection = rect(1250, 200, 1280, 240);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, RESULT_STATUS_HEIGHT);
        assert_eq!(card.right, work.right);
    }
}
