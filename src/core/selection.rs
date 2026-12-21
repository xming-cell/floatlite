//! 划词助手 006c 的纯逻辑：文本上限、工具条布局、上下文模式、翻译目标与一次性请求体。
//! 这里不读取选区、不访问网络、不写日志；布局全部按 DPI 换算为屏幕物理像素。

use crate::core::layout::{scale, Rect};

/// 单次划词文本上限：超过只提示，不截断、不发送。
pub(crate) const MAX_SELECTION_CHARS: usize = 8000;
/// 追问问题的字符上限（去掉首尾空白后计数）。
pub(crate) const MAX_QUESTION_CHARS: usize = 2000;
/// 单次 AI 结果在内存中的展示上限，防止异常响应占满内存。
pub(crate) const MAX_RESULT_CHARS: usize = 20_000;

pub(crate) const TOOLBAR_WIDTH: i32 = 368;
pub(crate) const TOOLBAR_BODY_HEIGHT: i32 = 40;
pub(crate) const TOOLBAR_CARET_HEIGHT: i32 = 8;
pub(crate) const TOOLBAR_HEIGHT: i32 = TOOLBAR_BODY_HEIGHT + TOOLBAR_CARET_HEIGHT;
pub(crate) const TOOLBAR_PADDING: i32 = 4;
pub(crate) const TOOLBAR_GAP: i32 = 2;
pub(crate) const TOOLBAR_SEPARATOR: i32 = 8;
pub(crate) const TOOLBAR_BUTTON_WIDTHS: [i32; 5] = [82, 66, 66, 66, 66];
pub(crate) const TOOLBAR_BUTTON_HEIGHT: i32 = 32;
pub(crate) const TOOLBAR_SELECTION_GAP: i32 = 8;

pub(crate) const RESULT_WIDTH: i32 = 420;
pub(crate) const RESULT_GAP: i32 = 8;
pub(crate) const RESULT_HEADER_HEIGHT: i32 = 48;
pub(crate) const RESULT_COMPOSER_HEIGHT: i32 = 40;
pub(crate) const RESULT_PADDING: i32 = 16;
pub(crate) const RESULT_MIN_HEIGHT: i32 = 132;
pub(crate) const RESULT_MAX_HEIGHT: i32 = 560;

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
        "你是 FloatLite 的划词助手。只根据用户给出的文字作答，遵守任务里约定的输出格式；不要寒暄，不要提及格式说明。"
    }
}

/// 上下文模式：智能带入选区所在句段，或严格只发送选区文字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ContextMode {
    #[default]
    Smart,
    Strict,
}

impl ContextMode {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Strict => "strict",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "smart" => Some(Self::Smart),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Smart => "智能扩展",
            Self::Strict => "严格选区",
        }
    }
}

/// 翻译目标语言；默认中文选区译成英文，其他译成简体中文。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TranslationTarget {
    ChineseSimplified,
    English,
    Japanese,
    Korean,
}

impl TranslationTarget {
    pub(crate) const ALL: [Self; 4] = [
        Self::ChineseSimplified,
        Self::English,
        Self::Japanese,
        Self::Korean,
    ];

    #[cfg(test)]
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::ChineseSimplified => "zh-Hans",
            Self::English => "en",
            Self::Japanese => "ja",
            Self::Korean => "ko",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::ChineseSimplified => "中文（简体）",
            Self::English => "English",
            Self::Japanese => "日本語",
            Self::Korean => "한국어",
        }
    }

    pub(crate) fn default_for(selection: &str) -> Self {
        if mostly_chinese(selection) {
            Self::English
        } else {
            Self::ChineseSimplified
        }
    }
}

pub(crate) fn mostly_chinese(text: &str) -> bool {
    let mut visible = 0usize;
    let mut han = 0usize;
    for ch in text.chars().filter(|c| !c.is_whitespace()) {
        visible += 1;
        if matches!(ch as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF) {
            han += 1;
        }
    }
    han >= 1 && han * 2 >= visible
}

