//! 划词原生 UI 006c：工具条 v2、结果卡（词典/译文/总结/搜索排版）、上下文与语言菜单、底部追问输入。
//! 全部按层窗口（per-pixel alpha）自绘；输入框为独立的顶层 EDIT，失焦不抢焦点，关闭时清理。
use std::cell::RefCell;
use std::f32::consts::PI;
use std::ptr;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, EnumFontFamiliesExW, GetDC, IntersectClipRect, ReleaseDC,
    RestoreDC, SaveDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HBITMAP, HBRUSH,
    HDC, HFONT, HGDIOBJ, LOGFONTW, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, GCS_COMPSTR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, IsWindow, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, UpdateLayeredWindow,
    ES_AUTOHSCROLL, ES_LEFT, GWL_EXSTYLE, HICON, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_RBUTTONDOWN,
    WM_SETFOCUS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::core::layout::{scale, Rect};
use crate::core::selection::{
    hit_button, ContextMode, SelectionAction, ToolbarButton, TranslationTarget,
    RESULT_COMPOSER_HEIGHT, RESULT_HEADER_HEIGHT, RESULT_MAX_HEIGHT, RESULT_MIN_HEIGHT,
    RESULT_PADDING, RESULT_WIDTH, TOOLBAR_BODY_HEIGHT, TOOLBAR_WIDTH,
};
use crate::core::selection_cards::{
    parse_markdown, parse_summary, parse_translation, Inline, MarkdownBlock, TranslationCard,
};
use crate::events::{push_event, Event};
use crate::platform::win;
use crate::selection::SelectionResultClick;
use crate::tts::{SpeechMark, SpeechPart};

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}
const SURFACE: COLORREF = rgb(255, 255, 255);
const SURFACE2: COLORREF = rgb(242, 245, 241);
const SURFACE3: COLORREF = rgb(232, 238, 233);
const SURFACE_INSET: COLORREF = rgb(245, 247, 244);
const TEXT: COLORREF = rgb(27, 35, 32);
const TEXT_SOFT: COLORREF = rgb(42, 55, 50);
const MUTED: COLORREF = rgb(107, 119, 114);
const FAINT: COLORREF = rgb(154, 165, 160);
const ACCENT: COLORREF = rgb(14, 124, 107);
const ACCENT_SOFT: COLORREF = rgb(231, 242, 239);
const BORDER: COLORREF = rgb(215, 221, 215);
const BORDER_STRONG: COLORREF = rgb(195, 203, 197);
const DANGER: COLORREF = rgb(194, 69, 45);
const WARN: COLORREF = rgb(169, 111, 22);
const SUCCESS: COLORREF = rgb(31, 138, 91);
const SHADOW: (f32, f32, f32) = (20.0, 35.0, 30.0);
const EM_SETCUEBANNER: u32 = 0x1501;
const EM_LIMITTEXT: u32 = 0x00C5;
const EM_SETMARGINS: u32 = 0x00D3;
const EC_LEFTMARGIN: usize = 0x0001;
const EC_RIGHTMARGIN: usize = 0x0002;
const EDIT_SUBCLASS_ID: usize = 0x51;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const EN_CHANGE: u32 = 0x0300;
const VK_RETURN_CODE: usize = 0x0D;
const TOOLBAR_SHADOW_MARGIN: (i32, i32, i32, i32) = (24, 54, 24, 36);
const RESULT_SHADOW_MARGIN: (i32, i32, i32, i32) = (40, 32, 40, 52);
const VOICE_SHADOW_MARGIN: (i32, i32, i32, i32) = (28, 26, 28, 38);
pub(crate) const VOICE_MENU_WIDTH: f32 = 300.0;
const VOICE_ITEM_HEIGHT: f32 = 48.0;
const VOICE_EMPTY_HEIGHT: f32 = 36.0;
const COMPOSER_PLACEHOLDER: &str = "继续追问…";

#[derive(Clone, PartialEq)]
pub(crate) enum ToolbarMode {
    Normal,
    Busy(SelectionAction),
    CopyDone,
    TooLong,
}