/// 智能上下文：选区前后各最多 500 字；字段为空表示没有可用上下文。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ContextSnippet {
    pub(crate) before: String,
    pub(crate) after: String,
}

impl ContextSnippet {
    pub(crate) fn is_applied(&self) -> bool {
        !self.before.is_empty() || !self.after.is_empty()
    }
}

/// 一次划词动作的完整请求：动作、选区、上下文与（翻译时的）目标语言。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectionRequest {
    pub(crate) action: SelectionAction,
    pub(crate) selection: String,
    pub(crate) context: ContextSnippet,
    pub(crate) target: TranslationTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarButton {
    AiSearch,
    Translate,
    Summarize,
    Copy,
    Speak,
}

impl ToolbarButton {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AiSearch => "AI 搜索",
            Self::Translate => "翻译",
            Self::Summarize => "总结",
            Self::Copy => "复制",
            Self::Speak => "朗读",
        }
    }

    pub(crate) fn action(self) -> Option<SelectionAction> {
        match self {
            Self::AiSearch => Some(SelectionAction::AiSearch),
            Self::Translate => Some(SelectionAction::Translate),
            Self::Summarize => Some(SelectionAction::Summarize),
            Self::Copy | Self::Speak => None,
        }
    }
}

pub(crate) const TOOLBAR_BUTTONS: [ToolbarButton; 5] = [
    ToolbarButton::AiSearch,
    ToolbarButton::Translate,
    ToolbarButton::Summarize,
    ToolbarButton::Copy,
    ToolbarButton::Speak,
];

/// 工具条客户区内的按钮矩形（物理像素，相对窗口左上角）。分隔条位于总结与复制之间。
pub(crate) fn button_rects(dpi: u32) -> Vec<(ToolbarButton, Rect)> {
    let pad = scale(dpi, TOOLBAR_PADDING);
    let gap = scale(dpi, TOOLBAR_GAP);
    let sep = scale(dpi, TOOLBAR_SEPARATOR);
    let top = pad;
    let bottom = pad + scale(dpi, TOOLBAR_BUTTON_HEIGHT);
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
    request: &SelectionRequest,
    model: &str,
    enable_thinking: Option<bool>,
) -> Result<String, String> {
    let user = build_user_prompt(request)?;
    if model.trim().is_empty() {
        return Err("请填写模型名称".to_string());
    }
    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": request.action.system_prompt() },
            { "role": "user", "content": user },
        ],
        "stream": true,
    });
    if let Some(flag) = enable_thinking {
        if let Some(object) = body.as_object_mut() {
            object.insert("enable_thinking".to_string(), serde_json::Value::Bool(flag));
        }
    }
    serde_json::to_string(&body).map_err(|_| "构造请求失败".to_string())
}

fn action_instruction(request: &SelectionRequest) -> String {
    match request.action {
        SelectionAction::AiSearch => "解释“选中文字”的含义、要点或回答其中隐含的问题，使用简体中文。可使用轻量 Markdown（段落、列表、**加粗**、行内代码），不要使用标题或表格。当前没有联网搜索能力，涉及实时信息时请明确说明无法获取实时信息，不要编造来源。".to_string(),
        SelectionAction::Translate => format!(
            "把“选中文字”翻译为{}。若选中的是单词或短语，按词典格式逐行输出：WORD: 词头；PHON: 英 音标 | 美 音标；POS: 词性 释义（可多行）；COLLOC: 英文搭配 = 中文（可多行）；EXAMPLE: 英文例句 || 中文例句（可多行）。若是句子或段落，只输出自然译文，以 TEXT: 开头。不要解释，不要输出其他内容。",
            request.target.label()
        ),
        SelectionAction::Summarize => "用简体中文总结“选中文字”的要点，输出 3–5 行，每行以 POINT: 开头；最后一行以 TAKEAWAY: 开头给出一句结论。只输出结果，不要寒暄。".to_string(),
    }
}