#[derive(Clone, Debug)]
pub(crate) enum CardStatus {
    Loading,
    Answer { text: String, streaming: bool },
    Error { message: String },
    Unconfigured,
    CopyError { message: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResultMenu {
    Context,
    Language,
}

#[derive(Clone)]
pub(crate) struct CardView {
    pub(crate) action: SelectionAction,
    pub(crate) context_mode: ContextMode,
    pub(crate) context_applied: bool,
    pub(crate) target: TranslationTarget,
    pub(crate) status: CardStatus,
    pub(crate) menu: Option<ResultMenu>,
    pub(crate) elapsed_ms: u64,
    pub(crate) ask_error: Option<String>,
    pub(crate) copied: bool,
    pub(crate) source: String,
    pub(crate) speaking: Option<SpeechMark>,
    pub(crate) notice: Option<String>,
    pub(crate) pinned: bool,
}

/// 声音菜单展示给 UI 的一行声音。
#[derive(Clone, Debug)]
pub(crate) struct VoiceRow {
    pub(crate) name: String,
    pub(crate) desc: String,
}

/// 打开中的声音菜单内容：声音列表与当前选中的声音下标（None = 自动选择）。
#[derive(Clone, Debug)]
pub(crate) struct VoiceMenuView {
    pub(crate) rows: Vec<VoiceRow>,
    pub(crate) selected: Option<usize>,
}

/// 声音菜单的逻辑高度，供控制器计算屏幕位置。
pub(crate) fn voice_menu_height(rows: usize) -> f32 {
    let items = if rows == 0 {
        VOICE_EMPTY_HEIGHT
    } else {
        rows as f32 * VOICE_ITEM_HEIGHT
    };
    6.0 + 30.0 + 54.0 + 9.0 + items + 8.0 + 18.0 + 10.0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardKind {
    Loading,
    Answer,
    Error,
    Unconfigured,
    CopyError,
}

impl CardKind {
    fn of(card: &CardView) -> Self {
        match &card.status {
            CardStatus::Loading => Self::Loading,
            CardStatus::Answer { .. } => Self::Answer,
            CardStatus::Error { .. } => Self::Error,
            CardStatus::Unconfigured => Self::Unconfigured,
            CardStatus::CopyError { .. } => Self::CopyError,
        }
    }
}

pub(crate) fn card_height_logical(card: &CardView, dpi: u32) -> i32 {
    compute_layout(card, dpi)
        .height
        .ceil()
        .max(RESULT_MIN_HEIGHT as f32) as i32
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Face {
    Ui,
    Mono,
    Phonetic,
    Serif,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FontId {
    Tool,
    Title,
    Body,
    BodyStrong,
    Small,
    Meta,
    Kicker,
    Footnote,
    Headword,
    Phonetic,
    Pos,
    Code,
    Toast,
    Chip,
    Button,
    MenuTitle,
    MenuDesc,
    Composer,
}

const FONT_COUNT: usize = 18;

fn font_spec(font: FontId) -> (f32, i32, Face) {
    match font {
        FontId::Tool => (12.0, 500, Face::Ui),
        FontId::Title => (13.0, 600, Face::Ui),
        FontId::Body => (13.0, 400, Face::Ui),
        FontId::BodyStrong => (13.0, 600, Face::Ui),
        FontId::Small => (11.0, 400, Face::Ui),
        FontId::Meta => (10.5, 400, Face::Ui),
        FontId::Kicker => (10.5, 600, Face::Ui),
        FontId::Footnote => (9.5, 400, Face::Ui),
        FontId::Headword => (26.0, 700, Face::Serif),
        FontId::Phonetic => (12.0, 400, Face::Phonetic),
        FontId::Pos => (11.0, 600, Face::Ui),
        FontId::Code => (12.0, 400, Face::Mono),
        FontId::Toast => (11.5, 500, Face::Ui),
        FontId::Chip => (10.5, 500, Face::Ui),
        FontId::Button => (12.0, 500, Face::Ui),
        FontId::MenuTitle => (12.0, 600, Face::Ui),
        FontId::MenuDesc => (10.5, 400, Face::Ui),
        FontId::Composer => (12.5, 400, Face::Ui),
    }
}

fn line_factor(font: FontId) -> f32 {
    match font {
        FontId::Headword => 1.25,
        FontId::Body | FontId::BodyStrong => 1.62,
        FontId::Small => 1.5,
        FontId::Meta | FontId::Phonetic | FontId::Chip => 1.45,
        FontId::Kicker => 1.4,
        FontId::Footnote => 1.42,
        FontId::Code | FontId::Composer => 1.6,
        FontId::Tool | FontId::Button | FontId::Toast => 1.4,
        FontId::Title | FontId::MenuTitle | FontId::MenuDesc | FontId::Pos => 1.4,
    }
}

fn is_wide(ch: char) -> bool {
    matches!(ch as u32,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD)
}

fn estimate_width(text: &str, font: FontId) -> f32 {
    let (size, weight, face) = font_spec(font);
    let latin = match face {
        Face::Mono => 0.60,
        Face::Serif => 0.55,
        _ => {
            if weight >= 600 {
                0.58
            } else {
                0.55
            }
        }
    };
    text.chars()
        .map(|ch| {
            if is_wide(ch) {
                size
            } else if ch.is_whitespace() {
                size * 0.30
            } else {
                size * latin
            }
        })
        .sum()
}

/// 断行用真实 GDI 字宽：字体句柄按 DPI 缓存，布局（包括流式重算）只用一个离屏 DC。
struct TextMetrics {
    dpi: u32,
    dc: HDC,
    fonts: FontSet,
}

impl TextMetrics {
    fn new(dpi: u32) -> Option<Self> {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            ReleaseDC(None, screen);
            if dc.0.is_null() {
                return None;
            }
            Some(Self {
                dpi,
                dc,
                fonts: FontSet::new(dpi),
            })
        }
    }

    fn measure(&self, font: FontId, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let s = self.dpi.max(96) as f32 / 96.0;
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT::default();
        unsafe {
            let old = SelectObject(self.dc, HGDIOBJ(self.fonts.font(font).0));
            DrawTextW(
                self.dc,
                &mut wide,
                &mut rect,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
        }
        (rect.right - rect.left) as f32 / s
    }
}

impl Drop for TextMetrics {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
        }
    }
}

type ToastSignature = Option<(i32, i32, i32, i32)>;

thread_local! {
    static TEXT_METRICS: RefCell<Option<TextMetrics>> = const { RefCell::new(None) };
}

fn measure_width(dpi: u32, font: FontId, text: &str) -> f32 {
    let dpi = dpi.max(96);
    TEXT_METRICS.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.as_ref().map(|metrics| metrics.dpi) != Some(dpi) {
            *slot = TextMetrics::new(dpi);
        }
        match slot.as_ref() {
            Some(metrics) => metrics.measure(font, text),
            None => estimate_width(text, font),
        }
    })
}

fn token_width(dpi: u32, font: FontId, token: &str, space: bool) -> f32 {
    if space {
        let width = measure_width(dpi, font, "x x") - measure_width(dpi, font, "xx");
        if width > 0.0 {
            return width;
        }
        return estimate_width(token, font);
    }
    measure_width(dpi, font, token)
}

#[derive(Clone, Copy, Debug, Default)]
struct FRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl FRect {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

#[derive(Clone)]
struct Run {
    text: String,
    font: FontId,
    color: COLORREF,
    code_bg: bool,
}

impl Run {
    fn new(text: &str, font: FontId, color: COLORREF) -> Self {
        Self {
            text: text.to_string(),
            font,
            color,
            code_bg: false,
        }
    }
    fn code(text: &str, font: FontId, color: COLORREF) -> Self {
        Self {
            text: text.to_string(),
            font,
            color,
            code_bg: true,
        }
    }
}

#[derive(Clone)]
enum LineKind {
    Text,
    Skeleton(f32),
    Dot,
    Number(usize),
    Bar,
    Kicker,
    Divider,
    Thinking,
    Takeaway,
}

#[derive(Clone)]
struct Line {
    y: f32,
    height: f32,
    indent: f32,
    runs: Vec<Run>,
    kind: LineKind,
    aux: Option<String>,
    text_x: Option<f32>,
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if is_wide(ch) || ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            tokens.push(ch.to_string());
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn append_run(line: &mut Vec<Run>, text: &str, template: &Run) {
    if let Some(last) = line.last_mut() {
        if last.font == template.font
            && last.color == template.color
            && last.code_bg == template.code_bg
        {
            last.text.push_str(text);
            return;
        }
    }
    line.push(Run {
        text: text.to_string(),
        font: template.font,
        color: template.color,
        code_bg: template.code_bg,
    });
}

fn finish_line(lines: &mut Vec<Vec<Run>>, current: &mut Vec<Run>, width: &mut f32) {
    if let Some(last) = current.last_mut() {
        let trimmed = last.text.trim_end().len();
        last.text.truncate(trimmed);
        if last.text.is_empty() {
            current.pop();
        }
    }
    if !current.is_empty() {
        lines.push(std::mem::take(current));
    }
    *width = 0.0;
}

fn wrap_runs(runs: &[Run], max_width: f32, dpi: u32) -> Vec<Vec<Run>> {
    let mut lines: Vec<Vec<Run>> = Vec::new();
    let mut current: Vec<Run> = Vec::new();
    let mut width = 0.0f32;
    for run in runs {
        for token in tokenize(&run.text) {
            let space = token.chars().all(|ch| ch.is_whitespace());
            if space && current.is_empty() {
                continue;
            }
            let tw = token_width(dpi, run.font, &token, space);
            if !space && width > 0.0 && width + tw > max_width {
                finish_line(&mut lines, &mut current, &mut width);
            }
            if !space && tw > max_width {
                for ch in token.chars() {
                    let piece = ch.to_string();
                    let cw = measure_width(dpi, run.font, &piece);
                    if width > 0.0 && width + cw > max_width {
                        finish_line(&mut lines, &mut current, &mut width);
                    }
                    append_run(&mut current, &piece, run);
                    width += cw;
                }
            } else {
                append_run(&mut current, &token, run);
                width += tw;
            }
        }
    }
    finish_line(&mut lines, &mut current, &mut width);
    lines
}

fn line_height(runs: &[Run]) -> f32 {
    let height = runs
        .iter()
        .map(|run| {
            let (size, _, _) = font_spec(run.font);
            size * line_factor(run.font)
        })
        .fold(14.0f32, f32::max);
    height
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HeaderIcon {
    Close,
    Pin,
    Stop,
    Retry,
    Copy,
    Check,
    Speaker,
}

#[derive(Clone, Copy, Debug)]
struct HeaderButton {
    rect: FRect,
    icon: HeaderIcon,
    click: SelectionResultClick,
}

#[derive(Clone, Debug)]
struct ActionButton {
    rect: FRect,
    label: String,
    click: SelectionResultClick,
}

#[derive(Clone, Debug)]
struct MenuItemLayout {
    rect: FRect,
    title: String,
    desc: String,
    badge: Option<&'static str>,
    selected: bool,
    click: SelectionResultClick,
}

#[derive(Clone, Debug)]
struct MenuLayout {
    rect: FRect,
    items: Vec<MenuItemLayout>,
    footer: String,
    footer_y: f32,
}

#[derive(Clone, Debug)]
struct FooterLayout {
    composer: FRect,
    send: FRect,
    edit: FRect,
    footnote_y: f32,
    ask_error_y: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
struct PartButton {
    rect: FRect,
    target: SpeechPart,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ResultHit {
    Outside,
    Header(usize),
    Chip,
    Lang,
    MenuItem(usize),
    MenuBlank,
    Part(usize),
    Action,
    Send,
    Composer,
    Body,
}

#[derive(Clone)]
struct Layout {
    width: f32,
    height: f32,
    content_left: f32,
    content_top: f32,
    body_bottom: f32,
    content_height: f32,
    lines: Vec<Line>,
    header_buttons: Vec<HeaderButton>,
    title: String,
    chip: Option<FRect>,
    chip_text: &'static str,
    chip_applied: bool,
    lang_row: Option<FRect>,
    menu: Option<MenuLayout>,
    part_buttons: Vec<PartButton>,
    action_button: Option<ActionButton>,
    footer: Option<FooterLayout>,
    kind: CardKind,
    target: TranslationTarget,
}

impl Layout {
    fn max_scroll(&self) -> f32 {
        (self.content_height - (self.body_bottom - self.content_top)).max(0.0)
    }

    fn hit(&self, x: f32, y: f32, scroll: f32) -> ResultHit {
        if !FRect::new(0.0, 0.0, self.width, self.height).contains(x, y) {
            return ResultHit::Outside;
        }
        for (index, button) in self.header_buttons.iter().enumerate() {
            if button.rect.contains(x, y) {
                return ResultHit::Header(index);
            }
        }
        if let Some(menu) = &self.menu {
            for (index, item) in menu.items.iter().enumerate() {
                if item.rect.contains(x, y) {
                    return ResultHit::MenuItem(index);
                }
            }
            if menu.rect.contains(x, y) {
                return ResultHit::MenuBlank;
            }
        }
        if let Some(chip) = self.chip {
            if chip.contains(x, y) {
                return ResultHit::Chip;
            }
        }
        if let Some(lang) = self.lang_row {
            if lang.contains(x, y) {
                return ResultHit::Lang;
            }
        }
        for (index, button) in self.part_buttons.iter().enumerate() {
            let rect = FRect::new(
                self.content_left + button.rect.x,
                self.content_top + button.rect.y - scroll,
                button.rect.w,
                button.rect.h,
            );
            if rect.y + rect.h > self.content_top
                && rect.y < self.body_bottom
                && rect.contains(x, y)
            {
                return ResultHit::Part(index);
            }
        }
        if let Some(button) = &self.action_button {
            let rect = FRect::new(
                self.content_left + button.rect.x,
                self.content_top + button.rect.y - scroll,
                button.rect.w,
                button.rect.h,
            );
            if rect.contains(x, y) {
                return ResultHit::Action;
            }
        }
        if let Some(footer) = &self.footer {
            if footer.send.contains(x, y) {
                return ResultHit::Send;
            }
            if footer.composer.contains(x, y) {
                return ResultHit::Composer;
            }
        }
        let left = self.content_left;
        let right = self.width - self.content_left;
        if x >= left && x <= right && y >= self.content_top && y <= self.body_bottom {
            return ResultHit::Body;
        }
        ResultHit::Outside
    }
}

struct Builder {
    lines: Vec<Line>,
    part_buttons: Vec<PartButton>,
    y: f32,
    width: f32,
    dpi: u32,
}

impl Builder {
    fn new(width: f32, dpi: u32) -> Self {
        Self {
            lines: Vec::new(),
            part_buttons: Vec::new(),
            y: 0.0,
            width,
            dpi,
        }
    }

    fn paragraph(
        &mut self,
        runs: Vec<Run>,
        indent: f32,
        kind: LineKind,
        gap_before: f32,
        gap_after: f32,
    ) {
        self.paragraph_with_margin(runs, indent, kind, gap_before, gap_after, 0.0);
    }

    fn paragraph_with_margin(
        &mut self,
        runs: Vec<Run>,
        indent: f32,
        kind: LineKind,
        gap_before: f32,
        gap_after: f32,
        right_margin: f32,
    ) {
        if runs.is_empty() {
            return;
        }
        self.y += gap_before;
        let max_width = (self.width - indent - right_margin - 2.0).max(24.0);
        let wrapped = wrap_runs(&runs, max_width, self.dpi);
        if wrapped.is_empty() {
            self.y -= gap_before;
            return;
        }
        for line_runs in wrapped {
            let height = line_height(&line_runs);
            self.lines.push(Line {
                y: self.y,
                height,
                indent,
                runs: line_runs,
                kind: kind.clone(),
                aux: None,
                text_x: None,
            });
            self.y += height;
        }
        self.y += gap_after;
    }

    /// 在刚加入的第一行右侧放一个朗读小喇叭；按钮与正文一起滚动。
    fn speaker_button(&mut self, line_index: usize, target: SpeechPart) {
        let Some(line) = self.lines.get(line_index) else {
            return;
        };
        let y = line.y + ((line.height - 20.0) * 0.5).max(0.0);
        self.part_buttons.push(PartButton {
            rect: FRect::new(self.width - 24.0, y, 20.0, 20.0),
            target,
        });
    }

    fn bullet(&mut self, runs: Vec<Run>, number: Option<usize>, gap_before: f32, gap_after: f32) {
        if runs.is_empty() {
            return;
        }
        self.y += gap_before;
        let indent = if number.is_some() { 22.0 } else { 16.0 };
        let max_width = (self.width - indent - 2.0).max(24.0);
        let wrapped = wrap_runs(&runs, max_width, self.dpi);
        for (index, line_runs) in wrapped.into_iter().enumerate() {
            let height = line_height(&line_runs);
            let kind = if index == 0 {
                match number {
                    Some(value) => LineKind::Number(value),
                    None => LineKind::Dot,
                }
            } else {
                LineKind::Text
            };
            self.lines.push(Line {
                y: self.y,
                height,
                indent,
                runs: line_runs,
                kind,
                aux: None,
                text_x: None,
            });
            self.y += height;
        }
        self.y += gap_after;
    }

    fn kicker(&mut self, text: &str, gap_before: f32, gap_after: f32) {
        self.paragraph(
            vec![Run::new(text, FontId::Kicker, MUTED)],
            0.0,
            LineKind::Kicker,
            gap_before,
            gap_after,
        );
    }

    fn divider(&mut self, gap_before: f32, gap_after: f32) {
        self.y += gap_before;
        self.lines.push(Line {
            y: self.y,
            height: 1.0,
            indent: 0.0,
            runs: Vec::new(),
            kind: LineKind::Divider,
            aux: None,
            text_x: None,
        });
        self.y += 1.0 + gap_after;
    }

    fn skeleton(&mut self, fraction: f32, gap_before: f32) {
        self.y += gap_before;
        self.lines.push(Line {
            y: self.y,
            height: 12.0,
            indent: 0.0,
            runs: vec![Run {
                text: String::new(),
                font: FontId::Body,
                color: SURFACE3,
                code_bg: false,
            }],
            kind: LineKind::Skeleton(fraction),
            aux: None,
            text_x: None,
        });
        self.y += 12.0;
    }

    fn thinking(&mut self, elapsed_ms: u64, gap_before: f32) {
        self.y += gap_before;
        self.lines.push(Line {
            y: self.y,
            height: 24.0,
            indent: 0.0,
            runs: vec![Run::new("正在思考…", FontId::Body, MUTED)],
            kind: LineKind::Thinking,
            aux: Some(format!("已用时 {:.1}s", elapsed_ms as f32 / 1000.0)),
            text_x: Some(24.0),
        });
        self.y += 24.0;
    }
}

fn inline_runs(inlines: &[Inline]) -> Vec<Run> {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text(text) => Run::new(text, FontId::Body, TEXT_SOFT),
            Inline::Strong(text) => Run::new(text, FontId::BodyStrong, TEXT),
            Inline::Code(text) => Run::code(text, FontId::Code, ACCENT),
        })
        .collect()
}

fn build_answer_content(builder: &mut Builder, card: &CardView, text: &str) {
    match card.action {
        SelectionAction::Translate => match parse_translation(text) {
            TranslationCard::Dictionary(dict) => {
                let headword = dict.headword.trim();
                if !headword.is_empty() {
                    let first_line = builder.lines.len();
                    builder.paragraph_with_margin(
                        vec![Run::new(headword, FontId::Headword, TEXT)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        4.0,
                        28.0,
                    );
                    builder.speaker_button(first_line, SpeechPart::Headword);
                }
                let mut phonetics = Vec::new();
                if !dict.phonetic_uk.trim().is_empty() {
                    phonetics.push(Run::new("英 ", FontId::Meta, MUTED));
                    phonetics.push(Run::new(
                        dict.phonetic_uk.trim(),
                        FontId::Phonetic,
                        TEXT_SOFT,
                    ));
                }
                if !dict.phonetic_us.trim().is_empty() {
                    if !phonetics.is_empty() {
                        phonetics.push(Run::new("   ", FontId::Meta, MUTED));
                    }
                    phonetics.push(Run::new("美 ", FontId::Meta, MUTED));
                    phonetics.push(Run::new(
                        dict.phonetic_us.trim(),
                        FontId::Phonetic,
                        TEXT_SOFT,
                    ));
                }
                if !phonetics.is_empty() {
                    let first_line = builder.lines.len();
                    builder.paragraph_with_margin(phonetics, 0.0, LineKind::Text, 0.0, 10.0, 28.0);
                    builder.speaker_button(first_line, SpeechPart::Phonetic);
                }
                let pos = dict.pos.trim();
                if !dict.meanings.is_empty() {
                    let first_line = builder.lines.len();
                    for (index, meaning) in dict.meanings.iter().enumerate() {
                        let mut runs = Vec::new();
                        if index == 0 && !pos.is_empty() {
                            runs.push(Run::new(pos, FontId::Pos, ACCENT));
                            runs.push(Run::new("  ", FontId::Pos, ACCENT));
                        }
                        runs.push(Run::new(meaning.trim(), FontId::Body, TEXT_SOFT));
                        if index == 0 {
                            builder.paragraph_with_margin(
                                runs,
                                0.0,
                                LineKind::Text,
                                0.0,
                                4.0,
                                28.0,
                            );
                        } else {
                            builder.paragraph(runs, 0.0, LineKind::Text, 0.0, 4.0);
                        }
                    }
                    builder.speaker_button(first_line, SpeechPart::Meaning);
                    builder.y += 2.0;
                } else if !pos.is_empty() {
                    builder.paragraph(
                        vec![Run::new(pos, FontId::Pos, ACCENT)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        6.0,
                    );
                }
                if !dict.collocations.is_empty() {
                    builder.kicker("常见搭配", 6.0, 6.0);
                    for (en, zh) in &dict.collocations {
                        let mut runs = vec![Run::new(en.trim(), FontId::BodyStrong, TEXT)];
                        if !zh.trim().is_empty() {
                            runs.push(Run::new("  ", FontId::Meta, MUTED));
                            runs.push(Run::new(zh.trim(), FontId::Small, MUTED));
                        }
                        builder.paragraph(runs, 0.0, LineKind::Text, 0.0, 5.0);
                    }
                }
                if !dict.examples.is_empty() {
                    builder.kicker("例句", 6.0, 6.0);
                    for (en, zh) in &dict.examples {
                        builder.paragraph(
                            vec![Run::new(en.trim(), FontId::Body, TEXT_SOFT)],
                            12.0,
                            LineKind::Bar,
                            0.0,
                            2.0,
                        );
                        if !zh.trim().is_empty() {
                            builder.paragraph(
                                vec![Run::new(zh.trim(), FontId::Small, MUTED)],
                                12.0,
                                LineKind::Bar,
                                0.0,
                                6.0,
                            );
                        } else {
                            builder.y += 4.0;
                        }
                    }
                }
                if headword.is_empty()
                    && dict.meanings.is_empty()
                    && dict.collocations.is_empty()
                    && dict.examples.is_empty()
                    && dict.phonetic_uk.trim().is_empty()
                    && dict.phonetic_us.trim().is_empty()
                {
                    builder.paragraph(
                        vec![Run::new("（没有可显示的译文）", FontId::Body, MUTED)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        0.0,
                    );
                }
            }
            TranslationCard::Sentence(translation) => {
                let trimmed = translation.trim();
                if trimmed.is_empty() {
                    builder.paragraph(
                        vec![Run::new("（没有可显示的译文）", FontId::Body, MUTED)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        0.0,
                    );
                } else {
                    for (index, part) in trimmed.split('\n').enumerate() {
                        let part = part.trim();
                        if part.is_empty() {
                            continue;
                        }
                        builder.paragraph(
                            vec![Run::new(part, FontId::Body, TEXT_SOFT)],
                            0.0,
                            LineKind::Text,
                            if index == 0 { 0.0 } else { 8.0 },
                            0.0,
                        );
                    }
                }
                if !card.source.trim().is_empty() {
                    builder.divider(12.0, 8.0);
                    builder.kicker("原文", 0.0, 4.0);
                    builder.paragraph(
                        vec![Run::new(card.source.trim(), FontId::Small, MUTED)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        0.0,
                    );
                }
            }
        },
        SelectionAction::Summarize => {
            let summary = parse_summary(text);
            if summary.points.is_empty() && summary.takeaway.is_none() {
                let raw = text.trim();
                if !raw.is_empty() {
                    builder.paragraph(
                        vec![Run::new(raw, FontId::Body, TEXT_SOFT)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        0.0,
                    );
                }
            } else {
                for (index, point) in summary.points.iter().enumerate() {
                    builder.bullet(
                        vec![Run::new(point.trim(), FontId::Body, TEXT_SOFT)],
                        None,
                        if index == 0 { 0.0 } else { 8.0 },
                        0.0,
                    );
                }
                if let Some(takeaway) = summary.takeaway {
                    if !takeaway.trim().is_empty() {
                        builder.y += 6.0 + 8.0;
                        builder.paragraph(
                            vec![
                                Run::new("结论  ", FontId::Kicker, ACCENT),
                                Run::new(takeaway.trim(), FontId::BodyStrong, TEXT),
                            ],
                            12.0,
                            LineKind::Takeaway,
                            0.0,
                            0.0,
                        );
                        builder.y += 8.0;
                    }
                }
            }
        }
        SelectionAction::AiSearch => {
            let blocks = parse_markdown(text);
            if blocks.is_empty() {
                let raw = text.trim();
                if !raw.is_empty() {
                    builder.paragraph(
                        vec![Run::new(raw, FontId::Body, TEXT_SOFT)],
                        0.0,
                        LineKind::Text,
                        0.0,
                        0.0,
                    );
                }
            } else {
                for block in blocks {
                    match block {
                        MarkdownBlock::Paragraph(inlines) => {
                            builder.paragraph(inline_runs(&inlines), 0.0, LineKind::Text, 0.0, 10.0)
                        }
                        MarkdownBlock::Bullet(inlines) => {
                            builder.bullet(inline_runs(&inlines), None, 0.0, 8.0);
                        }
                        MarkdownBlock::Ordered(number, inlines) => {
                            builder.bullet(inline_runs(&inlines), Some(number), 0.0, 8.0);
                        }
                    }
                }
            }
            builder.divider(8.0, 8.0);
            builder.paragraph(
                vec![Run::new(
                    "以上内容来自模型知识，未联网检索。",
                    FontId::Footnote,
                    FAINT,
                )],
                0.0,
                LineKind::Text,
                0.0,
                0.0,
            );
        }
    }
}

fn add_header_button(
    buttons: &mut Vec<HeaderButton>,
    bx: &mut f32,
    icon: HeaderIcon,
    click: SelectionResultClick,
) {
    buttons.push(HeaderButton {
        rect: FRect::new(*bx, 10.0, 28.0, 28.0),
        icon,
        click,
    });
    *bx -= 32.0;
}

fn build_action_button(label: &str, y: f32, click: SelectionResultClick, dpi: u32) -> ActionButton {
    let width = (measure_width(dpi, FontId::Button, label) + 32.0).max(72.0);
    ActionButton {
        rect: FRect::new(0.0, y, width, 32.0),
        label: label.to_string(),
        click,
    }
}

fn build_menu(
    card: &CardView,
    menu: Option<ResultMenu>,
    width: f32,
    chip: Option<FRect>,
    lang_row: Option<FRect>,
) -> Option<MenuLayout> {
    let menu = menu?;
    const MENU_W: f32 = 300.0;
    let pad = 6.0;
    match menu {
        ResultMenu::Context => {
            let anchor = chip.unwrap_or(FRect::new(16.0, 12.0, 88.0, 24.0));
            let x = anchor.x.min(width - 16.0 - MENU_W).max(16.0);
            let y = anchor.bottom() + 6.0;
            let item_h = 54.0;
            let mut items = Vec::new();
            for (index, mode) in [ContextMode::Smart, ContextMode::Strict]
                .into_iter()
                .enumerate()
            {
                items.push(MenuItemLayout {
                    rect: FRect::new(
                        x + 6.0,
                        y + pad + item_h * index as f32,
                        MENU_W - 12.0,
                        item_h,
                    ),
                    title: mode.label().to_string(),
                    desc: match mode {
                        ContextMode::Smart => "带入选区所在句段，前/后各最多 500 字",
                        ContextMode::Strict => "只发送选中的文字",
                    }
                    .to_string(),
                    badge: if mode == ContextMode::Smart {
                        Some("推荐")
                    } else {
                        None
                    },
                    selected: card.context_mode == mode,
                    click: SelectionResultClick::SetContext(mode),
                });
            }
            let footer_y = y + pad + item_h * 2.0 + 6.0;
            let height = footer_y + 14.0 + 6.0 - y;
            Some(MenuLayout {
                rect: FRect::new(x, y, MENU_W, height),
                items,
                footer: "切换后立即重新生成 · 选择会记住".to_string(),
                footer_y,
            })
        }
        ResultMenu::Language => {
            let anchor = lang_row.unwrap_or(FRect::new(16.0, 56.0, 160.0, 26.0));
            let x = anchor.x.min(width - 16.0 - MENU_W).max(16.0);
            let y = anchor.bottom() + 6.0;
            let item_h = 34.0;
            let mut items = Vec::new();
            for (index, target) in TranslationTarget::ALL.into_iter().enumerate() {
                items.push(MenuItemLayout {
                    rect: FRect::new(
                        x + 6.0,
                        y + pad + item_h * index as f32,
                        MENU_W - 12.0,
                        item_h,
                    ),
                    title: target.label().to_string(),
                    desc: String::new(),
                    badge: None,
                    selected: card.target == target,
                    click: SelectionResultClick::SetTarget(target),
                });
            }
            let footer_y = y + pad + item_h * 4.0 + 6.0;
            let height = footer_y + 14.0 + 6.0 - y;
            Some(MenuLayout {
                rect: FRect::new(x, y, MENU_W, height),
                items,
                footer: "切换后立即重新翻译".to_string(),
                footer_y,
            })
        }
    }
}

#[derive(Clone, Debug)]
struct VoiceItemLayout {
    rect: FRect,
    title: String,
    desc: String,
    badge: Option<&'static str>,
    selected: bool,
    index: Option<usize>,
}

#[derive(Clone, Debug)]
struct VoiceLayout {
    width: f32,
    height: f32,
    title_y: f32,
    items: Vec<VoiceItemLayout>,
    empty: Option<FRect>,
    sep_y: f32,
    footer: String,
    footer_y: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VoiceHit {
    Outside,
    Item(Option<usize>),
    Blank,
}

impl VoiceLayout {
    fn hit(&self, x: f32, y: f32) -> VoiceHit {
        if !FRect::new(0.0, 0.0, self.width, self.height).contains(x, y) {
            return VoiceHit::Outside;
        }
        for item in &self.items {
            if item.rect.contains(x, y) {
                return VoiceHit::Item(item.index);
            }
        }
        VoiceHit::Blank
    }
}

fn build_voice_layout(view: &VoiceMenuView) -> VoiceLayout {
    let width = VOICE_MENU_WIDTH;
    let pad = 6.0;
    let title_y = pad + 6.0;
    let mut y = pad + 30.0;
    let mut items = Vec::new();
    items.push(VoiceItemLayout {
        rect: FRect::new(pad, y, width - pad * 2.0, 54.0),
        title: "自动选择".to_string(),
        desc: "中文用中文声音，英文用英文声音".to_string(),
        badge: Some("推荐"),
        selected: view.selected.is_none(),
        index: None,
    });
    y += 54.0;
    let sep_y = y + 4.0;
    y += 9.0;
    let empty = if view.rows.is_empty() {
        let rect = FRect::new(pad, y, width - pad * 2.0, VOICE_EMPTY_HEIGHT);
        y += VOICE_EMPTY_HEIGHT;
        Some(rect)
    } else {
        for (index, row) in view.rows.iter().enumerate() {
            items.push(VoiceItemLayout {
                rect: FRect::new(pad, y, width - pad * 2.0, VOICE_ITEM_HEIGHT),
                title: row.name.clone(),
                desc: row.desc.clone(),
                badge: None,
                selected: view.selected == Some(index),
                index: Some(index),
            });
            y += VOICE_ITEM_HEIGHT;
        }
        None
    };
    let footer_y = y + 8.0;
    let height = footer_y + 18.0 + 10.0;
    VoiceLayout {
        width,
        height,
        title_y,
        items,
        empty,
        sep_y,
        footer: "右键「朗读」打开 · 选择会记住 · 实际列表以系统声音为准".to_string(),
        footer_y,
    }
}

fn compute_layout(card: &CardView, dpi: u32) -> Layout {
    let kind = CardKind::of(card);
    let width = RESULT_WIDTH as f32;
    let content_left = RESULT_PADDING as f32;
    let content_width = width - content_left * 2.0;
    let header_h = RESULT_HEADER_HEIGHT as f32;
    let streaming = matches!(
        &card.status,
        CardStatus::Answer {
            streaming: true,
            ..
        }
    );

    let mut header_buttons = Vec::new();
    let mut bx = width - 14.0 - 28.0;
    add_header_button(
        &mut header_buttons,
        &mut bx,
        HeaderIcon::Close,
        SelectionResultClick::Close,
    );
    add_header_button(
        &mut header_buttons,
        &mut bx,
        HeaderIcon::Pin,
        SelectionResultClick::TogglePin,
    );
    match kind {
        CardKind::Loading => {
            add_header_button(
                &mut header_buttons,
                &mut bx,
                HeaderIcon::Stop,
                SelectionResultClick::Stop,
            );
        }
        CardKind::Answer => {
            if streaming {
                add_header_button(
                    &mut header_buttons,
                    &mut bx,
                    HeaderIcon::Stop,
                    SelectionResultClick::Stop,
                );
            } else {
                add_header_button(
                    &mut header_buttons,
                    &mut bx,
                    HeaderIcon::Retry,
                    SelectionResultClick::Retry,
                );
                let icon = if card.copied {
                    HeaderIcon::Check
                } else {
                    HeaderIcon::Copy
                };
                add_header_button(
                    &mut header_buttons,
                    &mut bx,
                    icon,
                    SelectionResultClick::Copy,
                );
                add_header_button(
                    &mut header_buttons,
                    &mut bx,
                    HeaderIcon::Speaker,
                    SelectionResultClick::Speak(SpeechMark::Result),
                );
            }
        }
        CardKind::Error | CardKind::Unconfigured | CardKind::CopyError => {}
    }
    let leftmost_button = bx + 32.0;

    let title = match &card.status {
        CardStatus::Loading => card.action.busy_label(),
        CardStatus::Answer { .. } => card.action.label().to_string(),
        CardStatus::Error { .. } => card.action.error_title(),
        CardStatus::Unconfigured => card.action.label().to_string(),
        CardStatus::CopyError { .. } => "复制失败".to_string(),
    };
    let (chip, chip_text) = if kind == CardKind::CopyError {
        (None, "")
    } else {
        let text = if card.context_applied {
            "已带入上下文"
        } else {
            "严格选区"
        };
        let chip_w = measure_width(dpi, FontId::Chip, text) + 45.0;
        let title_x = 52.0;
        let natural = title_x + measure_width(dpi, FontId::Title, &title) + 16.0;
        let max_x = (leftmost_button - 8.0 - chip_w).max(title_x + 20.0);
        let x = natural.min(max_x);
        (Some(FRect::new(x, 12.0, chip_w, 24.0)), text)
    };

    let lang_row = if card.action == SelectionAction::Translate && kind != CardKind::CopyError {
        let target = card.target.label();
        let row_w = measure_width(dpi, FontId::Meta, "自动检测")
            + measure_width(dpi, FontId::BodyStrong, target)
            + 90.0;
        Some(FRect::new(content_left, header_h + 8.0, row_w, 26.0))
    } else {
        None
    };
    let content_top = if let Some(row) = lang_row {
        row.bottom() + 12.0
    } else {
        header_h + 12.0
    };

    let mut builder = Builder::new(content_width, dpi);
    let mut action_button: Option<ActionButton> = None;
    match &card.status {
        CardStatus::Loading => {
            builder.skeleton(0.82, 0.0);
            builder.skeleton(1.0, 10.0);
            builder.skeleton(0.64, 10.0);
            builder.thinking(card.elapsed_ms, 18.0);
            if card.elapsed_ms >= 8_000 {
                builder.paragraph(
                    vec![Run::new(
                        "首字等待较久，可停止后重试。",
                        FontId::Footnote,
                        WARN,
                    )],
                    0.0,
                    LineKind::Text,
                    8.0,
                    0.0,
                );
            }
        }
        CardStatus::Answer { text, streaming } => {
            if text.trim().is_empty() {
                builder.skeleton(0.82, 0.0);
                builder.skeleton(1.0, 10.0);
                builder.skeleton(0.64, 10.0);
                builder.thinking(card.elapsed_ms, 18.0);
                if card.elapsed_ms >= 8_000 {
                    builder.paragraph(
                        vec![Run::new(
                            "首字等待较久，可停止后重试。",
                            FontId::Footnote,
                            WARN,
                        )],
                        0.0,
                        LineKind::Text,
                        8.0,
                        0.0,
                    );
                }
            } else {
                build_answer_content(&mut builder, card, text);
                if *streaming {
                    builder.y += 2.0;
                }
            }
        }
        CardStatus::Error { message } => {
            let text = if message.trim().is_empty() {
                "请求失败，请重试。"
            } else {
                message.trim()
            };
            builder.paragraph(
                vec![Run::new(text, FontId::Body, TEXT_SOFT)],
                0.0,
                LineKind::Text,
                0.0,
                14.0,
            );
            action_button = Some(build_action_button(
                "重试",
                builder.y,
                SelectionResultClick::Retry,
                dpi,
            ));
            builder.y += 32.0;
        }
        CardStatus::Unconfigured => {
            builder.paragraph(
                vec![Run::new(
                    "请先在 AI 配置页填写接口地址、模型与密钥。",
                    FontId::Body,
                    TEXT_SOFT,
                )],
                0.0,
                LineKind::Text,
                0.0,
                14.0,
            );
            action_button = Some(build_action_button(
                "去配置",
                builder.y,
                SelectionResultClick::OpenConfig,
                dpi,
            ));
            builder.y += 32.0;
        }
        CardStatus::CopyError { message } => {
            let text = if message.trim().is_empty() {
                "复制失败，请重试。"
            } else {
                message.trim()
            };
            builder.paragraph(
                vec![Run::new(text, FontId::Body, TEXT_SOFT)],
                0.0,
                LineKind::Text,
                0.0,
                0.0,
            );
        }
    }
    let content_height = builder.y;
    let lines = builder.lines;
    let part_buttons = builder.part_buttons;

    let footer_enabled = kind == CardKind::Answer && !streaming;
    let footer_h = if footer_enabled {
        70.0 + if card.ask_error.is_some() { 18.0 } else { 0.0 }
    } else {
        0.0
    };
    let tail_gap = if footer_enabled { 12.0 } else { 14.0 };
    let mut height =
        (content_top + content_height + tail_gap + footer_h).max(RESULT_MIN_HEIGHT as f32);
    let menu = build_menu(card, card.menu, width, chip, lang_row);
    if let Some(menu) = &menu {
        height = height.max(menu.rect.bottom() + 12.0);
    }
    height = height.min(RESULT_MAX_HEIGHT as f32);

    let footer = if footer_enabled {
        let composer_y = height - footer_h;
        let composer = FRect::new(
            content_left,
            composer_y,
            content_width,
            RESULT_COMPOSER_HEIGHT as f32,
        );
        let send = FRect::new(
            width - content_left - 6.0 - 28.0,
            composer_y + 6.0,
            28.0,
            28.0,
        );
        let edit = FRect::new(
            composer.x + 12.0,
            composer_y + 9.0,
            (send.x - 8.0) - (composer.x + 12.0),
            22.0,
        );
        Some(FooterLayout {
            composer,
            send,
            edit,
            footnote_y: height - 24.0,
            ask_error_y: card
                .ask_error
                .as_ref()
                .map(|_| composer_y + RESULT_COMPOSER_HEIGHT as f32 + 4.0),
        })
    } else {
        None
    };
    let body_bottom = if footer.is_some() {
        height - footer_h - 12.0
    } else {
        height - 14.0
    };

    Layout {
        width,
        height,
        content_left,
        content_top,
        body_bottom,
        content_height,
        lines,
        header_buttons,
        title,
        chip,
        chip_text,
        chip_applied: card.context_applied,
        lang_row,
        menu,
        part_buttons,
        action_button,
        footer,
        kind,
        target: card.target,
    }
}

// ═══════════════════ 绘制基础（层窗口 + GDI） ═══════════════════
const ALL_FONTS: [FontId; FONT_COUNT] = [
    FontId::Tool,
    FontId::Title,
    FontId::Body,
    FontId::BodyStrong,
    FontId::Small,
    FontId::Meta,
    FontId::Kicker,
    FontId::Footnote,
    FontId::Headword,
    FontId::Phonetic,
    FontId::Pos,
    FontId::Code,
    FontId::Toast,
    FontId::Chip,
    FontId::Button,
    FontId::MenuTitle,
    FontId::MenuDesc,
    FontId::Composer,
];
const TOAST_ICON: COLORREF = rgb(180, 240, 225);
const ACCENT_MID: COLORREF = rgb(120, 184, 172);
const ACCENT_STRONG: COLORREF = rgb(12, 108, 93);
const ACCENT_CHIP_HOVER: COLORREF = rgb(219, 236, 231);
const WM_SETFONT_MSG: u32 = 0x0030;

struct Layer {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Layer {
    fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            if dc.0.is_null() {
                ReleaseDC(None, screen);
                return None;
            }
            let mut bits: *mut core::ffi::c_void = ptr::null_mut();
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
            let bitmap = match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(_) => {
                    let _ = DeleteDC(dc);
                    ReleaseDC(None, screen);
                    return None;
                }
            };
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            ReleaseDC(None, screen);
            let mut layer = Self {
                dc,
                bitmap,
                old,
                bits: bits.cast::<u32>(),
                width,
                height,
            };
            layer.clear_white();
            Some(layer)
        }
    }

    fn clear_white(&mut self) {
        self.pixels_mut().fill(0x00FF_FFFF);
    }

    fn pixels(&self) -> &[u32] {
        unsafe {
            std::slice::from_raw_parts(self.bits, (self.width as usize) * (self.height as usize))
        }
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe {
            std::slice::from_raw_parts_mut(
                self.bits,
                (self.width as usize) * (self.height as usize),
            )
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

struct FontSet {
    fonts: [HFONT; FONT_COUNT],
}

unsafe extern "system" fn enum_font_first(
    _lf: *const LOGFONTW,
    _tm: *const TEXTMETRICW,
    _ty: u32,
    lparam: LPARAM,
) -> i32 {
    if lparam.0 != 0 {
        *(lparam.0 as *mut bool) = true;
    }
    0
}

fn font_installed(face: &[u16]) -> bool {
    unsafe {
        let dc = GetDC(None);
        if dc.0.is_null() {
            return false;
        }
        let mut lf = LOGFONTW {
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        let n = face.len().min(lf.lfFaceName.len() - 1);
        lf.lfFaceName[..n].copy_from_slice(&face[..n]);
        let mut found = false;
        let _ = EnumFontFamiliesExW(
            dc,
            &lf,
            Some(enum_font_first),
            LPARAM(&mut found as *mut bool as isize),
            0,
        );
        ReleaseDC(None, dc);
        found
    }
}

/// 界面字体用 Microsoft YaHei UI：设计稿字体栈里的 Segoe UI Variable Text / Segoe UI
/// 在 GDI 下会把中文经字体链接放大到约 1.23 倍（13px 汉字前进 16px），
/// 既比设计稿变大变重，也让按字号估算宽度的折行溢出卡片；YaHei UI 的中英文宽度与字号一致。
fn ui_face_name() -> Vec<u16> {
    for name in ["Microsoft YaHei UI", "Segoe UI", "Segoe UI Variable Text"] {
        let wide = win::wide(name);
        if font_installed(&wide) {
            return wide;
        }
    }
    win::wide("Microsoft YaHei UI")
}

impl FontSet {
    fn new(dpi: u32) -> Self {
        let s = dpi.max(96) as f32 / 96.0;
        let ui_face = ui_face_name();
        let mono_face = win::wide("Consolas");
        let serif_face = win::wide("Georgia");
        let mut fonts = [HFONT(ptr::null_mut()); FONT_COUNT];
        for (index, id) in ALL_FONTS.iter().enumerate() {
            let (size, weight, face) = font_spec(*id);
            let face_ptr = match face {
                Face::Ui | Face::Phonetic => ui_face.as_ptr(),
                Face::Mono => mono_face.as_ptr(),
                Face::Serif => serif_face.as_ptr(),
            };
            let height_px = -(((size * s).round() as i32).max(8));
            fonts[index] = unsafe {
                CreateFontW(
                    height_px,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    PCWSTR(face_ptr),
                )
            };
        }
        Self { fonts }
    }

    fn font(&self, id: FontId) -> HFONT {
        self.fonts[id as usize]
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        unsafe {
            for font in self.fonts {
                if !font.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                }
            }
        }
    }
}

/// 阴影/抗锯齿预计算表：每个像素的覆盖率与外部阴影等效 alpha，
/// 只在窗口尺寸或 DPI 变化时重建，绘制时不再逐像素求 exp。
struct ShadowMask {
    cov: Vec<f32>,
    outside: Vec<f32>,
}

impl ShadowMask {
    fn build(
        width: i32,
        height: i32,
        origin: (f32, f32),
        sd: &dyn Fn(f32, f32) -> f32,
        shadows: &[(f32, f32, f32, f32)],
    ) -> Self {
        let count = (width as usize) * (height as usize);
        let mut mask = Self {
            cov: vec![0.0f32; count],
            outside: vec![0.0f32; count],
        };
        mask.fill_rows(width, 0, height, origin, sd, shadows);
        mask
    }

    /// 高度变化时复用顶部已算好的行：只重算底部受阴影/底边影响的部分。
    fn rebuild_rows(
        &mut self,
        width: i32,
        height: i32,
        origin: (f32, f32),
        sd: &dyn Fn(f32, f32) -> f32,
        shadows: &[(f32, f32, f32, f32)],
        from_y: i32,
    ) {
        let count = (width as usize) * (height as usize);
        self.cov.resize(count, 0.0);
        self.outside.resize(count, 0.0);
        self.fill_rows(width, from_y.clamp(0, height), height, origin, sd, shadows);
    }

    fn fill_rows(
        &mut self,
        width: i32,
        from_y: i32,
        height: i32,
        origin: (f32, f32),
        sd: &dyn Fn(f32, f32) -> f32,
        shadows: &[(f32, f32, f32, f32)],
    ) {
        for iy in from_y..height {
            for ix in 0..width {
                let idx = (iy as usize) * (width as usize) + ix as usize;
                let px = ix as f32 + 0.5 - origin.0;
                let py = iy as f32 + 0.5 - origin.1;
                let pixel_cov = (0.5 - sd(px, py)).clamp(0.0, 1.0);
                if pixel_cov >= 1.0 {
                    self.cov[idx] = 1.0;
                    self.outside[idx] = 0.0;
                    continue;
                }
                let mut s_alpha = 0.0f32;
                for &(dx, dy, sigma, alpha) in shadows {
                    let ds = sd(px - dx, py - dy);
                    if ds > sigma * 2.5 {
                        continue;
                    }
                    let c = norm_cdf(-ds / sigma.max(0.01));
                    s_alpha = 1.0 - (1.0 - s_alpha) * (1.0 - alpha * c);
                }
                if pixel_cov <= 0.0 && s_alpha <= 0.002 {
                    self.cov[idx] = 0.0;
                    self.outside[idx] = 0.0;
                    continue;
                }
                self.cov[idx] = pixel_cov;
                self.outside[idx] = s_alpha * (1.0 - pixel_cov);
            }
        }
    }
}

/// 工具条/结果卡各自复用的绘制资源：内容 DIB、输出 DIB、字体与阴影表。
struct PaintBuffer {
    dpi: u32,
    width: i32,
    height: i32,
    /// 内容/输出 DIB 的物理高度上限：流式增长只改活动高度，不再反复重建 DIB。
    capacity: i32,
    content: Layer,
    output: Layer,
    fonts: FontSet,
    mask: ShadowMask,
}

impl PaintBuffer {
    fn allocate(
        dpi: u32,
        width: i32,
        height: i32,
        capacity: i32,
        fonts: Option<FontSet>,
    ) -> Option<Self> {
        let content = Layer::new(width, capacity)?;
        let output = Layer::new(width, capacity)?;
        Some(Self {
            dpi,
            width,
            height,
            capacity,
            content,
            output,
            fonts: fonts.unwrap_or_else(|| FontSet::new(dpi)),
            mask: ShadowMask {
                cov: Vec::new(),
                outside: Vec::new(),
            },
        })
    }
}

thread_local! {
    static TOOLBAR_PAINT: RefCell<Option<PaintBuffer>> = const { RefCell::new(None) };
    static RESULT_PAINT: RefCell<Option<PaintBuffer>> = const { RefCell::new(None) };
    static VOICE_PAINT: RefCell<Option<PaintBuffer>> = const { RefCell::new(None) };
    static TOOLBAR_TOAST_SHOWN: RefCell<Option<ToastSignature>> = const { RefCell::new(None) };
}

fn release_paint_buffers() {
    TOOLBAR_PAINT.with(|cell| *cell.borrow_mut() = None);
    RESULT_PAINT.with(|cell| *cell.borrow_mut() = None);
    VOICE_PAINT.with(|cell| *cell.borrow_mut() = None);
    TOOLBAR_TOAST_SHOWN.with(|cell| *cell.borrow_mut() = None);
}

struct Draw<'a> {
    layer: &'a Layer,
    fonts: &'a FontSet,
    ox: i32,
    oy: i32,
    s: f32,
}

impl<'a> Draw<'a> {
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> RECT {
        RECT {
            left: self.ox + (x * self.s).round() as i32,
            top: self.oy + (y * self.s).round() as i32,
            right: self.ox + ((x + w) * self.s).round() as i32,
            bottom: self.oy + ((y + h) * self.s).round() as i32,
        }
    }

    /// 逐像素用覆盖率函数把颜色以 src-over 混进内容 DIB。
    fn paint<F: Fn(f32, f32) -> f32>(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: COLORREF,
        alpha: F,
    ) {
        let left = ((self.ox as f32 + x0 * self.s).floor() as i32 - 1).max(0);
        let top = ((self.oy as f32 + y0 * self.s).floor() as i32 - 1).max(0);
        let right = ((self.ox as f32 + x1 * self.s).ceil() as i32 + 1).min(self.layer.width - 1);
        let bottom = ((self.oy as f32 + y1 * self.s).ceil() as i32 + 1).min(self.layer.height - 1);
        if left > right || top > bottom {
            return;
        }
        let color = color.0;
        let sr = (color & 0xFF) as f32;
        let sg = ((color >> 8) & 0xFF) as f32;
        let sb = ((color >> 16) & 0xFF) as f32;
        let s = self.s;
        let ox = self.ox as f32;
        let oy = self.oy as f32;
        let width = self.layer.width;
        let bits = self.layer.bits;
        unsafe {
            for py in top..=bottom {
                let ly = (py as f32 + 0.5 - oy) / s;
                for px in left..=right {
                    let lx = (px as f32 + 0.5 - ox) / s;
                    let cov = alpha(lx, ly).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        continue;
                    }
                    let idx = (py * width + px) as usize;
                    let dst = *bits.add(idx);
                    if cov >= 1.0 {
                        *bits.add(idx) = (sr as u32) | ((sg as u32) << 8) | ((sb as u32) << 16);
                    } else {
                        let inv = 1.0 - cov;
                        let db = (dst & 0xFF) as f32;
                        let dg = ((dst >> 8) & 0xFF) as f32;
                        let dr = ((dst >> 16) & 0xFF) as f32;
                        let b = (sb * cov + db * inv).round() as u32;
                        let g = (sg * cov + dg * inv).round() as u32;
                        let r = (sr * cov + dr * inv).round() as u32;
                        *bits.add(idx) = (b & 0xFF) | ((g & 0xFF) << 8) | ((r & 0xFF) << 16);
                    }
                }
            }
        }
    }

    fn fill_sd<F: Fn(f32, f32) -> f32>(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: COLORREF,
        sd: F,
    ) {
        let s = self.s;
        self.paint(x0, y0, x1, y1, color, |lx, ly| {
            (0.5 - sd(lx, ly) * s).clamp(0.0, 1.0)
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn round(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Option<COLORREF>,
        border: Option<(COLORREF, f32)>,
    ) {
        if w <= 0.0 || h <= 0.0 || (fill.is_none() && border.is_none()) {
            return;
        }
        let r = radius.clamp(0.0, w.min(h) * 0.5);
        let s = self.s;
        if let Some(color) = fill {
            self.paint(x, y, x + w, y + h, color, |lx, ly| {
                (0.5 - sd_round_rect(lx, ly, x, y, w, h, r) * s).clamp(0.0, 1.0)
            });
        }
        if let Some((color, bw)) = border {
            let bw = bw.max(0.5);
            self.paint(x, y, x + w, y + h, color, move |lx, ly| {
                let d = sd_round_rect(lx, ly, x, y, w, h, r);
                let outer = (0.5 - d * s).clamp(0.0, 1.0);
                let inner = (0.5 - (d + bw) * s).clamp(0.0, 1.0);
                (outer - inner).clamp(0.0, 1.0)
            });
        }
    }

    /// 只画 1px 圆角边框（内部由内容 DIB 的白色底承担），按上/下/左/右四条带分区采样，
    /// 避免整张卡片逐像素求 SDF。
    #[allow(clippy::too_many_arguments)]
    fn round_border(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: COLORREF, bw: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = radius.clamp(0.0, w.min(h) * 0.5);
        let bw = bw.max(0.5);
        let s = self.s;
        let band = |lx: f32, ly: f32| -> f32 {
            let d = sd_round_rect(lx, ly, x, y, w, h, r);
            let outer = (0.5 - d * s).clamp(0.0, 1.0);
            let inner = (0.5 - (d + bw) * s).clamp(0.0, 1.0);
            (outer - inner).clamp(0.0, 1.0)
        };
        let cap_y = (r + bw + 1.0).min(h * 0.5);
        let cap_x = (r + bw + 1.0).min(w * 0.5);
        self.paint(x, y, x + w, y + cap_y, color, band);
        self.paint(x, y + h - cap_y, x + w, y + h, color, band);
        self.paint(x, y + cap_y, x + cap_x, y + h - cap_y, color, band);
        self.paint(x + w - cap_x, y + cap_y, x + w, y + h - cap_y, color, band);
    }

    /// 居中描边：线宽一半在轮廓内、一半在外。
    #[allow(clippy::too_many_arguments)]
    fn round_outline(
        &self,
        color: COLORREF,
        width: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    ) {
        let r = radius.clamp(0.0, w.min(h) * 0.5);
        let half = width.max(0.5) * 0.5;
        let s = self.s;
        self.paint(
            x - half,
            y - half,
            x + w + half,
            y + h + half,
            color,
            move |lx, ly| {
                let d = sd_round_rect(lx, ly, x, y, w, h, r).abs();
                (0.5 - (d - half) * s).clamp(0.0, 1.0)
            },
        );
    }

    fn circle_fill(&self, cx: f32, cy: f32, radius: f32, color: COLORREF) {
        self.fill_sd(
            cx - radius,
            cy - radius,
            cx + radius,
            cy + radius,
            color,
            |lx, ly| ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt() - radius,
        );
    }

    fn circle_outline(&self, cx: f32, cy: f32, radius: f32, color: COLORREF, width: f32) {
        let half = width.max(0.5) * 0.5;
        let s = self.s;
        self.paint(
            cx - radius - half,
            cy - radius - half,
            cx + radius + half,
            cy + radius + half,
            color,
            move |lx, ly| {
                let d = (((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt() - radius).abs();
                (0.5 - (d - half) * s).clamp(0.0, 1.0)
            },
        );
    }

    fn line(&self, color: COLORREF, width: f32, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.stroke(color, width, &[(x1, y1), (x2, y2)]);
    }

    fn polyline(&self, color: COLORREF, width: f32, pts: &[(f32, f32)]) {
        self.stroke(color, width, pts);
    }

    /// 圆头圆角折线：每段距离取最小，端点自然形成圆帽，折点形成圆角。
    fn stroke(&self, color: COLORREF, width: f32, pts: &[(f32, f32)]) {
        if pts.len() < 2 {
            return;
        }
        let half = width.max(0.5) * 0.5;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in pts {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let s = self.s;
        self.paint(
            min_x - half,
            min_y - half,
            max_x + half,
            max_y + half,
            color,
            move |lx, ly| {
                let d = dist_polyline(lx, ly, pts);
                (0.5 - (d - half) * s).clamp(0.0, 1.0)
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        font: FontId,
        color: COLORREF,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        flags: DRAW_TEXT_FORMAT,
    ) {
        if text.is_empty() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let mut rect = self.r(x, y, w, h);
        unsafe {
            let old = SelectObject(self.layer.dc, HGDIOBJ(self.fonts.font(font).0));
            SetTextColor(self.layer.dc, color);
            SetBkMode(self.layer.dc, TRANSPARENT);
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(self.layer.dc, &mut wide, &mut rect, flags);
            SelectObject(self.layer.dc, old);
        }
    }

    fn measure(&self, font: FontId, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT::default();
        unsafe {
            let old = SelectObject(self.layer.dc, HGDIOBJ(self.fonts.font(font).0));
            DrawTextW(
                self.layer.dc,
                &mut wide,
                &mut rect,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(self.layer.dc, old);
        }
        (rect.right - rect.left) as f32 / self.s
    }

    fn spinner(&self, cx: f32, cy: f32, radius: f32, phase: f32) {
        let steps = 18;
        let mut pts = Vec::with_capacity(steps + 1);
        for step in 0..=steps {
            let angle = phase + (step as f32 / steps as f32) * 1.5 * PI;
            pts.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
        }
        self.polyline(ACCENT, 1.8, &pts);
    }

    fn icon(&self, kind: Icon, cx: f32, cy: f32, size: f32, color: COLORREF) {
        let k = size / 24.0;
        let p = |vx: f32, vy: f32| (cx - size * 0.5 + vx * k, cy - size * 0.5 + vy * k);
        let sw = (1.7 * k).max(1.0);
        match kind {
            Icon::AiSearch => {
                let (x, y) = p(11.0, 11.0);
                self.circle_outline(x, y, 6.0 * k, color, sw);
                self.stroke(color, sw, &[p(16.2, 16.2), p(20.0, 20.0)]);
                let star = [
                    p(11.0, 8.2),
                    p(11.8, 10.4),
                    p(14.0, 11.2),
                    p(11.8, 12.0),
                    p(11.0, 14.2),
                    p(10.2, 12.0),
                    p(8.0, 11.2),
                    p(10.2, 10.4),
                    p(11.0, 8.2),
                ];
                self.stroke(color, sw * 0.9, &star);
            }
            Icon::Translate => {
                self.stroke(color, sw, &[p(4.0, 6.0), p(11.0, 6.0)]);
                self.stroke(color, sw, &[p(7.5, 4.0), p(7.5, 6.0)]);
                let curve = |a: (f32, f32),
                             b: (f32, f32),
                             c: (f32, f32),
                             d: (f32, f32)|
                 -> Vec<(f32, f32)> {
                    let mut pts = Vec::with_capacity(13);
                    for i in 0..=12 {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        let x = u * u * u * a.0
                            + 3.0 * u * u * t * b.0
                            + 3.0 * u * t * t * c.0
                            + t * t * t * d.0;
                        let y = u * u * u * a.1
                            + 3.0 * u * u * t * b.1
                            + 3.0 * u * t * t * c.1
                            + t * t * t * d.1;
                        pts.push(p(x, y));
                    }
                    pts
                };
                self.stroke(
                    color,
                    sw,
                    &curve((4.5, 6.0), (5.1, 9.0), (6.9, 11.4), (9.5, 12.6)),
                );
                self.stroke(
                    color,
                    sw,
                    &curve((10.5, 6.0), (10.1, 9.0), (8.3, 11.5), (5.5, 12.8)),
                );
                self.stroke(color, sw, &[p(13.0, 19.0), p(16.5, 10.0), p(20.0, 19.0)]);
                self.stroke(color, sw, &[p(14.3, 16.0), p(18.7, 16.0)]);
            }
            Icon::Summarize => {
                self.stroke(color, sw, &[p(5.0, 7.0), p(19.0, 7.0)]);
                self.stroke(color, sw, &[p(5.0, 12.0), p(15.0, 12.0)]);
                self.stroke(color, sw, &[p(5.0, 17.0), p(12.0, 17.0)]);
            }
            Icon::Copy => {
                let mut back = vec![p(5.0, 15.0), p(5.0, 6.0)];
                for i in 0..=6 {
                    let a = PI + (i as f32 / 6.0) * (PI * 0.5);
                    back.push(p(7.0 + 2.0 * a.cos(), 6.0 + 2.0 * a.sin()));
                }
                back.push(p(16.0, 4.0));
                self.stroke(color, sw, &back);
                let (front_x, front_y) = p(9.0, 9.0);
                self.round_outline(color, sw, front_x, front_y, 11.0 * k, 11.0 * k, 2.0 * k);
            }
            Icon::Check => {
                self.stroke(color, sw, &[p(5.0, 12.5), p(9.5, 17.0), p(19.0, 7.5)]);
            }
            Icon::Close => {
                self.stroke(color, sw, &[p(6.0, 6.0), p(18.0, 18.0)]);
                self.stroke(color, sw, &[p(18.0, 6.0), p(6.0, 18.0)]);
            }
            Icon::Pin => {
                self.stroke(color, sw, &[p(8.0, 4.0), p(16.0, 4.0)]);
                self.stroke(color, sw, &[p(10.0, 4.0), p(10.0, 11.0)]);
                self.stroke(color, sw, &[p(14.0, 4.0), p(14.0, 11.0)]);
                self.stroke(color, sw, &[p(8.0, 11.0), p(16.0, 11.0)]);
                self.stroke(color, sw, &[p(12.0, 11.0), p(12.0, 20.0)]);
            }
            Icon::Retry => {
                let mut pts = Vec::new();
                for step in 0..=28 {
                    let angle = (30.0 + step as f32 * (312.0 / 28.0)) * PI / 180.0;
                    pts.push((cx + 7.0 * k * angle.cos(), cy + 7.0 * k * angle.sin()));
                }
                self.stroke(color, sw, &pts);
                self.stroke(color, sw, &[p(19.0, 4.0), p(19.0, 8.0), p(15.0, 8.0)]);
            }
            Icon::Stop => {
                let (x, y) = p(7.0, 7.0);
                self.round(x, y, 10.0 * k, 10.0 * k, 2.0 * k, Some(color), None);
            }
            Icon::ArrowUp => {
                self.stroke(color, sw, &[p(12.0, 19.0), p(12.0, 5.0)]);
                self.stroke(color, sw, &[p(6.0, 11.0), p(12.0, 5.0), p(18.0, 11.0)]);
            }
            Icon::Globe => {
                let (gx, gy) = p(12.0, 12.0);
                self.circle_outline(gx, gy, 8.0 * k, color, sw);
                self.stroke(color, sw, &[p(4.0, 12.0), p(20.0, 12.0)]);
                let mut pts = Vec::new();
                for step in 0..=24 {
                    let angle = step as f32 * 2.0 * PI / 24.0;
                    pts.push((gx + 3.4 * k * angle.cos(), gy + 8.0 * k * angle.sin()));
                }
                self.stroke(color, sw, &pts);
            }
            Icon::ChevronDown => {
                self.stroke(color, sw, &[p(6.0, 9.0), p(12.0, 15.0), p(18.0, 9.0)]);
            }
            Icon::ArrowRight => {
                self.stroke(color, sw, &[p(5.0, 12.0), p(19.0, 12.0)]);
                self.stroke(color, sw, &[p(14.0, 7.0), p(19.0, 12.0), p(14.0, 17.0)]);
            }
            Icon::Sparkles => {
                let star = [
                    p(12.0, 3.0),
                    p(13.7, 7.3),
                    p(18.0, 9.0),
                    p(13.7, 10.7),
                    p(12.0, 15.0),
                    p(10.3, 10.7),
                    p(6.0, 9.0),
                    p(10.3, 7.3),
                    p(12.0, 3.0),
                ];
                self.stroke(color, sw * 0.85, &star);
                let small = [
                    p(19.0, 15.0),
                    p(19.8, 17.2),
                    p(22.0, 18.0),
                    p(19.8, 18.8),
                    p(19.0, 21.0),
                    p(18.2, 18.8),
                    p(16.0, 18.0),
                    p(18.2, 17.2),
                    p(19.0, 15.0),
                ];
                self.stroke(color, sw * 0.75, &small);
            }
            Icon::Frame => {
                self.stroke(color, sw, &[p(4.0, 8.0), p(4.0, 5.0), p(8.0, 5.0)]);
                self.stroke(color, sw, &[p(20.0, 8.0), p(20.0, 5.0), p(16.0, 5.0)]);
                self.stroke(color, sw, &[p(4.0, 16.0), p(4.0, 19.0), p(8.0, 19.0)]);
                self.stroke(color, sw, &[p(20.0, 16.0), p(20.0, 19.0), p(16.0, 19.0)]);
            }
            Icon::Speaker => {
                self.stroke(
                    color,
                    sw,
                    &[
                        p(5.0, 10.0),
                        p(8.0, 10.0),
                        p(12.0, 7.0),
                        p(12.0, 17.0),
                        p(8.0, 14.0),
                        p(5.0, 14.0),
                        p(5.0, 10.0),
                    ],
                );
                let wave = |center_x: f32, radius: f32, half_chord: f32| -> Vec<(f32, f32)> {
                    let half = (half_chord / radius).asin();
                    (0..=12)
                        .map(|step| {
                            let angle = -half + (step as f32 / 12.0) * 2.0 * half;
                            p(center_x + radius * angle.cos(), 12.0 + radius * angle.sin())
                        })
                        .collect()
                };
                let inner_x = 15.5 - (4.0f32 * 4.0 - 2.5 * 2.5).sqrt();
                let outer_x = 18.0 - (7.5f32 * 7.5 - 5.0 * 5.0).sqrt();
                self.stroke(color, sw * 0.9, &wave(inner_x, 4.0, 2.5));
                self.stroke(color, sw * 0.9, &wave(outer_x, 7.5, 5.0));
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Icon {
    AiSearch,
    Translate,
    Summarize,
    Copy,
    Check,
    Close,
    Pin,
    Retry,
    Stop,
    ArrowUp,
    Globe,
    ChevronDown,
    ArrowRight,
    Sparkles,
    Frame,
    Speaker,
}

fn margin_px(margin: (i32, i32, i32, i32), dpi: u32) -> (i32, i32, i32, i32) {
    (
        scale(dpi, margin.0),
        scale(dpi, margin.1),
        scale(dpi, margin.2),
        scale(dpi, margin.3),
    )
}

fn erf_approx(x: f32) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0
        - (((((1.0614054 * t - 1.453152) * t) + 1.4214137) * t - 0.28449673) * t + 0.2548296)
            * t
            * (-x * x).exp();
    sign * y
}

fn norm_cdf(x: f32) -> f32 {
    0.5 * (1.0 + erf_approx(x / std::f32::consts::SQRT_2))
}

fn sd_round_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let qx = (px - cx).abs() - (w * 0.5 - r);
    let qy = (py - cy).abs() - (h * 0.5 - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// 旋转 45° 的正方形（工具条底部小箭头），半边长 half。
fn sd_rotated_square(px: f32, py: f32, cx: f32, cy: f32, half: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let u = (dx + dy) * std::f32::consts::FRAC_1_SQRT_2;
    let v = (dy - dx) * std::f32::consts::FRAC_1_SQRT_2;
    let qx = u.abs() - half;
    let qy = v.abs() - half;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0)
}

fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let qx = px - (ax + dx * t);
    let qy = py - (ay + dy * t);
    (qx * qx + qy * qy).sqrt()
}

fn dist_polyline(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut best = f32::MAX;
    for pair in pts.windows(2) {
        let d = dist_segment(px, py, pair[0].0, pair[0].1, pair[1].0, pair[1].1);
        best = best.min(d);
    }
    best
}

/// 把内容 DIB 与预计算阴影表合成为预乘 RGBA 输出，再提交给层窗口。
fn present(buffer: &mut PaintBuffer, hwnd: HWND, screen_rect: &RECT) {
    let src = buffer.content.pixels();
    let dst = buffer.output.pixels_mut();
    let covs = &buffer.mask.cov;
    let outs = &buffer.mask.outside;
    let count = (buffer.width as usize) * (buffer.height as usize);
    debug_assert_eq!(count, covs.len());
    debug_assert_eq!(count, outs.len());
    for idx in 0..count {
        let cov = covs[idx];
        if cov >= 1.0 {
            dst[idx] = (src[idx] & 0x00FF_FFFF) | 0xFF00_0000;
            continue;
        }
        let outside = outs[idx];
        if cov <= 0.0 && outside <= 0.0 {
            dst[idx] = 0;
            continue;
        }
        let p = src[idx];
        let b = (p & 0xFF) as f32;
        let g = ((p >> 8) & 0xFF) as f32;
        let r = ((p >> 16) & 0xFF) as f32;
        let out_a = (cov + outside).clamp(0.0, 1.0);
        let out_r = (r * cov + SHADOW.0 * outside).clamp(0.0, 255.0) as u32;
        let out_g = (g * cov + SHADOW.1 * outside).clamp(0.0, 255.0) as u32;
        let out_b = (b * cov + SHADOW.2 * outside).clamp(0.0, 255.0) as u32;
        let a = (out_a * 255.0).round() as u32;
        dst[idx] = out_b | (out_g << 8) | (out_r << 16) | (a.min(255) << 24);
    }
    let w = buffer.width;
    let h = buffer.height;
    unsafe {
        let screen = GetDC(None);
        let size = SIZE { cx: w, cy: h };
        let dst = POINT {
            x: screen_rect.left,
            y: screen_rect.top,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen),
            Some(&dst),
            Some(&size),
            Some(buffer.output.dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        ReleaseDC(None, screen);
    }
}

struct ToolbarSnapshot {
    rect: RECT,
    screen_rect: RECT,
    dpi: u32,
    mode: ToolbarMode,
    hover: Option<ToolbarButton>,
    pressed: Option<ToolbarButton>,
    phase: f32,
    speaking: bool,
    notice: Option<String>,
}

fn paint_toolbar(hwnd: HWND, t: &ToolbarSnapshot) {
    let dpi = t.dpi.max(96);
    let s = dpi as f32 / 96.0;
    let card_w = t.rect.right - t.rect.left;
    let card_h = t.rect.bottom - t.rect.top;
    if card_w <= 0 || card_h <= 0 {
        return;
    }
    let (ml, mt, mr, mb) = margin_px(TOOLBAR_SHADOW_MARGIN, dpi);
    let width = card_w + ml + mr;
    let height = card_h + mt + mb;
    TOOLBAR_PAINT.with(|cell| {
        let mut slot = cell.borrow_mut();
        let canvas_ok = slot.as_ref().is_some_and(|buffer| {
            buffer.dpi == dpi && buffer.width == width && buffer.capacity >= height
        });
        if !canvas_ok {
            let fonts = slot.take().filter(|b| b.dpi == dpi).map(|b| b.fonts);
            *slot = PaintBuffer::allocate(dpi, width, height, height, fonts);
        }
        let Some(buffer) = slot.as_mut() else {
            return;
        };
        buffer.width = width;
        buffer.height = height;
        let count = (width as usize) * (height as usize);
        let mut needs_mask = buffer.mask.cov.len() != count;
        buffer.content.pixels_mut()[..count].fill(0x00FF_FFFF);
        let body_w = TOOLBAR_WIDTH as f32;
        let body_h = TOOLBAR_BODY_HEIGHT as f32;
        let caret_half = 4.5;
        let caret_cx = body_w * 0.5;
        let caret_cy = body_h - 0.5;
        let caret_tip = caret_half * std::f32::consts::SQRT_2;
        let mut toast_px: Option<(f32, f32, f32, f32)> = None;
        {
            let d = Draw {
                layer: &buffer.content,
                fonts: &buffer.fonts,
                ox: ml,
                oy: mt,
                s,
            };
            d.round_border(0.0, 0.0, body_w, body_h, 14.0, BORDER, 1.0);
            // 设计稿：9px 方形旋转 45°，与胶囊底边共用边框，等同 CSS `::after`。
            d.fill_sd(
                caret_cx - 7.0,
                caret_cy - 7.0,
                caret_cx + 7.0,
                caret_cy + 7.0,
                SURFACE,
                |lx, ly| sd_rotated_square(lx, ly, caret_cx, caret_cy, caret_half),
            );
            d.stroke(
                BORDER,
                1.0,
                &[
                    (caret_cx - caret_tip, caret_cy),
                    (caret_cx, caret_cy + caret_tip),
                    (caret_cx + caret_tip, caret_cy),
                ],
            );
            match &t.mode {
                ToolbarMode::Normal | ToolbarMode::CopyDone => {
                    let done = matches!(t.mode, ToolbarMode::CopyDone);
                    for (button, rect) in crate::core::selection::button_rects(dpi) {
                        let x0 = rect.left as f32 / s;
                        let y0 = rect.top as f32 / s;
                        let w = (rect.right - rect.left) as f32 / s;
                        let h = (rect.bottom - rect.top) as f32 / s;
                        let hovered = t.hover == Some(button);
                        let pressed = t.pressed == Some(button);
                        if pressed {
                            d.round(x0, y0, w, h, 10.0, Some(SURFACE3), None);
                        } else if hovered {
                            d.round(x0, y0, w, h, 10.0, Some(SURFACE2), None);
                        }
                        let is_done = done && button == ToolbarButton::Copy;
                        let speaking_here = button == ToolbarButton::Speak && t.speaking;
                        let label = if speaking_here {
                            "停止"
                        } else {
                            button.label()
                        };
                        let label_w = d.measure(FontId::Tool, label);
                        let total = 16.0 + 6.0 + label_w;
                        let start = x0 + ((w - total) * 0.5).max(0.0);
                        let cy = y0 + h * 0.5;
                        let color = if is_done {
                            SUCCESS
                        } else if speaking_here {
                            DANGER
                        } else if pressed || hovered || button == ToolbarButton::AiSearch {
                            ACCENT
                        } else {
                            TEXT_SOFT
                        };
                        let icon = if speaking_here {
                            Icon::Stop
                        } else {
                            match button {
                                ToolbarButton::AiSearch => Icon::AiSearch,
                                ToolbarButton::Translate => Icon::Translate,
                                ToolbarButton::Summarize => Icon::Summarize,
                                ToolbarButton::Copy => {
                                    if is_done {
                                        Icon::Check
                                    } else {
                                        Icon::Copy
                                    }
                                }
                                ToolbarButton::Speak => Icon::Speaker,
                            }
                        };
                        d.icon(icon, start + 8.0, cy, 16.0, color);
                        let text_color = if speaking_here {
                            DANGER
                        } else if pressed || hovered {
                            ACCENT
                        } else {
                            TEXT_SOFT
                        };
                        d.text(
                            FontId::Tool,
                            text_color,
                            label,
                            start + 22.0,
                            y0,
                            label_w + 4.0,
                            h,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                        if button == ToolbarButton::Summarize {
                            let sep_x = x0 + w + 4.0;
                            d.line(BORDER, 1.0, sep_x, y0 + 8.0, sep_x, y0 + h - 8.0);
                        }
                    }
                }
                ToolbarMode::Busy(action) => {
                    let label = action.busy_label();
                    let tw = d.measure(FontId::Tool, &label);
                    let total = 18.0 + 8.0 + tw;
                    let start = ((body_w - total) * 0.5).max(0.0);
                    d.spinner(start + 9.0, body_h * 0.5, 6.0, t.phase);
                    d.text(
                        FontId::Tool,
                        TEXT_SOFT,
                        &label,
                        start + 26.0,
                        0.0,
                        tw + 6.0,
                        body_h,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
                ToolbarMode::TooLong => {
                    d.text(
                        FontId::Tool,
                        MUTED,
                        "选区过长（上限 8000 字）",
                        0.0,
                        0.0,
                        body_w,
                        body_h,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
            }
            let toast = if let Some(notice) = &t.notice {
                Some((notice.as_str(), Icon::Speaker))
            } else if matches!(t.mode, ToolbarMode::CopyDone) {
                Some(("已复制到剪贴板", Icon::Check))
            } else {
                None
            };
            if let Some((label, icon)) = toast {
                let tw = d.measure(FontId::Toast, label);
                let toast_w = 10.0 + 13.0 + 5.0 + tw + 10.0;
                let toast_h = 28.0;
                let tx = (body_w - toast_w) * 0.5;
                let ty = -(toast_h + 6.0);
                d.round(tx, ty, toast_w, toast_h, 9.0, Some(TEXT), None);
                d.icon(icon, tx + 10.0 + 6.5, ty + 14.0, 13.0, TOAST_ICON);
                d.text(
                    FontId::Toast,
                    SURFACE,
                    label,
                    tx + 28.0,
                    ty,
                    tw + 4.0,
                    toast_h,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                toast_px = Some((tx * s, ty * s, toast_w * s, toast_h * s));
            }
        }
        let toast_sig = toast_px.map(|(x, y, w, h)| {
            (
                x.round() as i32,
                y.round() as i32,
                w.round() as i32,
                h.round() as i32,
            )
        });
        let stale_toast_mask = TOOLBAR_TOAST_SHOWN.with(|cell| match &*cell.borrow() {
            Some(prev) => *prev != toast_sig,
            None => true,
        });
        if stale_toast_mask {
            needs_mask = true;
        }
        if needs_mask {
            let body_w_px = scale(dpi, TOOLBAR_WIDTH) as f32;
            let body_h_px = scale(dpi, TOOLBAR_BODY_HEIGHT) as f32;
            let r_body = 14.0 * s;
            let center = body_w_px * 0.5;
            let sd = move |x: f32, y: f32| -> f32 {
                let body = sd_round_rect(x, y, 0.0, 0.0, body_w_px, body_h_px, r_body);
                let caret = sd_rotated_square(x, y, center, body_h_px - 0.5 * s, 4.5 * s);
                let mut sd = body.min(caret);
                if let Some((tx, ty, tw, th)) = toast_px {
                    sd = sd.min(sd_round_rect(x, y, tx, ty, tw, th, 9.0 * s));
                }
                sd
            };
            let shadows = [
                (0.0, 8.0 * s, 10.0 * s, 0.12),
                (0.0, 1.0 * s, 1.5 * s, 0.08),
            ];
            buffer.mask = ShadowMask::build(width, height, (ml as f32, mt as f32), &sd, &shadows);
            TOOLBAR_TOAST_SHOWN.with(|cell| *cell.borrow_mut() = Some(toast_sig));
        }
        present(buffer, hwnd, &t.screen_rect);
    });
}

struct ResultSnapshot {
    rect: RECT,
    screen_rect: RECT,
    dpi: u32,
    card: CardView,
    layout: Layout,
    scroll: f32,
    hover: Option<ResultHit>,
    phase: f32,
    edit_focus: bool,
    edit_has_text: bool,
}

fn paint_result(hwnd: HWND, r: &ResultSnapshot) {
    let dpi = r.dpi.max(96);
    let s = dpi as f32 / 96.0;
    let card_w = r.rect.right - r.rect.left;
    let card_h = r.rect.bottom - r.rect.top;
    if card_w <= 0 || card_h <= 0 {
        return;
    }
    let (ml, mt, mr, mb) = margin_px(RESULT_SHADOW_MARGIN, dpi);
    let width = card_w + ml + mr;
    let height = card_h + mt + mb;
    RESULT_PAINT.with(|cell| {
        let mut slot = cell.borrow_mut();
        let capacity = (scale(dpi, RESULT_MAX_HEIGHT) + mt + mb).max(height);
        let canvas_ok = slot.as_ref().is_some_and(|buffer| {
            buffer.dpi == dpi && buffer.width == width && buffer.capacity >= capacity
        });
        if !canvas_ok {
            let fonts = slot.take().filter(|b| b.dpi == dpi).map(|b| b.fonts);
            *slot = PaintBuffer::allocate(dpi, width, height, capacity, fonts);
        }
        let Some(buffer) = slot.as_mut() else {
            return;
        };
        let prev_mask_height = if buffer.width == width && width > 0 {
            (buffer.mask.cov.len() / width as usize) as i32
        } else {
            0
        };
        buffer.width = width;
        buffer.height = height;
        let count = (width as usize) * (height as usize);
        let needs_mask = buffer.mask.cov.len() != count;
        buffer.content.pixels_mut()[..count].fill(0x00FF_FFFF);
        {
            let d = Draw {
                layer: &buffer.content,
                fonts: &buffer.fonts,
                ox: ml,
                oy: mt,
                s,
            };
            draw_result_content(&d, r);
        }
        if needs_mask {
            let w = card_w as f32;
            let h = card_h as f32;
            let radius = 18.0 * s;
            let shadows = [
                (0.0, 10.0 * s, 13.0 * s, 0.16),
                (0.0, 2.0 * s, 3.0 * s, 0.08),
            ];
            let sd = move |x: f32, y: f32| sd_round_rect(x, y, 0.0, 0.0, w, h, radius);
            let old_card_h = prev_mask_height - mt - mb;
            let reuse = if prev_mask_height > 0 && old_card_h > 0 {
                let cutoff = 13.0 * s * 3.5 + 2.0;
                let rows =
                    (old_card_h.min(card_h) as f32 - cutoff + mt as f32 - 0.5).floor() as i32 + 1;
                rows.clamp(0, height)
            } else {
                0
            };
            buffer
                .mask
                .rebuild_rows(width, height, (ml as f32, mt as f32), &sd, &shadows, reuse);
        }
        present(buffer, hwnd, &r.screen_rect);
    });
}

struct VoiceSnapshot {
    rect: RECT,
    screen_rect: RECT,
    dpi: u32,
    layout: VoiceLayout,
    hover: Option<Option<usize>>,
}

fn paint_voice(hwnd: HWND, v: &VoiceSnapshot) {
    let dpi = v.dpi.max(96);
    let s = dpi as f32 / 96.0;
    let menu_w = v.rect.right - v.rect.left;
    let menu_h = v.rect.bottom - v.rect.top;
    if menu_w <= 0 || menu_h <= 0 {
        return;
    }
    let (ml, mt, mr, mb) = margin_px(VOICE_SHADOW_MARGIN, dpi);
    let width = menu_w + ml + mr;
    let height = menu_h + mt + mb;
    VOICE_PAINT.with(|cell| {
        let mut slot = cell.borrow_mut();
        let canvas_ok = slot.as_ref().is_some_and(|buffer| {
            buffer.dpi == dpi && buffer.width == width && buffer.capacity >= height
        });
        if !canvas_ok {
            let fonts = slot.take().filter(|b| b.dpi == dpi).map(|b| b.fonts);
            *slot = PaintBuffer::allocate(dpi, width, height, height, fonts);
        }
        let Some(buffer) = slot.as_mut() else {
            return;
        };
        buffer.width = width;
        buffer.height = height;
        let count = (width as usize) * (height as usize);
        buffer.content.pixels_mut()[..count].fill(0x00FF_FFFF);
        {
            let d = Draw {
                layer: &buffer.content,
                fonts: &buffer.fonts,
                ox: ml,
                oy: mt,
                s,
            };
            draw_voice_content(&d, v);
        }
        if buffer.mask.cov.len() != count {
            let w = menu_w as f32;
            let h = menu_h as f32;
            let radius = 12.0 * s;
            let shadows = [
                (0.0, 8.0 * s, 10.0 * s, 0.12),
                (0.0, 1.0 * s, 1.5 * s, 0.08),
            ];
            let sd = move |x: f32, y: f32| sd_round_rect(x, y, 0.0, 0.0, w, h, radius);
            buffer.mask = ShadowMask::build(width, height, (ml as f32, mt as f32), &sd, &shadows);
        }
        present(buffer, hwnd, &v.screen_rect);
    });
}

fn draw_voice_content(d: &Draw, v: &VoiceSnapshot) {
    let layout = &v.layout;
    d.round_border(0.0, 0.0, layout.width, layout.height, 12.0, BORDER, 1.0);
    d.text(
        FontId::MenuTitle,
        TEXT,
        "朗读声音",
        14.0,
        layout.title_y,
        layout.width - 28.0,
        18.0,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    for item in &layout.items {
        let hovered = v.hover == Some(item.index);
        if hovered {
            d.round(
                item.rect.x,
                item.rect.y,
                item.rect.w,
                item.rect.h,
                8.0,
                Some(SURFACE2),
                None,
            );
        }
        let ix = item.rect.x + 8.0;
        let has_desc = !item.desc.is_empty();
        let cy = if has_desc {
            item.rect.y + 17.0
        } else {
            item.rect.y + item.rect.h * 0.5
        };
        let ring = if item.selected { ACCENT } else { BORDER_STRONG };
        d.circle_outline(ix + 6.0, cy, 6.0, ring, 1.5);
        if item.selected {
            d.circle_fill(ix + 6.0, cy, 3.0, ACCENT);
        }
        let tx = ix + 12.0 + 8.0;
        let title_w = d.measure(FontId::MenuTitle, &item.title);
        let ty = if has_desc {
            item.rect.y + 7.0
        } else {
            cy - 9.0
        };
        let title_room = (item.rect.x + item.rect.w - tx - 8.0).max(0.0);
        d.text(
            FontId::MenuTitle,
            TEXT,
            &item.title,
            tx,
            ty,
            title_w.min(title_room) + 4.0,
            18.0,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if let Some(badge) = item.badge {
            let bw = d.measure(FontId::Footnote, badge) + 12.0;
            let bx = tx + title_w + 6.0;
            if bx + bw <= item.rect.x + item.rect.w - 8.0 {
                d.round(bx, ty + 1.0, bw, 16.0, 8.0, Some(ACCENT_SOFT), None);
                d.text(
                    FontId::Footnote,
                    ACCENT,
                    badge,
                    bx + 6.0,
                    ty + 1.0,
                    bw,
                    16.0,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }
        if has_desc {
            let desc_w = item.rect.w - (tx - item.rect.x) - 8.0;
            d.text(
                FontId::MenuDesc,
                MUTED,
                &item.desc,
                tx,
                item.rect.y + 25.0,
                desc_w,
                18.0,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
    }
    if let Some(empty) = &layout.empty {
        d.text(
            FontId::MenuDesc,
            MUTED,
            "系统没有可用的朗读声音",
            empty.x,
            empty.y,
            empty.w,
            empty.h,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }
    d.line(
        BORDER,
        1.0,
        8.0,
        layout.sep_y,
        layout.width - 8.0,
        layout.sep_y,
    );
    d.text(
        FontId::Footnote,
        FAINT,
        &layout.footer,
        10.0,
        layout.footer_y,
        layout.width - 20.0,
        16.0,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
}

fn draw_result_content(d: &Draw, r: &ResultSnapshot) {
    let card = &r.card;
    let layout = &r.layout;
    let width = layout.width;
    let height = layout.height;
    d.round_border(0.0, 0.0, width, height, 18.0, BORDER, 1.0);
    d.round(16.0, 10.0, 28.0, 28.0, 8.0, Some(ACCENT_SOFT), None);
    let mark = match layout.kind {
        CardKind::CopyError => Icon::Copy,
        _ => match card.action {
            SelectionAction::AiSearch => Icon::AiSearch,
            SelectionAction::Translate => Icon::Translate,
            SelectionAction::Summarize => Icon::Summarize,
        },
    };
    d.icon(mark, 30.0, 24.0, 16.0, ACCENT);
    let leftmost = layout
        .header_buttons
        .iter()
        .map(|button| button.rect.x)
        .fold(width, f32::min);
    let title_right = layout
        .chip
        .map(|chip| chip.x - 8.0)
        .unwrap_or(leftmost - 8.0);
    d.text(
        FontId::Title,
        TEXT,
        &layout.title,
        52.0,
        10.0,
        (title_right - 52.0).max(20.0),
        28.0,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    for (index, button) in layout.header_buttons.iter().enumerate() {
        let hovered = r.hover == Some(ResultHit::Header(index));
        let pinned_here = button.icon == HeaderIcon::Pin && card.pinned;
        let speaking_here = matches!(
            button.click,
            SelectionResultClick::Speak(SpeechMark::Result)
        ) && card.speaking == Some(SpeechMark::Result);
        let b = &button.rect;
        if hovered {
            d.round(b.x, b.y, b.w, b.h, 8.0, Some(SURFACE2), None);
        } else if pinned_here {
            d.round(b.x, b.y, b.w, b.h, 8.0, Some(ACCENT_SOFT), None);
        }
        let icon = if speaking_here {
            Icon::Stop
        } else {
            match button.icon {
                HeaderIcon::Close => Icon::Close,
                HeaderIcon::Pin => Icon::Pin,
                HeaderIcon::Stop => Icon::Stop,
                HeaderIcon::Retry => Icon::Retry,
                HeaderIcon::Copy => Icon::Copy,
                HeaderIcon::Check => Icon::Check,
                HeaderIcon::Speaker => Icon::Speaker,
            }
        };
        let color = if speaking_here {
            DANGER
        } else {
            match button.icon {
                HeaderIcon::Check => SUCCESS,
                HeaderIcon::Stop => DANGER,
                HeaderIcon::Pin if pinned_here => ACCENT,
                _ => {
                    if hovered {
                        TEXT
                    } else {
                        MUTED
                    }
                }
            }
        };
        d.icon(icon, b.x + b.w * 0.5, b.y + b.h * 0.5, 16.0, color);
    }
    if let Some(chip) = layout.chip {
        let hovered = r.hover == Some(ResultHit::Chip);
        let bg = if layout.chip_applied {
            if hovered {
                ACCENT_CHIP_HOVER
            } else {
                ACCENT_SOFT
            }
        } else if hovered {
            SURFACE3
        } else {
            SURFACE2
        };
        d.round(chip.x, chip.y, chip.w, chip.h, 12.0, Some(bg), None);
        let color = if layout.chip_applied { ACCENT } else { MUTED };
        let icon = if layout.chip_applied {
            Icon::Sparkles
        } else {
            Icon::Frame
        };
        d.icon(icon, chip.x + 13.0, chip.y + 12.0, 12.0, color);
        let tw = d.measure(FontId::Chip, layout.chip_text);
        d.text(
            FontId::Chip,
            color,
            layout.chip_text,
            chip.x + 23.0,
            chip.y,
            tw + 4.0,
            chip.h,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        d.icon(
            Icon::ChevronDown,
            chip.x + chip.w - 12.5,
            chip.y + 12.0,
            11.0,
            color,
        );
    }
    if let Some(row) = layout.lang_row {
        draw_lang_row(d, r, &row);
    }
    paint_body(d, layout, r.scroll, r.phase);
    draw_part_buttons(d, r, layout);
    if let Some(button) = &layout.action_button {
        let x = layout.content_left + button.rect.x;
        let y = layout.content_top + button.rect.y - r.scroll;
        if y + button.rect.h > layout.content_top - 1.0 && y < layout.body_bottom {
            let hovered = r.hover == Some(ResultHit::Action);
            let bg = if hovered { ACCENT_STRONG } else { ACCENT };
            d.round(x, y, button.rect.w, button.rect.h, 9.0, Some(bg), None);
            d.text(
                FontId::Button,
                SURFACE,
                &button.label,
                x,
                y,
                button.rect.w,
                button.rect.h,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
    if let Some(footer) = &layout.footer {
        draw_footer(d, r, footer);
    }
    if let Some(menu) = &layout.menu {
        draw_menu(d, r, menu);
    }
}

fn draw_part_buttons(d: &Draw, r: &ResultSnapshot, layout: &Layout) {
    let top = layout.content_top;
    let bottom = layout.body_bottom;
    if bottom <= top {
        return;
    }
    let dc = d.layer.dc;
    unsafe {
        let saved = SaveDC(dc);
        let clip = d.r(
            layout.content_left - 4.0,
            top,
            layout.width - 2.0 * (layout.content_left - 4.0),
            bottom - top,
        );
        let _ = IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom);
        for (index, button) in layout.part_buttons.iter().enumerate() {
            let x = layout.content_left + button.rect.x;
            let y = layout.content_top + button.rect.y - r.scroll;
            if y + button.rect.h <= top || y >= bottom {
                continue;
            }
            let hovered = r.hover == Some(ResultHit::Part(index));
            if hovered {
                d.round(
                    x,
                    y,
                    button.rect.w,
                    button.rect.h,
                    6.0,
                    Some(SURFACE2),
                    None,
                );
            }
            let speaking = r.card.speaking == Some(SpeechMark::Part(button.target));
            let (icon, color) = if speaking {
                (Icon::Stop, DANGER)
            } else {
                (Icon::Speaker, if hovered { ACCENT } else { MUTED })
            };
            d.icon(
                icon,
                x + button.rect.w * 0.5,
                y + button.rect.h * 0.5,
                13.0,
                color,
            );
        }
        let _ = RestoreDC(dc, saved);
    }
}

fn draw_lang_row(d: &Draw, r: &ResultSnapshot, row: &FRect) {
    let hovered = r.hover == Some(ResultHit::Lang);
    let auto = "自动检测";
    let auto_w = d.measure(FontId::Meta, auto);
    let src_w = 8.0 + 13.0 + 4.0 + auto_w + 8.0;
    d.round(row.x, row.y, src_w, 26.0, 8.0, Some(SURFACE2), None);
    d.icon(Icon::Globe, row.x + 8.0 + 6.5, row.y + 13.0, 13.0, MUTED);
    d.text(
        FontId::Meta,
        TEXT_SOFT,
        auto,
        row.x + 8.0 + 13.0 + 4.0,
        row.y,
        auto_w + 4.0,
        26.0,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    let arrow_x = row.x + src_w + 6.0 + 6.5;
    d.icon(Icon::ArrowRight, arrow_x, row.y + 13.0, 13.0, FAINT);
    let target = r.layout.target.label();
    let target_w = d.measure(FontId::BodyStrong, target);
    let pill_x = row.x + src_w + 6.0 + 13.0 + 6.0;
    let pill_w = 9.0 + target_w + 4.0 + 11.0 + 8.0;
    let bg = if hovered { SURFACE2 } else { SURFACE };
    d.round(
        pill_x,
        row.y,
        pill_w,
        26.0,
        8.0,
        Some(bg),
        Some((BORDER, 1.0)),
    );
    d.text(
        FontId::BodyStrong,
        TEXT,
        target,
        pill_x + 9.0,
        row.y,
        target_w + 4.0,
        26.0,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    d.icon(
        Icon::ChevronDown,
        pill_x + pill_w - 8.0 - 5.5,
        row.y + 13.0,
        11.0,
        MUTED,
    );
}

fn paint_body(d: &Draw, layout: &Layout, scroll: f32, phase: f32) {
    let top = layout.content_top;
    let bottom = layout.body_bottom;
    if bottom <= top {
        return;
    }
    let dc = d.layer.dc;
    unsafe {
        let saved = SaveDC(dc);
        let clip = d.r(
            layout.content_left - 4.0,
            top,
            layout.width - 2.0 * (layout.content_left - 4.0),
            bottom - top,
        );
        let _ = IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom);
        let mut i = 0;
        while i < layout.lines.len() {
            let line = &layout.lines[i];
            let y = top + line.y - scroll;
            match &line.kind {
                LineKind::Takeaway => {
                    let start_y = y - 8.0;
                    let mut j = i;
                    let mut end_y = y + line.height + 8.0;
                    while j + 1 < layout.lines.len()
                        && matches!(layout.lines[j + 1].kind, LineKind::Takeaway)
                    {
                        j += 1;
                        let next = &layout.lines[j];
                        end_y = top + next.y - scroll + next.height + 8.0;
                    }
                    d.round(
                        layout.content_left,
                        start_y,
                        layout.width - 2.0 * layout.content_left,
                        end_y - start_y,
                        10.0,
                        Some(SURFACE2),
                        None,
                    );
                    i = j + 1;
                    continue;
                }
                LineKind::Skeleton(fraction) => {
                    let avail = layout.width - 2.0 * layout.content_left;
                    let w = (avail * fraction).max(24.0);
                    d.round(layout.content_left, y, w, 12.0, 6.0, Some(SURFACE3), None);
                }
                LineKind::Divider => {
                    d.line(
                        BORDER,
                        1.0,
                        layout.content_left,
                        y + 0.5,
                        layout.width - layout.content_left,
                        y + 0.5,
                    );
                }
                LineKind::Bar => {
                    d.round(
                        layout.content_left,
                        y + 1.0,
                        2.0,
                        (line.height - 2.0).max(2.0),
                        1.0,
                        Some(ACCENT_MID),
                        None,
                    );
                }
                LineKind::Dot => {
                    d.circle_fill(
                        layout.content_left + 5.0,
                        y + line.height * 0.5,
                        2.5,
                        ACCENT,
                    );
                }
                _ => {}
            }
            i += 1;
        }
        for line in &layout.lines {
            let y = top + line.y - scroll;
            if y + line.height < top - 2.0 || y > bottom + 2.0 {
                continue;
            }
            match &line.kind {
                LineKind::Skeleton(_) | LineKind::Divider => {}
                LineKind::Thinking => {
                    let cy = y + line.height * 0.5;
                    d.spinner(layout.content_left + 9.0, cy, 6.0, phase);
                    let text_x = layout.content_left + line.text_x.unwrap_or(24.0);
                    d.text(
                        FontId::Body,
                        MUTED,
                        "正在思考…",
                        text_x,
                        y,
                        200.0,
                        line.height,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    if let Some(aux) = &line.aux {
                        d.text(
                            FontId::Footnote,
                            MUTED,
                            aux,
                            layout.width - layout.content_left - 160.0,
                            y,
                            160.0,
                            line.height,
                            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                }
                LineKind::Number(number) => {
                    let label = format!("{number}.");
                    d.text(
                        FontId::Body,
                        ACCENT,
                        &label,
                        layout.content_left,
                        y,
                        18.0,
                        line.height,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    draw_runs(d, layout, line, y);
                }
                _ => draw_runs(d, layout, line, y),
            }
        }
        let _ = RestoreDC(dc, saved);
    }
}

fn draw_runs(d: &Draw, layout: &Layout, line: &Line, y: f32) {
    let mut x = layout.content_left + line.indent + line.text_x.unwrap_or(0.0);
    for run in &line.runs {
        let w = d.measure(run.font, &run.text);
        if run.code_bg {
            d.round(
                x - 2.0,
                y + 1.0,
                w + 4.0,
                line.height - 2.0,
                4.0,
                Some(SURFACE2),
                None,
            );
        }
        d.text(
            run.font,
            run.color,
            &run.text,
            x,
            y,
            w + 4.0,
            line.height,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        x += w;
    }
    if matches!(line.kind, LineKind::Kicker) {
        let line_x = x + 8.0;
        let right = layout.width - layout.content_left;
        if line_x < right {
            d.line(
                BORDER,
                1.0,
                line_x,
                y + line.height * 0.5,
                right,
                y + line.height * 0.5,
            );
        }
    }
}

fn draw_footer(d: &Draw, r: &ResultSnapshot, f: &FooterLayout) {
    let border = if r.edit_focus { ACCENT } else { BORDER };
    d.round(
        f.composer.x,
        f.composer.y,
        f.composer.w,
        f.composer.h,
        12.0,
        Some(SURFACE_INSET),
        Some((border, 1.0)),
    );
    let (send_bg, send_fg) = if r.edit_has_text {
        (ACCENT, SURFACE)
    } else {
        (SURFACE3, FAINT)
    };
    d.round(
        f.send.x,
        f.send.y,
        f.send.w,
        f.send.h,
        9.0,
        Some(send_bg),
        None,
    );
    d.icon(
        Icon::ArrowUp,
        f.send.x + f.send.w * 0.5,
        f.send.y + f.send.h * 0.5,
        14.0,
        send_fg,
    );
    if let Some(notice) = &r.card.notice {
        d.text(
            FontId::Footnote,
            WARN,
            notice,
            f.composer.x + 2.0,
            f.footnote_y,
            260.0,
            14.0,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    } else {
        d.text(
            FontId::Footnote,
            FAINT,
            "发送后打开对话并计入历史",
            f.composer.x + 2.0,
            f.footnote_y,
            220.0,
            14.0,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }
    d.text(
        FontId::Footnote,
        FAINT,
        "Enter 发送",
        f.composer.x + f.composer.w - 100.0,
        f.footnote_y,
        98.0,
        14.0,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    if let (Some(y), Some(message)) = (f.ask_error_y, &r.card.ask_error) {
        d.text(
            FontId::Footnote,
            DANGER,
            message,
            f.composer.x + 2.0,
            y,
            f.composer.w - 4.0,
            16.0,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

fn draw_menu(d: &Draw, r: &ResultSnapshot, menu: &MenuLayout) {
    let m = &menu.rect;
    d.round(m.x, m.y, m.w, m.h, 12.0, Some(SURFACE), Some((BORDER, 1.0)));
    for (index, item) in menu.items.iter().enumerate() {
        let hovered = r.hover == Some(ResultHit::MenuItem(index));
        if hovered {
            d.round(
                item.rect.x,
                item.rect.y,
                item.rect.w,
                item.rect.h,
                8.0,
                Some(SURFACE2),
                None,
            );
        }
        let ix = item.rect.x + 8.0;
        let has_desc = !item.desc.is_empty();
        let cy = if has_desc {
            item.rect.y + 17.0
        } else {
            item.rect.y + item.rect.h * 0.5
        };
        let ring = if item.selected { ACCENT } else { BORDER_STRONG };
        d.circle_outline(ix + 6.0, cy, 6.0, ring, 1.5);
        if item.selected {
            d.circle_fill(ix + 6.0, cy, 3.0, ACCENT);
        }
        let tx = ix + 12.0 + 8.0;
        let title_w = d.measure(FontId::MenuTitle, &item.title);
        let ty = if has_desc {
            item.rect.y + 7.0
        } else {
            cy - 9.0
        };
        d.text(
            FontId::MenuTitle,
            TEXT,
            &item.title,
            tx,
            ty,
            title_w + 4.0,
            18.0,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if let Some(badge) = item.badge {
            let bw = d.measure(FontId::Footnote, badge) + 12.0;
            let bx = tx + title_w + 6.0;
            d.round(bx, ty + 1.0, bw, 16.0, 8.0, Some(ACCENT_SOFT), None);
            d.text(
                FontId::Footnote,
                ACCENT,
                badge,
                bx + 6.0,
                ty + 1.0,
                bw,
                16.0,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        if has_desc {
            let desc_w = item.rect.w - (tx - item.rect.x) - 8.0;
            d.text(
                FontId::MenuDesc,
                MUTED,
                &item.desc,
                tx,
                item.rect.y + 25.0,
                desc_w,
                18.0,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
    }
    let sep_y = menu.footer_y - 6.0;
    d.line(BORDER, 1.0, m.x + 8.0, sep_y, m.x + m.w - 8.0, sep_y);
    d.text(
        FontId::Footnote,
        FAINT,
        &menu.footer,
        m.x + 14.0,
        menu.footer_y,
        m.w - 28.0,
        16.0,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
}

// ---------------------------------------------------------------------------
// 窗口状态、窗口过程与 SelectionUi
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ToolbarState {
    visible: bool,
    rect: RECT,
    screen_rect: RECT,
    dpi: u32,
    mode: ToolbarMode,
    hover: Option<ToolbarButton>,
    pressed: Option<ToolbarButton>,
    tracking: bool,
    phase: f32,
    speaking: bool,
    notice: Option<String>,
}

impl ToolbarState {
    fn snapshot(&self) -> ToolbarSnapshot {
        ToolbarSnapshot {
            rect: self.rect,
            screen_rect: self.screen_rect,
            dpi: self.dpi,
            mode: self.mode.clone(),
            hover: self.hover,
            pressed: self.pressed,
            phase: self.phase,
            speaking: self.speaking,
            notice: self.notice.clone(),
        }
    }
}

struct ResultState {
    visible: bool,
    rect: RECT,
    screen_rect: RECT,
    dpi: u32,
    card: CardView,
    layout: Layout,
    scroll: f32,
    hover: Option<ResultHit>,
    tracking: bool,
    phase: f32,
    edit_focus: bool,
    edit_has_text: bool,
    identity: String,
    prev_foreground: HWND,
}

impl ResultState {
    fn snapshot(&self) -> ResultSnapshot {
        ResultSnapshot {
            rect: self.rect,
            screen_rect: self.screen_rect,
            dpi: self.dpi,
            card: self.card.clone(),
            layout: self.layout.clone(),
            scroll: self.scroll,
            hover: self.hover,
            phase: self.phase,
            edit_focus: self.edit_focus,
            edit_has_text: self.edit_has_text,
        }
    }
}

struct EditState {
    hwnd: HWND,
    result_hwnd: HWND,
    visible: bool,
    brush: HBRUSH,
    font: HFONT,
    font_dpi: u32,
}

struct VoiceState {
    visible: bool,
    rect: RECT,
    screen_rect: RECT,
    dpi: u32,
    layout: VoiceLayout,
    hover: Option<Option<usize>>,
    tracking: bool,
}

impl VoiceState {
    fn snapshot(&self) -> VoiceSnapshot {
        VoiceSnapshot {
            rect: self.rect,
            screen_rect: self.screen_rect,
            dpi: self.dpi,
            layout: self.layout.clone(),
            hover: self.hover,
        }
    }
}

thread_local! {
    static TOOLBAR: RefCell<Option<ToolbarState>> = const { RefCell::new(None) };
    static RESULT: RefCell<Option<ResultState>> = const { RefCell::new(None) };
    static EDIT: RefCell<Option<EditState>> = const { RefCell::new(None) };
    static VOICE: RefCell<Option<VoiceState>> = const { RefCell::new(None) };
}

fn rect_to_rect(rect: Rect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn lparam_xy(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0;
    (
        (value & 0xFFFF) as i16 as i32,
        ((value >> 16) & 0xFFFF) as i16 as i32,
    )
}

fn point_in_rect(rect: &RECT, point: POINT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

fn logical_point(x: i32, y: i32, dpi: u32, margin: (i32, i32, i32, i32)) -> (f32, f32) {
    let s = dpi.max(96) as f32 / 96.0;
    let (ml, mt, _, _) = margin_px(margin, dpi);
    ((x as f32 - ml as f32) / s, (y as f32 - mt as f32) / s)
}

fn card_identity(card: &CardView) -> String {
    format!(
        "{}|{}|{}|{}",
        card.action.label(),
        card.context_mode.label(),
        card.target.label(),
        card.source
    )
}

fn repaint_toolbar(hwnd: HWND) {
    let snapshot = TOOLBAR.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|state| state.visible)
            .map(ToolbarState::snapshot)
    });
    if let Some(snapshot) = snapshot {
        paint_toolbar(hwnd, &snapshot);
    }
}

fn repaint_result(hwnd: HWND) {
    let snapshot = RESULT.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|state| state.visible)
            .map(ResultState::snapshot)
    });
    if let Some(snapshot) = snapshot {
        paint_result(hwnd, &snapshot);
    }
}

fn repaint_voice(hwnd: HWND) {
    let snapshot = VOICE.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|state| state.visible)
            .map(VoiceState::snapshot)
    });
    if let Some(snapshot) = snapshot {
        paint_voice(hwnd, &snapshot);
    }
}

fn empty_edit_text() {
    let edit = EDIT.with(|cell| cell.borrow().as_ref().map(|state| state.hwnd));
    if let Some(hwnd) = edit {
        let empty = win::wide("");
        unsafe {
            let _ = SetWindowTextW(hwnd, PCWSTR(empty.as_ptr()));
        }
    }
}

fn create_edit_font(dpi: u32) -> HFONT {
    let face = ui_face_name();
    let height = -((12.5 * dpi.max(96) as f32 / 96.0).round() as i32).max(1);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        )
    }
}

unsafe fn ime_composing(hwnd: HWND) -> bool {
    let context = ImmGetContext(hwnd);
    if context.0.is_null() {
        return false;
    }
    let len = ImmGetCompositionStringW(context, GCS_COMPSTR, None, 0);
    let _ = ImmReleaseContext(hwnd, context);
    len > 0
}

fn focus_composer() {
    let Some((edit_hwnd, result_hwnd)) = EDIT.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|state| (state.hwnd, state.result_hwnd))
    }) else {
        return;
    };
    let foreground = unsafe { GetForegroundWindow() };
    if foreground != edit_hwnd
        && foreground != result_hwnd
        && unsafe { IsWindow(Some(foreground)).as_bool() }
    {
        RESULT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.prev_foreground = foreground;
            }
        });
    }
    unsafe {
        let _ = SetForegroundWindow(edit_hwnd);
        let _ = SetFocus(Some(edit_hwnd));
    }
}

unsafe extern "system" fn toolbar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            let mut changed = false;
            TOOLBAR.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if !state.visible {
                        return;
                    }
                    if !state.tracking {
                        state.tracking = true;
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut track);
                    }
                    let hover = if matches!(state.mode, ToolbarMode::Normal | ToolbarMode::CopyDone)
                    {
                        let (ml, mt, _, _) = margin_px(TOOLBAR_SHADOW_MARGIN, state.dpi);
                        hit_button(x - ml, y - mt, state.dpi)
                    } else {
                        None
                    };
                    if state.hover != hover {
                        state.hover = hover;
                        changed = true;
                    }
                }
            });
            if changed {
                repaint_toolbar(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            let mut changed = false;
            TOOLBAR.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.tracking = false;
                    if state.hover.take().is_some() | state.pressed.take().is_some() {
                        changed = true;
                    }
                }
            });
            if changed {
                repaint_toolbar(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let mut capture = false;
            TOOLBAR.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if !state.visible {
                        return;
                    }
                    let button =
                        if matches!(state.mode, ToolbarMode::Normal | ToolbarMode::CopyDone) {
                            let (ml, mt, _, _) = margin_px(TOOLBAR_SHADOW_MARGIN, state.dpi);
                            hit_button(x - ml, y - mt, state.dpi)
                        } else {
                            None
                        };
                    state.pressed = button;
                    state.hover = button;
                    capture = button.is_some();
                }
            });
            if capture {
                SetCapture(hwnd);
            }
            repaint_toolbar(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            let mut clicked = None;
            let mut had_pressed = false;
            TOOLBAR.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let pressed = state.pressed.take();
                    had_pressed = pressed.is_some();
                    if state.visible && matches!(state.mode, ToolbarMode::Normal) {
                        let (ml, mt, _, _) = margin_px(TOOLBAR_SHADOW_MARGIN, state.dpi);
                        let hover = hit_button(x - ml, y - mt, state.dpi);
                        if pressed.is_some() && pressed == hover {
                            clicked = hover;
                        }
                    }
                }
            });
            if had_pressed {
                let _ = ReleaseCapture();
            }
            if let Some(button) = clicked {
                push_event(Event::SelectionToolbarClick(button));
            }
            repaint_toolbar(hwnd);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let mut open_menu = false;
            TOOLBAR.with(|cell| {
                if let Some(state) = cell.borrow().as_ref() {
                    if state.visible
                        && matches!(state.mode, ToolbarMode::Normal | ToolbarMode::CopyDone)
                    {
                        let (ml, mt, _, _) = margin_px(TOOLBAR_SHADOW_MARGIN, state.dpi);
                        open_menu =
                            hit_button(x - ml, y - mt, state.dpi) == Some(ToolbarButton::Speak);
                    }
                }
            });
            if open_menu {
                push_event(Event::SelectionToolbarVoiceMenu);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn result_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            let mut changed = false;
            RESULT.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if !state.visible {
                        return;
                    }
                    if !state.tracking {
                        state.tracking = true;
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut track);
                    }
                    let (lx, ly) = logical_point(x, y, state.dpi, RESULT_SHADOW_MARGIN);
                    let hit = state.layout.hit(lx, ly, state.scroll);
                    let hover = match hit {
                        ResultHit::Header(_)
                        | ResultHit::Chip
                        | ResultHit::Lang
                        | ResultHit::MenuItem(_)
                        | ResultHit::Action
                        | ResultHit::Part(_)
                        | ResultHit::Send => Some(hit),
                        _ => None,
                    };
                    if state.hover != hover {
                        state.hover = hover;
                        changed = true;
                    }
                }
            });
            if changed {
                repaint_result(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            let mut changed = false;
            RESULT.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.tracking = false;
                    if state.hover.take().is_some() {
                        changed = true;
                    }
                }
            });
            if changed {
                repaint_result(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let mut click = None;
            let mut close_menu = false;
            let mut focus_edit = false;
            let mut send = false;
            RESULT.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if !state.visible {
                        return;
                    }
                    let (lx, ly) = logical_point(x, y, state.dpi, RESULT_SHADOW_MARGIN);
                    let hit = state.layout.hit(lx, ly, state.scroll);
                    let menu_open = state.layout.menu.is_some();
                    match hit {
                        ResultHit::Header(index) => {
                            if let Some(button) = state.layout.header_buttons.get(index) {
                                click = Some(button.click);
                            }
                        }
                        ResultHit::Chip => click = Some(SelectionResultClick::ToggleContextMenu),
                        ResultHit::Lang => click = Some(SelectionResultClick::ToggleLanguageMenu),
                        ResultHit::MenuItem(index) => {
                            if let Some(menu) = &state.layout.menu {
                                if let Some(item) = menu.items.get(index) {
                                    click = Some(item.click);
                                }
                            }
                        }
                        ResultHit::MenuBlank => close_menu = menu_open,
                        ResultHit::Action => {
                            if let Some(button) = &state.layout.action_button {
                                click = Some(button.click);
                            }
                        }
                        ResultHit::Part(index) => {
                            if let Some(button) = state.layout.part_buttons.get(index) {
                                click = Some(SelectionResultClick::Speak(SpeechMark::Part(
                                    button.target,
                                )));
                            }
                        }
                        ResultHit::Send => send = true,
                        ResultHit::Composer => focus_edit = true,
                        ResultHit::Body | ResultHit::Outside => {}
                    }
                    if menu_open
                        && !matches!(
                            hit,
                            ResultHit::MenuItem(_) | ResultHit::Chip | ResultHit::Lang
                        )
                    {
                        close_menu = true;
                    }
                }
            });
            if focus_edit {
                focus_composer();
            }
            if close_menu {
                push_event(Event::SelectionResultClick(SelectionResultClick::CloseMenu));
            }
            if let Some(click) = click {
                push_event(Event::SelectionResultClick(click));
            }
            if send {
                push_event(Event::SelectionAskSubmit);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let mut open_menu = false;
            RESULT.with(|cell| {
                if let Some(state) = cell.borrow().as_ref() {
                    if !state.visible {
                        return;
                    }
                    let (lx, ly) = logical_point(x, y, state.dpi, RESULT_SHADOW_MARGIN);
                    match state.layout.hit(lx, ly, state.scroll) {
                        ResultHit::Header(index) => {
                            open_menu =
                                state
                                    .layout
                                    .header_buttons
                                    .get(index)
                                    .is_some_and(|button| {
                                        button.click
                                            == SelectionResultClick::Speak(SpeechMark::Result)
                                    });
                        }
                        ResultHit::Part(_) => open_menu = true,
                        _ => {}
                    }
                }
            });
            if open_menu {
                push_event(Event::SelectionResultClick(
                    SelectionResultClick::OpenVoiceMenu,
                ));
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            let mut changed = false;
            RESULT.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if !state.visible {
                        return;
                    }
                    let max = state.layout.max_scroll();
                    if max > 0.0 && delta != 0 {
                        let step = 56.0 * (delta as f32 / 120.0);
                        let next = (state.scroll - step).clamp(0.0, max);
                        if (next - state.scroll).abs() > f32::EPSILON {
                            state.scroll = next;
                            changed = true;
                        }
                    }
                }
            });
            if changed {
                repaint_result(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if code == EN_CHANGE {
                let edit_hwnd = HWND(lparam.0 as *mut core::ffi::c_void);
                let is_edit = EDIT.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .is_some_and(|state| state.hwnd == edit_hwnd)
                });
                if is_edit {
                    let has_text = GetWindowTextLengthW(edit_hwnd) > 0;
                    let mut changed = false;
                    RESULT.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            if state.edit_has_text != has_text {
                                state.edit_has_text = has_text;
                                changed = true;
                            }
                        }
                    });
                    if changed {
                        repaint_result(hwnd);
                    }
                }
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let brush = EDIT.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|state| state.brush.0 as isize)
                    .unwrap_or(0)
            });
            SetBkColor(hdc, SURFACE_INSET);
            SetTextColor(hdc, TEXT);
            LRESULT(brush)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn voice_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            let mut changed = false;
            VOICE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if !state.visible {
                        return;
                    }
                    if !state.tracking {
                        state.tracking = true;
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut track);
                    }
                    let (lx, ly) = logical_point(x, y, state.dpi, VOICE_SHADOW_MARGIN);
                    let hover = match state.layout.hit(lx, ly) {
                        VoiceHit::Item(index) => Some(index),
                        _ => None,
                    };
                    if state.hover != hover {
                        state.hover = hover;
                        changed = true;
                    }
                }
            });
            if changed {
                repaint_voice(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            let mut changed = false;
            VOICE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.tracking = false;
                    if state.hover.take().is_some() {
                        changed = true;
                    }
                }
            });
            if changed {
                repaint_voice(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let mut pick: Option<Option<usize>> = None;
            let mut close = false;
            VOICE.with(|cell| {
                if let Some(state) = cell.borrow().as_ref() {
                    if !state.visible {
                        return;
                    }
                    let (lx, ly) = logical_point(x, y, state.dpi, VOICE_SHADOW_MARGIN);
                    match state.layout.hit(lx, ly) {
                        VoiceHit::Item(index) => pick = Some(index),
                        VoiceHit::Blank => close = true,
                        VoiceHit::Outside => {}
                    }
                }
            });
            if let Some(index) = pick {
                push_event(Event::SelectionResultClick(
                    SelectionResultClick::PickVoice(index),
                ));
            } else if close {
                push_event(Event::SelectionResultClick(
                    SelectionResultClick::CloseVoiceMenu,
                ));
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_KEYDOWN if wparam.0 == VK_RETURN_CODE => {
            if !ime_composing(hwnd) {
                push_event(Event::SelectionAskSubmit);
            }
            return LRESULT(0);
        }
        WM_CHAR if wparam.0 == b'\r' as usize || wparam.0 == b'\n' as usize => {
            return LRESULT(0);
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let focused = msg == WM_SETFOCUS;
            let result_hwnd =
                EDIT.with(|cell| cell.borrow().as_ref().map(|state| state.result_hwnd));
            if let Some(result_hwnd) = result_hwnd {
                let mut changed = false;
                RESULT.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        if state.edit_focus != focused {
                            state.edit_focus = focused;
                            changed = true;
                        }
                    }
                });
                if changed {
                    repaint_result(result_hwnd);
                }
            }
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_subclass_proc), EDIT_SUBCLASS_ID);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

fn create_layer_window(
    hinstance: HINSTANCE,
    class: &str,
    title: &str,
    ex_style: WINDOW_EX_STYLE,
) -> Result<HWND, String> {
    let class_w = win::wide(class);
    let title_w = win::wide(title);
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| err.to_string())?;
    // WS_EX_LAYERED 必须在创建后再加（见 orb.rs 注释）。
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, current | WS_EX_LAYERED.0 as isize);
    }
    Ok(hwnd)
}

fn create_edit_window(hinstance: HINSTANCE, owner: HWND) -> Result<HWND, String> {
    let class_w = win::wide("EDIT");
    let title_w = win::wide("");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WINDOW_STYLE(WS_POPUP.0 | ES_LEFT as u32 | ES_AUTOHSCROLL as u32),
            0,
            0,
            10,
            10,
            Some(owner),
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| format!("创建追问输入框失败：{err}"))?;
    let cue = win::wide(COMPOSER_PLACEHOLDER);
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(edit_subclass_proc), EDIT_SUBCLASS_ID, 0);
        let _ = SendMessageW(
            hwnd,
            EM_SETCUEBANNER,
            Some(WPARAM(1)),
            Some(LPARAM(cue.as_ptr() as isize)),
        );
        let _ = SendMessageW(hwnd, EM_LIMITTEXT, Some(WPARAM(2000)), Some(LPARAM(0)));
        let _ = SendMessageW(
            hwnd,
            EM_SETMARGINS,
            Some(WPARAM(EC_LEFTMARGIN | EC_RIGHTMARGIN)),
            Some(LPARAM((10 << 16) | 10)),
        );
    }
    Ok(hwnd)
}

fn hide_edit_window() {
    let edit = EDIT.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|state| (state.hwnd, state.result_hwnd, state.visible))
    });
    let Some((edit_hwnd, result_hwnd, was_visible)) = edit else {
        return;
    };
    let foreground = unsafe { GetForegroundWindow() };
    let prev = RESULT.with(|cell| {
        cell.borrow_mut().as_mut().map(|state| {
            state.edit_focus = false;
            let prev = state.prev_foreground;
            state.prev_foreground = HWND(ptr::null_mut());
            prev
        })
    });
    if was_visible {
        unsafe {
            let _ = ShowWindow(edit_hwnd, SW_HIDE);
        }
    }
    EDIT.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.visible = false;
        }
    });
    empty_edit_text();
    if was_visible && (foreground == edit_hwnd || foreground == result_hwnd) {
        if let Some(prev) = prev {
            if !prev.0.is_null() && unsafe { IsWindow(Some(prev)).as_bool() } {
                unsafe {
                    let _ = SetForegroundWindow(prev);
                }
            }
        }
    }
}

pub(crate) struct SelectionUi {
    toolbar_hwnd: HWND,
    result_hwnd: HWND,
    voice_hwnd: HWND,
    edit_hwnd: HWND,
    alive: bool,
}

impl SelectionUi {
    pub(crate) fn create(hinstance: HINSTANCE) -> Result<Self, String> {
        let _ = win::register_class(
            "FloatLiteSelectionToolbar2",
            Some(toolbar_proc),
            HICON(ptr::null_mut()),
            hinstance,
        );
        let _ = win::register_class(
            "FloatLiteSelectionResult2",
            Some(result_proc),
            HICON(ptr::null_mut()),
            hinstance,
        );
        let _ = win::register_class(
            "FloatLiteSelectionVoice2",
            Some(voice_proc),
            HICON(ptr::null_mut()),
            hinstance,
        );
        let toolbar_hwnd = create_layer_window(
            hinstance,
            "FloatLiteSelectionToolbar2",
            "FloatLite 划词工具条",
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        )?;
        let result_hwnd = match create_layer_window(
            hinstance,
            "FloatLiteSelectionResult2",
            "FloatLite 划词结果",
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        ) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                unsafe {
                    let _ = DestroyWindow(toolbar_hwnd);
                }
                return Err(err);
            }
        };
        let voice_hwnd = match create_layer_window(
            hinstance,
            "FloatLiteSelectionVoice2",
            "FloatLite 朗读声音",
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        ) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                unsafe {
                    let _ = DestroyWindow(result_hwnd);
                    let _ = DestroyWindow(toolbar_hwnd);
                }
                return Err(err);
            }
        };
        let edit_hwnd = match create_edit_window(hinstance, result_hwnd) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                unsafe {
                    let _ = DestroyWindow(voice_hwnd);
                    let _ = DestroyWindow(result_hwnd);
                    let _ = DestroyWindow(toolbar_hwnd);
                }
                return Err(err);
            }
        };
        let brush = unsafe { CreateSolidBrush(SURFACE_INSET) };
        EDIT.with(|cell| {
            *cell.borrow_mut() = Some(EditState {
                hwnd: edit_hwnd,
                result_hwnd,
                visible: false,
                brush,
                font: HFONT(ptr::null_mut()),
                font_dpi: 0,
            });
        });
        TOOLBAR.with(|cell| {
            *cell.borrow_mut() = Some(ToolbarState {
                visible: false,
                rect: RECT::default(),
                screen_rect: RECT::default(),
                dpi: 96,
                mode: ToolbarMode::Normal,
                hover: None,
                pressed: None,
                tracking: false,
                phase: 0.0,
                speaking: false,
                notice: None,
            });
        });
        let placeholder = CardView {
            action: SelectionAction::AiSearch,
            context_mode: ContextMode::Smart,
            context_applied: false,
            target: TranslationTarget::ChineseSimplified,
            status: CardStatus::Loading,
            menu: None,
            elapsed_ms: 0,
            ask_error: None,
            copied: false,
            source: String::new(),
            speaking: None,
            notice: None,
            pinned: false,
        };
        let layout = compute_layout(&placeholder, 96);
        RESULT.with(|cell| {
            *cell.borrow_mut() = Some(ResultState {
                visible: false,
                rect: RECT::default(),
                screen_rect: RECT::default(),
                dpi: 96,
                card: placeholder,
                layout,
                scroll: 0.0,
                hover: None,
                tracking: false,
                phase: 0.0,
                edit_focus: false,
                edit_has_text: false,
                identity: String::new(),
                prev_foreground: HWND(ptr::null_mut()),
            });
        });
        VOICE.with(|cell| {
            *cell.borrow_mut() = Some(VoiceState {
                visible: false,
                rect: RECT::default(),
                screen_rect: RECT::default(),
                dpi: 96,
                layout: build_voice_layout(&VoiceMenuView {
                    rows: Vec::new(),
                    selected: None,
                }),
                hover: None,
                tracking: false,
            });
        });
        Ok(Self {
            toolbar_hwnd,
            result_hwnd,
            voice_hwnd,
            edit_hwnd,
            alive: true,
        })
    }

    pub(crate) fn show_toolbar(
        &mut self,
        rect: Rect,
        dpi: u32,
        mode: ToolbarMode,
        speaking: bool,
        notice: Option<String>,
    ) {
        if !self.alive {
            return;
        }
        let rect = rect_to_rect(rect);
        let dpi = dpi.max(96);
        let (ml, mt, mr, mb) = margin_px(TOOLBAR_SHADOW_MARGIN, dpi);
        let screen_rect = RECT {
            left: rect.left - ml,
            top: rect.top - mt,
            right: rect.right + mr,
            bottom: rect.bottom + mb,
        };
        let (changed, was_visible) = TOOLBAR.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return (false, false);
            };
            let was_visible = state.visible;
            let changed = !was_visible
                || state.rect != rect
                || state.dpi != dpi
                || state.mode != mode
                || state.speaking != speaking
                || state.notice.as_deref() != notice.as_deref();
            state.visible = true;
            state.rect = rect;
            state.screen_rect = screen_rect;
            state.dpi = dpi;
            let busy = matches!(mode, ToolbarMode::Busy(_));
            state.mode = mode;
            if !busy {
                state.phase = 0.0;
            }
            state.speaking = speaking;
            state.notice = notice;
            (changed, was_visible)
        });
        if !changed && was_visible {
            return;
        }
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);
        unsafe {
            let _ = SetWindowPos(
                self.toolbar_hwnd,
                Some(HWND_TOPMOST),
                rect.left - ml,
                rect.top - mt,
                w + ml + mr,
                h + mt + mb,
                SWP_NOACTIVATE,
            );
            if !was_visible {
                let _ = ShowWindow(self.toolbar_hwnd, SW_SHOWNOACTIVATE);
            }
        }
        repaint_toolbar(self.toolbar_hwnd);
    }

    pub(crate) fn show_result(&mut self, rect: Rect, dpi: u32, card: CardView) {
        if !self.alive {
            return;
        }
        let rect = rect_to_rect(rect);
        let dpi = dpi.max(96);
        let (ml, mt, mr, mb) = margin_px(RESULT_SHADOW_MARGIN, dpi);
        let screen_rect = RECT {
            left: rect.left - ml,
            top: rect.top - mt,
            right: rect.right + mr,
            bottom: rect.bottom + mb,
        };
        let layout = compute_layout(&card, dpi);
        let identity = card_identity(&card);
        let loading = layout.kind == CardKind::Loading;
        let (was_visible, reset) = RESULT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return (false, false);
            };
            let was_visible = state.visible;
            let previous_identity = state.identity.clone();
            let was_loading = state.layout.kind == CardKind::Loading;
            let reset = !was_visible || previous_identity != identity || was_loading || loading;
            state.visible = true;
            state.rect = rect;
            state.screen_rect = screen_rect;
            state.dpi = dpi;
            state.card = card;
            state.layout = layout;
            state.identity = identity;
            state.tracking = state.tracking && was_visible;
            if reset {
                state.scroll = 0.0;
                state.hover = None;
                state.edit_has_text = false;
            }
            let max = state.layout.max_scroll();
            if state.scroll > max {
                state.scroll = max;
            }
            (was_visible, reset)
        });
        let card_w = (rect.right - rect.left).max(1);
        let card_h = (rect.bottom - rect.top).max(1);
        unsafe {
            let _ = SetWindowPos(
                self.result_hwnd,
                Some(HWND_TOPMOST),
                rect.left - ml,
                rect.top - mt,
                card_w + ml + mr,
                card_h + mt + mb,
                SWP_NOACTIVATE,
            );
            if !was_visible {
                let _ = ShowWindow(self.result_hwnd, SW_SHOWNOACTIVATE);
            }
        }
        if reset {
            empty_edit_text();
        }
        self.sync_edit(rect, dpi);
        repaint_result(self.result_hwnd);
    }

    fn sync_edit(&mut self, rect: RECT, dpi: u32) {
        let footer_edit =
            RESULT.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .filter(|state| state.visible)
                    .and_then(|state| {
                        if state.layout.menu.is_some() {
                            return None;
                        }
                        state.layout.footer.as_ref().map(|footer| {
                            (footer.edit.x, footer.edit.y, footer.edit.w, footer.edit.h)
                        })
                    })
            });
        let Some((x, y, w, h)) = footer_edit else {
            hide_edit_window();
            return;
        };
        let (edit_hwnd, was_visible) = EDIT.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|state| (state.hwnd, state.visible))
                .unwrap_or((HWND(ptr::null_mut()), false))
        });
        if edit_hwnd.0.is_null() {
            return;
        }
        let s = dpi.max(96) as f32 / 96.0;
        let sx = rect.left + (x * s).round() as i32;
        let sy = rect.top + (y * s).round() as i32;
        let sw = ((w * s).round() as i32).max(1);
        let sh = ((h * s).round() as i32).max(1);
        let new_font = EDIT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let state = borrow.as_mut()?;
            if state.font_dpi == dpi {
                return None;
            }
            let font = create_edit_font(dpi);
            state.font_dpi = dpi;
            Some(font)
        });
        if let Some(font) = new_font {
            let previous = EDIT.with(|cell| {
                cell.borrow_mut()
                    .as_mut()
                    .map(|state| {
                        let previous = state.font;
                        state.font = font;
                        previous
                    })
                    .unwrap_or(HFONT(ptr::null_mut()))
            });
            unsafe {
                let _ = SendMessageW(
                    edit_hwnd,
                    WM_SETFONT_MSG,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                );
                if !previous.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(previous.0));
                }
            }
        }
        unsafe {
            let _ = SetWindowPos(
                edit_hwnd,
                Some(HWND_TOPMOST),
                sx,
                sy,
                sw,
                sh,
                SWP_NOACTIVATE,
            );
            if !was_visible {
                let _ = ShowWindow(edit_hwnd, SW_SHOWNOACTIVATE);
            }
        }
        let has_text = unsafe { GetWindowTextLengthW(edit_hwnd) > 0 };
        EDIT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.visible = true;
            }
        });
        RESULT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.edit_has_text = has_text;
            }
        });
    }

    pub(crate) fn show_voice_menu(&mut self, rect: Rect, dpi: u32, view: VoiceMenuView) {
        if !self.alive {
            return;
        }
        let rect = rect_to_rect(rect);
        let dpi = dpi.max(96);
        let layout = build_voice_layout(&view);
        let (ml, mt, mr, mb) = margin_px(VOICE_SHADOW_MARGIN, dpi);
        let screen_rect = RECT {
            left: rect.left - ml,
            top: rect.top - mt,
            right: rect.right + mr,
            bottom: rect.bottom + mb,
        };
        let was_visible = VOICE.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return false;
            };
            let was_visible = state.visible;
            let moved = !was_visible || state.rect != rect || state.dpi != dpi;
            state.visible = true;
            state.rect = rect;
            state.screen_rect = screen_rect;
            state.dpi = dpi;
            state.layout = layout;
            if moved {
                state.hover = None;
                state.tracking = false;
            }
            was_visible
        });
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);
        unsafe {
            let _ = SetWindowPos(
                self.voice_hwnd,
                Some(HWND_TOPMOST),
                rect.left - ml,
                rect.top - mt,
                w + ml + mr,
                h + mt + mb,
                SWP_NOACTIVATE,
            );
            if !was_visible {
                let _ = ShowWindow(self.voice_hwnd, SW_SHOWNOACTIVATE);
            }
        }
        repaint_voice(self.voice_hwnd);
    }

    pub(crate) fn hide_voice_menu(&mut self) {
        if !self.alive {
            return;
        }
        let was_visible = VOICE.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return false;
            };
            let was_visible = state.visible;
            state.visible = false;
            state.hover = None;
            state.tracking = false;
            state.rect = RECT::default();
            state.screen_rect = RECT::default();
            was_visible
        });
        if was_visible {
            unsafe {
                let _ = ShowWindow(self.voice_hwnd, SW_HIDE);
            }
        }
    }

    pub(crate) fn hide_result(&mut self) {
        if !self.alive {
            return;
        }
        let was_visible = RESULT.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return false;
            };
            let was_visible = state.visible;
            state.visible = false;
            state.hover = None;
            state.tracking = false;
            state.scroll = 0.0;
            state.edit_focus = false;
            state.identity.clear();
            state.rect = RECT::default();
            state.screen_rect = RECT::default();
            was_visible
        });
        hide_edit_window();
        if was_visible {
            unsafe {
                let _ = ShowWindow(self.result_hwnd, SW_HIDE);
            }
        }
    }

    pub(crate) fn hide_all(&mut self) {
        if !self.alive {
            return;
        }
        self.hide_voice_menu();
        self.hide_result();
        self.hide_toolbar();
    }

    pub(crate) fn hide_toolbar(&mut self) {
        if !self.alive {
            return;
        }
        let was_visible = TOOLBAR.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return false;
            };
            let was_visible = state.visible;
            state.visible = false;
            state.hover = None;
            state.pressed = None;
            state.tracking = false;
            was_visible
        });
        if was_visible {
            unsafe {
                let _ = ShowWindow(self.toolbar_hwnd, SW_HIDE);
            }
        }
    }

    /// 划词 UI 自己拥有的窗口；这些窗口获焦（例如追问输入框）不代表选区消失。
    pub(crate) fn owns_window(&self, hwnd: HWND) -> bool {
        self.alive
            && !hwnd.0.is_null()
            && (hwnd == self.toolbar_hwnd
                || hwnd == self.result_hwnd
                || hwnd == self.voice_hwnd
                || hwnd == self.edit_hwnd)
    }

    pub(crate) fn contains_point(&self, point: POINT) -> bool {
        if !self.alive {
            return false;
        }
        let in_toolbar = TOOLBAR.with(|cell| {
            cell.borrow()
                .as_ref()
                .is_some_and(|state| state.visible && point_in_rect(&state.rect, point))
        });
        if in_toolbar {
            return true;
        }
        let in_result = RESULT.with(|cell| {
            cell.borrow()
                .as_ref()
                .is_some_and(|state| state.visible && point_in_rect(&state.rect, point))
        });
        if in_result {
            return true;
        }
        VOICE.with(|cell| {
            cell.borrow()
                .as_ref()
                .is_some_and(|state| state.visible && point_in_rect(&state.rect, point))
        })
    }

    /// 推进加载动画相位；不再自行重绘，由控制器把相位变化并入一次合帧绘制。
    /// 返回工具条是否处于忙碌动画中（模式未变时 show_toolbar 会跳过重绘，需要补一次）。
    pub(crate) fn tick(&mut self) -> bool {
        if !self.alive {
            return false;
        }
        let mut toolbar_busy = false;
        TOOLBAR.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                if state.visible && matches!(state.mode, ToolbarMode::Busy(_)) {
                    state.phase = (state.phase + 0.42) % (PI * 2.0);
                    toolbar_busy = true;
                }
            }
        });
        RESULT.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                if state.visible && state.layout.kind == CardKind::Loading {
                    state.phase = (state.phase + 0.42) % (PI * 2.0);
                }
            }
        });
        toolbar_busy
    }

    pub(crate) fn repaint_toolbar_now(&mut self) {
        if self.alive {
            repaint_toolbar(self.toolbar_hwnd);
        }
    }

    pub(crate) fn composer_text(&self) -> Option<String> {
        let edit_hwnd = EDIT.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|state| state.visible)
                .map(|state| state.hwnd)
        })?;
        unsafe {
            let len = GetWindowTextLengthW(edit_hwnd);
            if len <= 0 {
                return Some(String::new());
            }
            let mut buffer = vec![0u16; len as usize + 1];
            let read = GetWindowTextW(edit_hwnd, &mut buffer);
            if read <= 0 {
                return Some(String::new());
            }
            let read = read.min(len) as usize;
            Some(String::from_utf16_lossy(&buffer[..read]))
        }
    }

    pub(crate) fn shutdown(&mut self) {
        if !self.alive {
            return;
        }
        self.alive = false;
        let edit = EDIT.with(|cell| cell.borrow_mut().take());
        if let Some(edit) = edit {
            unsafe {
                let _ = RemoveWindowSubclass(edit.hwnd, Some(edit_subclass_proc), EDIT_SUBCLASS_ID);
                if !edit.hwnd.0.is_null() {
                    let _ = DestroyWindow(edit.hwnd);
                }
                if !edit.font.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(edit.font.0));
                }
                if !edit.brush.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(edit.brush.0));
                }
            }
        }
        RESULT.with(|cell| {
            *cell.borrow_mut() = None;
        });
        TOOLBAR.with(|cell| {
            *cell.borrow_mut() = None;
        });
        VOICE.with(|cell| {
            *cell.borrow_mut() = None;
        });
        release_paint_buffers();
        unsafe {
            if !self.voice_hwnd.0.is_null() {
                let _ = DestroyWindow(self.voice_hwnd);
            }
            if !self.result_hwnd.0.is_null() {
                let _ = DestroyWindow(self.result_hwnd);
            }
            if !self.toolbar_hwnd.0.is_null() {
                let _ = DestroyWindow(self.toolbar_hwnd);
            }
        }
        self.edit_hwnd = HWND(ptr::null_mut());
        self.voice_hwnd = HWND(ptr::null_mut());
        self.result_hwnd = HWND(ptr::null_mut());
        self.toolbar_hwnd = HWND(ptr::null_mut());
    }
}