/// 构造一次性请求的用户消息。严格模式或取不到上下文时只包含选区，智能模式带入前后各最多 500 字。
pub(crate) fn build_user_prompt(request: &SelectionRequest) -> Result<String, String> {
    if request.selection.is_empty() {
        return Err("选区为空".to_string());
    }
    if request.selection.chars().count() > MAX_SELECTION_CHARS {
        return Err("选区过长".to_string());
    }
    let before = crate::core::selection_cards::clamp_before(&request.context.before);
    let after = crate::core::selection_cards::clamp_after(&request.context.after);
    let mut out = String::new();
    out.push_str("【任务】\n");
    out.push_str(&action_instruction(request));
    out.push('\n');
    if request.action == SelectionAction::Translate {
        out.push_str("【目标语言】\n");
        out.push_str(request.target.label());
        out.push('\n');
    }
    if !before.is_empty() {
        out.push_str("【选区前文】\n");
        out.push_str(&before);
        out.push('\n');
    }
    out.push_str("【选中文字】\n");
    out.push_str(&request.selection);
    out.push('\n');
    if !after.is_empty() {
        out.push_str("【选区后文】\n");
        out.push_str(&after);
    }
    Ok(out.trim_end().to_string())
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

    fn request(action: SelectionAction, text: &str) -> SelectionRequest {
        SelectionRequest {
            action,
            selection: text.to_string(),
            context: ContextSnippet::default(),
            target: TranslationTarget::default_for(text),
        }
    }

    #[test]
    fn selection_limit_is_exactly_8000_chars() {
        let text = "汉".repeat(MAX_SELECTION_CHARS);
        assert!(quick_chat_body(&request(SelectionAction::Summarize, &text), "m", None).is_ok());
        let too_long = "汉".repeat(MAX_SELECTION_CHARS + 1);
        assert!(
            quick_chat_body(&request(SelectionAction::Summarize, &too_long), "m", None).is_err()
        );
        assert!(quick_chat_body(&request(SelectionAction::Summarize, ""), "m", None).is_err());
    }

    #[test]
    fn limit_counts_chars_not_bytes() {
        let text = "😀".repeat(MAX_SELECTION_CHARS);
        assert!(text.len() > MAX_SELECTION_CHARS);
        assert!(quick_chat_body(&request(SelectionAction::Translate, &text), "m", None).is_ok());
    }

    #[test]
    fn quick_body_has_model_messages_stream_and_optional_thinking_flag() {
        let body = quick_chat_body(
            &request(SelectionAction::Translate, "今天天气不错"),
            "demo-model",
            None,
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 3);
        assert_eq!(value["model"], "demo-model");
        assert_eq!(value["stream"], true);
        assert!(value.get("enable_thinking").is_none());
        let messages = value["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(
            messages[0]["content"],
            SelectionAction::Translate.system_prompt()
        );
        assert_eq!(messages[1]["role"], "user");
        assert!(messages[1]["content"]
            .as_str()
            .unwrap()
            .contains("今天天气不错"));
        let off =
            quick_chat_body(&request(SelectionAction::Translate, "hi"), "m", Some(false)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&off).unwrap();
        assert_eq!(value["enable_thinking"], false);
    }

    #[test]
    fn prompts_carry_action_target_and_no_web_claim() {
        let search = build_user_prompt(&request(SelectionAction::AiSearch, "量子纠缠")).unwrap();
        assert!(search.contains("没有联网搜索能力"));
        assert!(search.contains("无法获取实时信息"));
        assert!(search.contains("【选中文字】\n量子纠缠"));
        let translate = build_user_prompt(&request(SelectionAction::Translate, "你好")).unwrap();
        assert!(translate.contains("【目标语言】\nEnglish"));
        assert!(translate.contains("WORD:"));
        let summary = build_user_prompt(&request(SelectionAction::Summarize, "一段话")).unwrap();
        assert!(summary.contains("POINT:"));
        assert!(summary.contains("TAKEAWAY:"));
    }

    #[test]
    fn smart_prompt_includes_clamped_context_and_strict_does_not() {
        let mut smart = request(SelectionAction::AiSearch, "选区原文");
        smart.context = ContextSnippet {
            before: "前".repeat(600),
            after: "后".repeat(600),
        };
        let prompt = build_user_prompt(&smart).unwrap();
        assert!(prompt.contains("【选区前文】"));
        assert!(prompt.contains("【选区后文】"));
        assert!(prompt.contains("选区原文"));
        let before = prompt
            .split("【选区前文】\n")
            .nth(1)
            .unwrap()
            .split('\n')
            .next()
            .unwrap();
        assert_eq!(before.chars().count(), 500);
        let after = prompt.split("【选区后文】\n").nth(1).unwrap();
        assert_eq!(after.chars().count(), 500);
        let strict = request(SelectionAction::AiSearch, "选区原文");
        let prompt = build_user_prompt(&strict).unwrap();
        assert!(!prompt.contains("【选区前文】"));
        assert!(!prompt.contains("【选区后文】"));
    }

    #[test]
    fn context_mode_defaults_to_smart_and_parses_strict() {
        assert_eq!(ContextMode::default(), ContextMode::Smart);
        assert_eq!(ContextMode::parse("smart"), Some(ContextMode::Smart));
        assert_eq!(ContextMode::parse("strict"), Some(ContextMode::Strict));
        assert_eq!(ContextMode::parse("other"), None);
        assert!(!ContextSnippet::default().is_applied());
        assert!(ContextSnippet {
            before: "前".into(),
            after: String::new()
        }
        .is_applied());
    }

    #[test]
    fn translation_target_default_for_chinese_and_others() {
        assert_eq!(
            TranslationTarget::default_for("你好世界"),
            TranslationTarget::English
        );
        assert_eq!(
            TranslationTarget::default_for("hello world"),
            TranslationTarget::ChineseSimplified
        );
        assert_eq!(
            TranslationTarget::default_for("你好 hello world"),
            TranslationTarget::ChineseSimplified
        );
        assert_eq!(
            TranslationTarget::default_for("日本語のテキスト"),
            TranslationTarget::ChineseSimplified
        );
        assert_eq!(TranslationTarget::ALL.len(), 4);
        assert_eq!(TranslationTarget::Japanese.label(), "日本語");
        assert_eq!(TranslationTarget::Korean.key(), "ko");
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
        assert_eq!(rects[3].1.left - rects[2].1.right, TOOLBAR_SEPARATOR);
        assert_eq!(rects[4].1.left - rects[3].1.right, TOOLBAR_GAP);
        assert_eq!(rects[4].1.right, TOOLBAR_WIDTH - TOOLBAR_PADDING);
        assert_eq!(rects[0].1.bottom - rects[0].1.top, TOOLBAR_BUTTON_HEIGHT);
        assert_eq!(ToolbarButton::Speak.label(), "朗读");
        assert_eq!(ToolbarButton::Speak.action(), None);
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
    fn toolbar_sits_8_logical_px_above_selection() {
        let selection = rect(500, 300, 700, 340);
        let work = rect(0, 0, 1920, 1080);
        let rect = toolbar_rect(selection, work, 96);
        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (416, 244, 784, 292)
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
        let card = result_rect(selection, toolbar, work, 96, 160);
        assert_eq!(card.top, selection.bottom + 8);
        assert_eq!(card.right - card.left, RESULT_WIDTH);
        assert_eq!(card.bottom - card.top, 160);
    }

    #[test]
    fn result_card_moves_above_toolbar_when_bottom_is_full() {
        let work = rect(0, 0, 1920, 1080);
        let selection = rect(500, 1000, 700, 1040);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, 300);
        assert_eq!(card.bottom, toolbar.top - 8);
        assert!(card.top >= work.top);
    }

    #[test]
    fn result_card_clamps_horizontally() {
        let work = rect(0, 0, 1280, 720);
        let selection = rect(0, 200, 50, 240);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, 140);
        assert_eq!(card.left, 0);
        let selection = rect(1250, 200, 1280, 240);
        let toolbar = toolbar_rect(selection, work, 96);
        let card = result_rect(selection, toolbar, work, 96, 140);
        assert_eq!(card.right, work.right);
    }
}