impl Drop for SelectionUi {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card_sd(card_w: f32, card_h: f32) -> impl Fn(f32, f32) -> f32 {
        move |px, py| sd_round_rect(px, py, 0.0, 0.0, card_w, card_h, 18.0)
    }

    fn reuse_rows(old_card_h: f32, new_card_h: f32, mt: i32) -> i32 {
        let cutoff = 13.0 * 3.5 + 2.0;
        let rows = (old_card_h.min(new_card_h) - cutoff + mt as f32 - 0.5).floor() as i32 + 1;
        rows.max(0)
    }

    #[test]
    fn shadow_mask_incremental_rows_match_full_build() {
        let (width, ml, mt, mb, card_w) = (500, 40, 32, 52, 420);
        let shadows = [(0.0, 10.0, 13.0, 0.16), (0.0, 2.0, 3.0, 0.08)];
        let origin = (ml as f32, mt as f32);
        for (old_card_h, new_card_h) in [(256.0, 433.0), (433.0, 256.0), (256.0, 720.0)] {
            let old_height = mt + old_card_h as i32 + mb;
            let new_height = mt + new_card_h as i32 + mb;
            let sd_old = card_sd(card_w as f32, old_card_h);
            let mut mask = ShadowMask::build(width, old_height, origin, &sd_old, &shadows);
            let sd_new = card_sd(card_w as f32, new_card_h);
            let reuse = reuse_rows(old_card_h, new_card_h, mt).clamp(0, new_height);
            mask.rebuild_rows(width, new_height, origin, &sd_new, &shadows, reuse);
            let fresh = ShadowMask::build(width, new_height, origin, &sd_new, &shadows);
            let n = width as usize * new_height as usize;
            assert_eq!(mask.cov.len(), n);
            assert_eq!(mask.outside.len(), n);
            let mut max_cov = 0.0f32;
            let mut max_out = 0.0f32;
            for i in 0..n {
                max_cov = max_cov.max((mask.cov[i] - fresh.cov[i]).abs());
                max_out = max_out.max((mask.outside[i] - fresh.outside[i]).abs());
            }
            assert!(
                max_cov <= 1e-3,
                "grow {old_card_h}->{new_card_h}: max_cov={max_cov}"
            );
            assert!(
                max_out <= 1e-3,
                "grow {old_card_h}->{new_card_h}: max_out={max_out}"
            );
        }
    }

    fn summary_card(text: &str) -> CardView {
        CardView {
            action: SelectionAction::Summarize,
            context_mode: ContextMode::Smart,
            context_applied: false,
            target: TranslationTarget::ChineseSimplified,
            status: CardStatus::Answer {
                text: text.to_string(),
                streaming: false,
            },
            menu: None,
            elapsed_ms: 0,
            ask_error: None,
            copied: false,
            source: String::new(),
            speaking: None,
            notice: None,
            pinned: false,
        }
    }

    #[test]
    fn every_card_kind_has_pin_button_left_of_close() {
        let statuses = [
            CardStatus::Loading,
            CardStatus::Answer {
                text: String::new(),
                streaming: true,
            },
            CardStatus::Answer {
                text: String::new(),
                streaming: false,
            },
            CardStatus::Error {
                message: "失败".to_string(),
            },
            CardStatus::Unconfigured,
            CardStatus::CopyError {
                message: "拷贝失败".to_string(),
            },
        ];
        for status in statuses {
            let mut card = summary_card("");
            card.status = status;
            let layout = compute_layout(&card, 96);
            let pin = layout
                .header_buttons
                .iter()
                .find(|button| button.icon == HeaderIcon::Pin)
                .expect("pin button");
            assert_eq!(pin.click, SelectionResultClick::TogglePin);
            let close = layout
                .header_buttons
                .iter()
                .find(|button| button.icon == HeaderIcon::Close)
                .expect("close button");
            assert!(pin.rect.x < close.rect.x);
            let rightmost = layout
                .header_buttons
                .iter()
                .max_by(|a, b| a.rect.x.total_cmp(&b.rect.x))
                .expect("rightmost button");
            assert_eq!(rightmost.icon, HeaderIcon::Close);
        }
    }

    #[test]
    fn card_identity_ignores_pinned_state() {
        let card = summary_card("hello");
        let mut pinned = card.clone();
        pinned.pinned = true;
        assert_eq!(card_identity(&card), card_identity(&pinned));
    }

    #[test]
    fn wrapped_summary_lines_fit_measured_content_width() {
        let text = concat!(
            "- 残留的 25–40 ms 尖峰源于 VM 调度噪声，测试时 VM 系统 CF 值高达 86%。\n",
            "- 在 Windows 11 虚拟机上，UI 线程的调度抖动会放大渲染耗时与首字延迟。\n",
            "- Takeaway Kicker + BodyStrong 混排时也要按各自字体真实测量宽度。\n",
            "结论：高负载场景下应优先排查 VM 调度噪声，而不是修改渲染管线。"
        );
        for dpi in [96, 120, 144, 192] {
            let layout = compute_layout(&summary_card(text), dpi);
            let max_right = layout.width - layout.content_left;
            for line in &layout.lines {
                if line.runs.is_empty() {
                    continue;
                }
                let width: f32 = line
                    .runs
                    .iter()
                    .map(|run| measure_width(dpi, run.font, &run.text))
                    .sum();
                let x = layout.content_left + line.indent + line.text_x.unwrap_or(0.0);
                assert!(
                    x + width <= max_right + 0.5,
                    "dpi {dpi}: line {:?} right={} > {}",
                    line.runs
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<Vec<_>>(),
                    x + width,
                    max_right
                );
            }
        }
    }

    #[test]
    fn wrap_runs_splits_long_bold_latin_by_measured_width() {
        let run = Run::new("WWWWWWWWWWWWWWWWWWWW", FontId::BodyStrong, TEXT);
        let max = 120.0;
        let lines = wrap_runs(&[run], max, 96);
        assert!(lines.len() > 1, "expected the long token to wrap");
        for line in &lines {
            let width: f32 = line
                .iter()
                .map(|piece| measure_width(96, piece.font, &piece.text))
                .sum();
            assert!(
                width <= max + 1.0,
                "wrapped line width {width} exceeds {max}"
            );
        }
    }
}
