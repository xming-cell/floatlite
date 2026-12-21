//! 划词助手 006c 的纯逻辑：上下文截断、翻译/摘要/搜索结果排版解析与「追问」交接校验。
//! 不访问网络、不写日志；解析容错模型输出标签与轻量 Markdown，展示文本不含原始标记。

use crate::core::selection::{
    SelectionAction, MAX_QUESTION_CHARS, MAX_RESULT_CHARS, MAX_SELECTION_CHARS,
};

pub(crate) const MAX_CONTEXT_CHARS: usize = 500;
pub(crate) const MAX_PROMPT_CHARS: usize = 200_000;

// 上下文与追问的字符上限不应超过划词/结果上限，保持同一来源。
const _: () = {
    assert!(MAX_CONTEXT_CHARS <= MAX_SELECTION_CHARS);
    assert!(MAX_QUESTION_CHARS <= MAX_RESULT_CHARS);
};

/// 取选区前文最后 500 个字符（按字符而非字节）。
pub(crate) fn clamp_before(before: &str) -> String {
    let count = before.chars().count();
    if count <= MAX_CONTEXT_CHARS {
        before.to_string()
    } else {
        before.chars().skip(count - MAX_CONTEXT_CHARS).collect()
    }
}

/// 取选区后文最前 500 个字符（按字符而非字节）。
pub(crate) fn clamp_after(after: &str) -> String {
    after.chars().take(MAX_CONTEXT_CHARS).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DictionaryCard {
    pub(crate) headword: String,
    pub(crate) phonetic_uk: String,
    pub(crate) phonetic_us: String,
    pub(crate) pos: String,
    pub(crate) meanings: Vec<String>,
    pub(crate) collocations: Vec<(String, String)>,
    pub(crate) examples: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TranslationCard {
    Dictionary(DictionaryCard),
    Sentence(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SummaryCard {
    pub(crate) points: Vec<String>,
    pub(crate) takeaway: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Inline {
    Text(String),
    Strong(String),
    Code(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarkdownBlock {
    Paragraph(Vec<Inline>),
    Bullet(Vec<Inline>),
    Ordered(usize, Vec<Inline>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskHandoff {
    pub(crate) prompt: String,
    pub(crate) answer: String,
    pub(crate) question: String,
}

/// 首问内容、已有回答与新问题校验通过后，组装追问交接数据。
pub(crate) fn ask_handoff(
    prompt: &str,
    answer: &str,
    question: &str,
) -> Result<AskHandoff, String> {
    if prompt.trim().is_empty() {
        return Err("缺少首次提问内容".to_string());
    }
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        return Err("首次提问内容过长".to_string());
    }
    let answer_trimmed = answer.trim();
    if answer_trimmed.is_empty() {
        return Err("暂无可沿用的回答".to_string());
    }
    if answer_trimmed.chars().count() > MAX_RESULT_CHARS {
        return Err("回答过长".to_string());
    }
    let question_trimmed = question.trim();
    if question_trimmed.is_empty() {
        return Err("请输入问题".to_string());
    }
    if question_trimmed.chars().count() > MAX_QUESTION_CHARS {
        return Err("问题过长（上限 2000 字）".to_string());
    }
    Ok(AskHandoff {
        prompt: prompt.to_string(),
        answer: answer_trimmed.to_string(),
        question: question_trimmed.to_string(),
    })
}

fn is_cjk(c: char) -> bool {
    let code = c as u32;
    matches!(
        code,
        0x2E80..=0x2FFF
            | 0x3000..=0x303F
            | 0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFFEF
    )
}

fn is_hr(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut count = 0usize;
    let mut marker: Option<char> = None;
    for c in trimmed.chars() {
        if c == ' ' || c == '\t' {
            continue;
        }
        if c == '-' || c == '*' || c == '_' {
            match marker {
                None => marker = Some(c),
                Some(m) if m == c => {}
                Some(_) => return false,
            }
            count += 1;
        } else {
            return false;
        }
    }
    count >= 3
}

fn strip_bullet(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if let Some(rest) = line.strip_prefix('•') {
        return Some(rest.trim_start());
    }
    for marker in ['-', '*'] {
        if let Some(rest) = line.strip_prefix(marker) {
            if rest
                .chars()
                .next()
                .map(|c| c.is_whitespace())
                .unwrap_or(false)
            {
                return Some(rest.trim_start());
            }
        }
    }
    None
}

fn strip_numbered(line: &str) -> Option<(usize, &str)> {
    let line = line.trim_start();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let rest = &line[i..];
    let sep = rest.chars().next()?;
    if sep != '.' && sep != ')' && sep != '、' {
        return None;
    }
    let after = &rest[sep.len_utf8()..];
    let boundary = sep == '、'
        || after.is_empty()
        || after
            .chars()
            .next()
            .map(|c| c.is_whitespace())
            .unwrap_or(false);
    if !boundary {
        return None;
    }
    let number = line[..i].parse::<usize>().ok()?;
    Some((number, after.trim_start()))
}

fn split_tag(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let idx = line.find([':', '：'])?;
    let tag = line[..idx].trim();
    if tag.is_empty() || tag.chars().count() > 24 {
        return None;
    }
    if !tag.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let colon = line[idx..].chars().next()?;
    Some((tag, &line[idx + colon.len_utf8()..]))
}

fn is_known_tag(tag: &str) -> bool {
    let upper = tag.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "WORD"
            | "PHON"
            | "POS"
            | "COLLOC"
            | "EXAMPLE"
            | "TEXT"
            | "POINT"
            | "TAKEAWAY"
            | "CONCLUSION"
    ) || tag == "结论"
}

fn is_upper_tag(tag: &str) -> bool {
    if tag.len() > 24 {
        return false;
    }
    let mut has_alpha = false;
    for c in tag.chars() {
        if c.is_ascii_alphabetic() {
            has_alpha = true;
        }
        if !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
            return false;
        }
    }
    has_alpha
}

fn strip_inline_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                if chars.peek() == Some(&'*') {
                    chars.next();
                } else {
                    out.push('*');
                }
            }
            '_' => {
                if chars.peek() == Some(&'_') {
                    chars.next();
                } else {
                    out.push('_');
                }
            }
            '`' => {}
            _ => out.push(c),
        }
    }
    out
}

fn strip_quote_prefix(mut line: &str) -> &str {
    loop {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('>') {
            line = rest.trim_start();
        } else {
            return line;
        }
    }
}

fn clean_line(line: &str) -> String {
    let mut line = line.trim();
    if line.is_empty() {
        return String::new();
    }
    loop {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('>') {
            line = rest.trim_start();
        } else {
            break;
        }
    }
    loop {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('#') {
            line = rest.trim_start();
        } else {
            break;
        }
    }
    loop {
        if is_hr(line) {
            return String::new();
        }
        let before = line;
        if let Some((tag, rest)) = split_tag(line) {
            if is_known_tag(tag) || is_upper_tag(tag) {
                line = rest.trim_start();
            }
        }
        if let Some(rest) = strip_bullet(line) {
            line = rest.trim_start();
        } else if let Some((_, rest)) = strip_numbered(line) {
            line = rest.trim_start();
        }
        if line == before {
            break;
        }
    }
    let cleaned = strip_inline_markers(line);
    let cleaned = cleaned.trim();
    if let Some((tag, rest)) = split_tag(cleaned) {
        if is_known_tag(tag) || is_upper_tag(tag) {
            return rest.trim().to_string();
        }
    }
    cleaned.to_string()
}

/// 去掉行标签、标题/引用/列表前缀与 **、__、反引号，并把多行折叠为单行。
pub(crate) fn clean_markup(text: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            continue;
        }
        let cleaned = clean_line(raw_line);
        if !cleaned.is_empty() {
            parts.push(cleaned);
        }
    }
    parts.join(" ").trim().to_string()
}

fn clean_item(text: &str) -> String {
    let mut s = text.trim();
    loop {
        let before = s;
        if let Some((tag, rest)) = split_tag(s) {
            if is_known_tag(tag) || is_upper_tag(tag) {
                s = rest.trim_start();
            }
        }
        if let Some(rest) = strip_bullet(s) {
            s = rest.trim_start();
        } else if let Some((_, rest)) = strip_numbered(s) {
            s = rest.trim_start();
        }
        if s == before {
            break;
        }
    }
    strip_inline_markers(s).trim().to_string()
}

fn find_pair(chars: &[char], start: usize, marker: char) -> Option<usize> {
    let mut j = start;
    while j + 1 < chars.len() {
        if chars[j] == marker && chars[j + 1] == marker {
            return Some(j);
        }
        j += 1;
    }
    None
}

fn find_backtick_close(chars: &[char], start: usize, run: usize) -> Option<usize> {
    let n = chars.len();
    let mut j = start;
    while j < n {
        if chars[j] == '`' {
            let mut r = 0usize;
            while j + r < n && chars[j + r] == '`' {
                r += 1;
            }
            if r >= run {
                return Some(j);
            }
            j += r;
        } else {
            j += 1;
        }
    }
    None
}

fn flush_text(out: &mut Vec<Inline>, text: &mut String) {
    if text.is_empty() {
        return;
    }
    let value = std::mem::take(text);
    if let Some(Inline::Text(prev)) = out.last_mut() {
        prev.push_str(&value);
    } else {
        out.push(Inline::Text(value));
    }
}

fn push_strong(out: &mut Vec<Inline>, inner: Vec<Inline>) {
    let mut buf = String::new();
    for item in inner {
        match item {
            Inline::Text(t) | Inline::Strong(t) => buf.push_str(&t),
            Inline::Code(code) => {
                if !buf.is_empty() {
                    out.push(Inline::Strong(std::mem::take(&mut buf)));
                }
                out.push(Inline::Code(code));
            }
        }
    }
    if !buf.is_empty() {
        out.push(Inline::Strong(buf));
    }
}

fn parse_inline_chars(chars: &[char]) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut text = String::new();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        if (c == '*' || c == '_') && i + 1 < n && chars[i + 1] == c {
            if let Some(end) = find_pair(chars, i + 2, c) {
                flush_text(&mut out, &mut text);
                let inner = parse_inline_chars(&chars[i + 2..end]);
                push_strong(&mut out, inner);
                i = end + 2;
                continue;
            }
            i += 2;
            continue;
        }
        if c == '`' {
            let mut run = 1usize;
            while i + run < n && chars[i + run] == '`' {
                run += 1;
            }
            if let Some(end) = find_backtick_close(chars, i + run, run) {
                flush_text(&mut out, &mut text);
                let content: String = chars[i + run..end].iter().collect();
                if !content.is_empty() {
                    out.push(Inline::Code(content));
                }
                i = end + run;
                continue;
            }
            i += run;
            continue;
        }
        text.push(c);
        i += 1;
    }
    flush_text(&mut out, &mut text);
    out
}

fn parse_inlines(text: &str) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    parse_inline_chars(&chars)
}

fn append_paragraph_line(buf: &mut String, line: &str) {
    let line = line.trim();
    if line.is_empty() {
        return;
    }
    if buf.is_empty() {
        buf.push_str(line);
        return;
    }
    let prev = buf.chars().last().unwrap();
    let next = line.chars().next().unwrap();
    if !(is_cjk(prev) || is_cjk(next)) {
        buf.push(' ');
    }
    buf.push_str(line);
}

fn strip_heading_closing(text: &str) -> &str {
    let trimmed = text.trim_end();
    if !trimmed.ends_with('#') {
        return trimmed;
    }
    let without = trimmed.trim_end_matches('#');
    let before_space = without
        .chars()
        .last()
        .map(|c| c.is_whitespace())
        .unwrap_or(false);
    if without.is_empty() || before_space {
        without.trim_end()
    } else {
        trimmed
    }
}

/// 轻量 Markdown 解析：段落、标题、无序/有序列表与 `**`/`__`/反引号行内标记。
pub(crate) fn parse_markdown(raw: &str) -> Vec<MarkdownBlock> {
    let mut blocks: Vec<MarkdownBlock> = Vec::new();
    let mut paragraph = String::new();

    fn flush(paragraph: &mut String, blocks: &mut Vec<MarkdownBlock>) {
        if paragraph.is_empty() {
            return;
        }
        let text = std::mem::take(paragraph);
        blocks.push(MarkdownBlock::Paragraph(parse_inlines(&text)));
    }

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        if is_hr(trimmed) {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        if trimmed.starts_with('#') {
            flush(&mut paragraph, &mut blocks);
            let content = trimmed.trim_start_matches('#').trim_start();
            let content = strip_heading_closing(content);
            blocks.push(MarkdownBlock::Paragraph(parse_inlines(content)));
            continue;
        }
        if let Some(content) = strip_bullet(trimmed) {
            flush(&mut paragraph, &mut blocks);
            blocks.push(MarkdownBlock::Bullet(parse_inlines(content.trim())));
            continue;
        }
        if let Some((number, content)) = strip_numbered(trimmed) {
            flush(&mut paragraph, &mut blocks);
            blocks.push(MarkdownBlock::Ordered(
                number,
                parse_inlines(content.trim()),
            ));
            continue;
        }
        append_paragraph_line(&mut paragraph, trimmed);
    }
    flush(&mut paragraph, &mut blocks);
    blocks
}

fn render_inlines(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Strong(t) | Inline::Code(t) => out.push_str(t),
        }
    }
    out.trim().to_string()
}

fn format_markdown(blocks: &[MarkdownBlock]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for block in blocks {
        let line = match block {
            MarkdownBlock::Paragraph(inlines) => render_inlines(inlines),
            MarkdownBlock::Bullet(inlines) => {
                let text = render_inlines(inlines);
                if text.is_empty() {
                    continue;
                }
                format!("• {}", text)
            }
            MarkdownBlock::Ordered(number, inlines) => {
                let text = render_inlines(inlines);
                if text.is_empty() {
                    continue;
                }
                format!("{}. {}", number, text)
            }
        };
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines.join("\n")
}

fn format_dictionary(card: &DictionaryCard) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !card.headword.is_empty() {
        lines.push(card.headword.clone());
    }
    let mut phonetics: Vec<String> = Vec::new();
    if !card.phonetic_uk.is_empty() {
        phonetics.push(format!("英 {}", card.phonetic_uk));
    }
    if !card.phonetic_us.is_empty() {
        phonetics.push(format!("美 {}", card.phonetic_us));
    }
    if !phonetics.is_empty() {
        lines.push(phonetics.join("  "));
    }
    if !card.meanings.is_empty() || !card.pos.is_empty() {
        let meanings = card.meanings.join("；");
        if card.pos.is_empty() {
            if !meanings.is_empty() {
                lines.push(meanings);
            }
        } else if meanings.is_empty() {
            lines.push(card.pos.clone());
        } else {
            lines.push(format!("{} {}", card.pos, meanings));
        }
    }
    for (en, zh) in &card.collocations {
        if zh.is_empty() {
            lines.push(format!("- {}", en));
        } else {
            lines.push(format!("- {} = {}", en, zh));
        }
    }
    for (en, zh) in &card.examples {
        if !en.is_empty() {
            lines.push(en.clone());
        }
        if !zh.is_empty() {
            lines.push(zh.clone());
        }
    }
    lines.join("\n")
}

fn format_summary(card: &SummaryCard) -> String {
    let mut lines: Vec<String> = card
        .points
        .iter()
        .filter(|point| !point.is_empty())
        .map(|point| format!("• {}", point))
        .collect();
    if let Some(takeaway) = card.takeaway.as_ref().filter(|text| !text.is_empty()) {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(format!("结论：{}", takeaway));
    }
    lines.join("\n")
}

/// 将一次 AI 原始输出按动作转换为可读纯文本（用于复制与面板首条消息）。
pub(crate) fn display_answer(action: SelectionAction, raw: &str) -> String {
    let text = match action {
        SelectionAction::Translate => match parse_translation(raw) {
            TranslationCard::Dictionary(card) => format_dictionary(&card),
            TranslationCard::Sentence(text) => text,
        },
        SelectionAction::Summarize => format_summary(&parse_summary(raw)),
        SelectionAction::AiSearch => format_markdown(&parse_markdown(raw)),
    };
    text.trim().to_string()
}

fn split_pos(content: &str) -> (String, String) {
    let content = content.trim();
    if content.is_empty() {
        return (String::new(), String::new());
    }
    let mut whitespace_at: Option<usize> = None;
    for (idx, c) in content.char_indices() {
        if c.is_whitespace() {
            whitespace_at = Some(idx);
            break;
        }
    }
    let (label_raw, rest_raw) = if let Some(idx) = whitespace_at {
        (&content[..idx], &content[idx..])
    } else if let Some(dot) = content.find('.') {
        let after = &content[dot + 1..];
        let starts_cjk = after.chars().next().map(is_cjk).unwrap_or(false);
        if starts_cjk {
            (&content[..=dot], after)
        } else {
            (content, "")
        }
    } else {
        (content, "")
    };
    let label = strip_inline_markers(label_raw).trim().to_string();
    let meaning = strip_inline_markers(rest_raw).trim().to_string();
    (label, meaning)
}

fn split_pair(content: &str, separators: &[&str]) -> Option<(String, String)> {
    let mut best: Option<(usize, usize)> = None;
    for sep in separators {
        if sep.is_empty() {
            continue;
        }
        if let Some(idx) = content.find(sep) {
            match best {
                Some((best_idx, best_len))
                    if best_idx < idx || (best_idx == idx && best_len >= sep.len()) => {}
                _ => best = Some((idx, sep.len())),
            }
        }
    }
    let (idx, len) = best?;
    let left = content[..idx].trim();
    let right = content[idx + len..].trim();
    let en = strip_inline_markers(left).trim().to_string();
    let zh = strip_inline_markers(right).trim().to_string();
    Some((en, zh))
}

fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    let lower = haystack.to_ascii_lowercase();
    lower.find(&needle.to_ascii_lowercase())
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn clean_phonetic_value(raw: &str) -> String {
    let s = raw.trim();
    let s = s.trim_start_matches(|c: char| {
        c == ':' || c == '：' || c == '=' || c == '→' || c.is_whitespace()
    });
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    let slashed = match (s.find('/'), s.rfind('/')) {
        (Some(start), Some(end)) if end > start => Some(s[start..=end].to_string()),
        _ => None,
    };
    slashed.unwrap_or_else(|| s.to_string())
}

fn parse_phonetics(content: &str) -> (String, String) {
    let mut uk = String::new();
    let mut us = String::new();
    let stripped = strip_inline_markers(content);
    let content = stripped.trim();
    if content.is_empty() {
        return (uk, us);
    }
    let mut parts: Vec<&str> = Vec::new();
    if content.contains('|') || content.contains('｜') {
        for part in content.split(['|', '｜']) {
            parts.push(part);
        }
    } else {
        let uk_pos = content.find('英').or_else(|| find_ci(content, "uk"));
        let us_pos = content.find('美').or_else(|| find_ci(content, "us"));
        match (uk_pos, us_pos) {
            (Some(a), Some(b)) => {
                let split_at = a.max(b);
                if split_at > 0 && split_at < content.len() {
                    let (left, right) = content.split_at(split_at);
                    parts.push(left);
                    parts.push(right);
                } else {
                    parts.push(content);
                }
            }
            _ => parts.push(content),
        }
    }
    for part in parts {
        let p = part.trim().trim_start_matches([':', '：', '=']);
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        if let Some(rest) = p.strip_prefix('英') {
            let value = clean_phonetic_value(rest);
            if !value.is_empty() {
                uk = value;
            }
        } else if let Some(rest) = p.strip_prefix('美') {
            let value = clean_phonetic_value(rest);
            if !value.is_empty() {
                us = value;
            }
        } else if let Some(rest) = strip_prefix_ci(p, "UK").or_else(|| strip_prefix_ci(p, "BrE")) {
            let value = clean_phonetic_value(rest);
            if !value.is_empty() {
                uk = value;
            }
        } else if let Some(rest) = strip_prefix_ci(p, "US").or_else(|| strip_prefix_ci(p, "AmE")) {
            let value = clean_phonetic_value(rest);
            if !value.is_empty() {
                us = value;
            }
        } else {
            let value = clean_phonetic_value(p);
            if !value.is_empty() {
                if uk.is_empty() {
                    uk = value;
                } else if us.is_empty() {
                    us = value;
                }
            }
        }
    }
    (uk, us)
}

/// 解析模型返回的翻译文本：行标签（WORD/PHON/POS/COLLOC/EXAMPLE/TEXT）或可读文本兜底。
pub(crate) fn parse_translation(raw: &str) -> TranslationCard {
    let mut headword: Option<String> = None;
    let mut phonetic_uk = String::new();
    let mut phonetic_us = String::new();
    let mut pos_labels: Vec<String> = Vec::new();
    let mut meanings: Vec<String> = Vec::new();
    let mut collocations: Vec<(String, String)> = Vec::new();
    let mut examples: Vec<(String, String)> = Vec::new();
    let mut text_lines: Vec<String> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();
    let mut saw_dict_tag = false;
    let mut saw_text_tag = false;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            continue;
        }
        let line = strip_quote_prefix(trimmed).trim();
        if line.is_empty() {
            continue;
        }
        if let Some((tag, rest)) = split_tag(line) {
            let rest_trim = rest.trim();
            match tag.to_ascii_uppercase().as_str() {
                "WORD" => {
                    saw_dict_tag = true;
                    let value = strip_inline_markers(rest_trim).trim().to_string();
                    if !value.is_empty() {
                        headword = Some(value);
                    }
                    continue;
                }
                "PHON" => {
                    saw_dict_tag = true;
                    let (uk, us) = parse_phonetics(rest_trim);
                    if !uk.is_empty() {
                        phonetic_uk = uk;
                    }
                    if !us.is_empty() {
                        phonetic_us = us;
                    }
                    continue;
                }
                "POS" => {
                    saw_dict_tag = true;
                    let (label, meaning) = split_pos(rest_trim);
                    if !label.is_empty() {
                        pos_labels.push(label);
                    }
                    if !meaning.is_empty() {
                        meanings.push(meaning);
                    }
                    continue;
                }
                "COLLOC" => {
                    saw_dict_tag = true;
                    let pair = split_pair(rest_trim, &["=>", "＝>", "||", "｜｜", "=", "＝"]);
                    if let Some((en, zh)) = pair {
                        if !en.is_empty() || !zh.is_empty() {
                            collocations.push((en, zh));
                        }
                    } else {
                        let en = strip_inline_markers(rest_trim).trim().to_string();
                        if !en.is_empty() {
                            collocations.push((en, String::new()));
                        }
                    }
                    continue;
                }
                "EXAMPLE" => {
                    saw_dict_tag = true;
                    let pair = split_pair(rest_trim, &["||", "｜｜", "|", "｜"]);
                    if let Some((en, zh)) = pair {
                        if !en.is_empty() || !zh.is_empty() {
                            examples.push((en, zh));
                        }
                    } else {
                        let en = strip_inline_markers(rest_trim).trim().to_string();
                        if !en.is_empty() {
                            examples.push((en, String::new()));
                        }
                    }
                    continue;
                }
                "TEXT" => {
                    saw_text_tag = true;
                    let value = strip_inline_markers(rest_trim).trim().to_string();
                    if !value.is_empty() {
                        text_lines.push(value);
                    }
                    continue;
                }
                _ => {}
            }
        }
        let value = clean_line(line);
        if !value.is_empty() {
            plain_lines.push(value);
        }
    }

    if saw_dict_tag {
        let mut plain_iter = plain_lines.into_iter();
        let headword = match headword {
            Some(value) if !value.is_empty() => value,
            _ => plain_iter.next().unwrap_or_default(),
        };
        let mut final_meanings = meanings;
        if final_meanings.is_empty() {
            final_meanings = plain_iter.collect();
        }
        return TranslationCard::Dictionary(DictionaryCard {
            headword,
            phonetic_uk: phonetic_uk.trim().to_string(),
            phonetic_us: phonetic_us.trim().to_string(),
            pos: pos_labels.join(" / "),
            meanings: final_meanings,
            collocations,
            examples,
        });
    }
    if saw_text_tag && !text_lines.is_empty() {
        return TranslationCard::Sentence(text_lines.join(" "));
    }
    TranslationCard::Sentence(clean_markup(raw))
}

fn split_plain_points(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut start = 0usize;
        let mut i = 0usize;
        while i < chars.len() {
            let c = chars[i];
            let mut end_here = matches!(c, '。' | '！' | '？' | '!' | '?' | '；' | ';');
            if c == '.' {
                let next = chars.get(i + 1).copied();
                if next.map(|n| n.is_whitespace()).unwrap_or(true) {
                    end_here = true;
                }
            }
            if end_here {
                let mut end = i + 1;
                while end < chars.len() {
                    let n = chars[end];
                    let closers = matches!(
                        n,
                        '。' | '！'
                            | '？'
                            | '!'
                            | '?'
                            | '；'
                            | ';'
                            | '”'
                            | '」'
                            | '』'
                            | '）'
                            | ')'
                            | '"'
                    );
                    let dot_end = n == '.'
                        && chars
                            .get(end + 1)
                            .map(|x| x.is_whitespace())
                            .unwrap_or(true);
                    if closers || dot_end {
                        end += 1;
                    } else {
                        break;
                    }
                }
                let chunk: String = chars[start..end].iter().collect();
                let chunk = chunk.trim();
                if !chunk.is_empty() {
                    out.push(chunk.to_string());
                }
                start = end;
                i = end;
                continue;
            }
            i += 1;
        }
        if start < chars.len() {
            let chunk: String = chars[start..].iter().collect();
            let chunk = chunk.trim();
            if !chunk.is_empty() {
                out.push(chunk.to_string());
            }
        }
    }
    out
}

/// 解析摘要：POINT/要点行、列表行、TAKEAWAY/CONCLUSION/结论行，缺省时按句切分纯文本。
pub(crate) fn parse_summary(raw: &str) -> SummaryCard {
    let mut points: Vec<String> = Vec::new();
    let mut takeaway: Option<String> = None;
    let mut plain: Vec<String> = Vec::new();

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            continue;
        }
        if is_hr(trimmed) {
            continue;
        }
        let unquoted = strip_quote_prefix(trimmed);
        let stripped = strip_inline_markers(unquoted);
        let line = stripped.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((tag, rest)) = split_tag(line) {
            if tag.eq_ignore_ascii_case("POINT") {
                let item = clean_item(rest);
                if !item.is_empty() {
                    points.push(item);
                }
                continue;
            }
            let is_takeaway = tag.eq_ignore_ascii_case("TAKEAWAY")
                || tag.eq_ignore_ascii_case("CONCLUSION")
                || tag == "结论";
            if is_takeaway {
                let item = clean_item(rest);
                if !item.is_empty() {
                    takeaway = Some(item);
                }
                continue;
            }
        }
        if let Some(rest) = strip_bullet(line) {
            let item = clean_item(rest);
            if !item.is_empty() {
                points.push(item);
            }
            continue;
        }
        if let Some((_, rest)) = strip_numbered(line) {
            let item = clean_item(rest);
            if !item.is_empty() {
                points.push(item);
            }
            continue;
        }
        let cleaned = clean_line(line);
        if !cleaned.is_empty() {
            plain.push(cleaned);
        }
    }

    if points.is_empty() && !plain.is_empty() {
        points = split_plain_points(&plain.join("\n"));
    }
    if points.is_empty() && takeaway.is_none() {
        let fallback = clean_markup(raw);
        if !fallback.is_empty() {
            points.push(fallback);
        }
    }
    points.truncate(8);
    SummaryCard { points, takeaway }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(value: &str) -> String {
        value.to_string()
    }

    fn pair(left: &str, right: &str) -> (String, String) {
        (left.to_string(), right.to_string())
    }

    #[test]
    fn constants_match_contract() {
        assert_eq!(MAX_CONTEXT_CHARS, 500);
        assert_eq!(MAX_PROMPT_CHARS, 200_000);
        assert_eq!(MAX_SELECTION_CHARS, 8000);
        assert_eq!(MAX_QUESTION_CHARS, 2000);
        assert_eq!(MAX_RESULT_CHARS, 20_000);
    }

    #[test]
    fn parses_full_dictionary_tags_and_code_fences() {
        let raw = "```\nWORD: allocate\nPHON: 英 /ˈæləkeɪt/ | 美 /ˈæləkeɪt/\nPOS: v. 分配；拨出\nPOS: n. 分配\nCOLLOC: allocate resources = 分配资源\nCOLLOC: allocate funds || 拨款\nCOLLOC: allocate time => 安排时间\nEXAMPLE: The manager allocated funds. || 经理分配了资金。\n```";
        let card = match parse_translation(raw) {
            TranslationCard::Dictionary(card) => card,
            other => panic!("expected dictionary, got {other:?}"),
        };
        assert_eq!(card.headword, "allocate");
        assert_eq!(card.phonetic_uk, "/ˈæləkeɪt/");
        assert_eq!(card.phonetic_us, "/ˈæləkeɪt/");
        assert_eq!(card.pos, "v. / n.");
        assert_eq!(card.meanings, vec![s("分配；拨出"), s("分配")]);
        assert_eq!(
            card.collocations,
            vec![
                pair("allocate resources", "分配资源"),
                pair("allocate funds", "拨款"),
                pair("allocate time", "安排时间"),
            ]
        );
        assert_eq!(
            card.examples,
            vec![pair("The manager allocated funds.", "经理分配了资金。")]
        );
    }

    #[test]
    fn parses_case_insensitive_fullwidth_tags_and_plain_fallbacks() {
        let raw = "phon：英 /ˈæb/ | 美 /æb/\nallocate\nv. 分配；拨出";
        let card = match parse_translation(raw) {
            TranslationCard::Dictionary(card) => card,
            other => panic!("expected dictionary, got {other:?}"),
        };
        assert_eq!(card.headword, "allocate");
        assert_eq!(card.phonetic_uk, "/ˈæb/");
        assert_eq!(card.phonetic_us, "/æb/");
        assert_eq!(card.pos, "");
        assert_eq!(card.meanings, vec![s("v. 分配；拨出")]);

        let raw = "word: allocate\nv. 分配；拨出";
        let card = match parse_translation(raw) {
            TranslationCard::Dictionary(card) => card,
            other => panic!("expected dictionary, got {other:?}"),
        };
        assert_eq!(card.headword, "allocate");
        assert!(card.phonetic_uk.is_empty());
        assert!(card.phonetic_us.is_empty());
        assert_eq!(card.pos, "");
        assert_eq!(card.meanings, vec![s("v. 分配；拨出")]);
    }

    #[test]
    fn dictionary_defaults_phonetics_and_pos() {
        let raw = "WORD: **test**\nPHON: 美 /test/\nPOS: n. `测试`";
        let card = match parse_translation(raw) {
            TranslationCard::Dictionary(card) => card,
            other => panic!("expected dictionary, got {other:?}"),
        };
        assert_eq!(card.headword, "test");
        assert_eq!(card.phonetic_uk, "");
        assert_eq!(card.phonetic_us, "/test/");
        assert_eq!(card.pos, "n.");
        assert_eq!(card.meanings, vec![s("测试")]);
        assert!(card.collocations.is_empty());
        assert!(card.examples.is_empty());
    }

    #[test]
    fn parses_text_tag_as_sentence_without_markup() {
        let raw = "```text\nTEXT: **你好**，世界。\n```";
        match parse_translation(raw) {
            TranslationCard::Sentence(text) => assert_eq!(text, "你好，世界。"),
            other => panic!("expected sentence, got {other:?}"),
        }
        let raw = "text: Hello\nTEXT：world";
        match parse_translation(raw) {
            TranslationCard::Sentence(text) => assert_eq!(text, "Hello world"),
            other => panic!("expected sentence, got {other:?}"),
        }
    }

    #[test]
    fn fallback_translation_strips_all_markup_and_tags() {
        let raw = "**Bold** start and `code` here.\n- item one\n1. item two";
        let text = match parse_translation(raw) {
            TranslationCard::Sentence(text) => text,
            other => panic!("expected sentence, got {other:?}"),
        };
        assert_eq!(text, "Bold start and code here. item one item two");
        assert!(!text.contains("**"));
        assert!(!text.contains('`'));

        let text = match parse_translation("FOO: **bar**") {
            TranslationCard::Sentence(text) => text,
            other => panic!("expected sentence, got {other:?}"),
        };
        assert_eq!(text, "bar");
        assert!(!text.contains("FOO:"));
    }

    #[test]
    fn parses_summary_tags_bullets_and_takeaways() {
        let raw = "## 总结\n---\nPOINT: **第一点**\nPOINT: - 第二点\n- 补充点\n* 星号点\n1. 编号点\nTAKEAWAY: **核心结论**";
        let card = parse_summary(raw);
        assert_eq!(
            card.points,
            vec![
                s("第一点"),
                s("第二点"),
                s("补充点"),
                s("星号点"),
                s("编号点")
            ]
        );
        assert_eq!(card.takeaway.as_deref(), Some("核心结论"));

        let card = parse_summary("POINT: a\n结论：最终结论");
        assert_eq!(card.takeaway.as_deref(), Some("最终结论"));
        let card = parse_summary("POINT: a\nconclusion: done");
        assert_eq!(card.takeaway.as_deref(), Some("done"));
    }

    #[test]
    fn summary_falls_back_to_bullets_or_sentences() {
        let card = parse_summary("- 甲\n* 乙\n• 丙\n1. 丁\n2) 戊");
        assert_eq!(
            card.points,
            vec![s("甲"), s("乙"), s("丙"), s("丁"), s("戊")]
        );
        assert_eq!(card.takeaway, None);

        let card = parse_summary("第一句。第二句！第三句？\nEnglish one. English two! End");
        assert_eq!(
            card.points,
            vec![
                s("第一句。"),
                s("第二句！"),
                s("第三句？"),
                s("English one."),
                s("English two!"),
                s("End"),
            ]
        );

        let first = "a".repeat(90);
        let second = "b".repeat(90);
        let card = parse_summary(&format!("{first}. {second}."));
        assert_eq!(card.points, vec![format!("{first}."), format!("{second}.")]);

        let card = parse_summary("只有正文");
        assert_eq!(card.points, vec![s("只有正文")]);
        let card = parse_summary("## 只有标题");
        assert_eq!(card.points, vec![s("只有标题")]);
        let card = parse_summary("   ");
        assert!(card.points.is_empty());
    }

    #[test]
    fn summary_truncates_to_eight_points_and_keeps_takeaway() {
        let mut raw = String::new();
        for index in 1..=10 {
            raw.push_str(&format!("- 要点{index}\n"));
        }
        raw.push_str("TAKEAWAY: 记住要点");
        let card = parse_summary(&raw);
        assert_eq!(card.points.len(), 8);
        assert_eq!(card.points[0], "要点1");
        assert_eq!(card.points[7], "要点8");
        assert_eq!(card.takeaway.as_deref(), Some("记住要点"));
    }

    #[test]
    fn parses_markdown_blocks_bold_code_lists_and_headings() {
        let raw = "# 标题 **重点**\n\n第一行\nsecond line\n\n- 项一\n* **加粗** 与 `code`\n• 项三\n1. 有序一\n2) 有序二\n\n---\n**单独**";
        let blocks = parse_markdown(raw);
        assert_eq!(
            blocks,
            vec![
                MarkdownBlock::Paragraph(vec![Inline::Text(s("标题 ")), Inline::Strong(s("重点"))]),
                MarkdownBlock::Paragraph(vec![Inline::Text(s("第一行second line"))]),
                MarkdownBlock::Bullet(vec![Inline::Text(s("项一"))]),
                MarkdownBlock::Bullet(vec![
                    Inline::Strong(s("加粗")),
                    Inline::Text(s(" 与 ")),
                    Inline::Code(s("code")),
                ]),
                MarkdownBlock::Bullet(vec![Inline::Text(s("项三"))]),
                MarkdownBlock::Ordered(1, vec![Inline::Text(s("有序一"))]),
                MarkdownBlock::Ordered(2, vec![Inline::Text(s("有序二"))]),
                MarkdownBlock::Paragraph(vec![Inline::Strong(s("单独"))]),
            ]
        );
    }

    #[test]
    fn markdown_paragraphs_join_ascii_with_space_and_ignore_fences_and_rules() {
        let blocks = parse_markdown("hello\nworld\n\n```rust\nsecond\n```\n***\n___");
        assert_eq!(
            blocks,
            vec![
                MarkdownBlock::Paragraph(vec![Inline::Text(s("hello world"))]),
                MarkdownBlock::Paragraph(vec![Inline::Text(s("second"))]),
            ]
        );
        assert!(parse_markdown("```\n```").is_empty());
    }

    #[test]
    fn markdown_inline_keeps_single_star_and_drops_unmatched_markers() {
        let blocks = parse_markdown(
            "a * b and **bold** and __strong__ and `code` and **unclosed and `unclosed",
        );
        assert_eq!(
            blocks,
            vec![MarkdownBlock::Paragraph(vec![
                Inline::Text(s("a * b and ")),
                Inline::Strong(s("bold")),
                Inline::Text(s(" and ")),
                Inline::Strong(s("strong")),
                Inline::Text(s(" and ")),
                Inline::Code(s("code")),
                Inline::Text(s(" and unclosed and unclosed")),
            ])]
        );
        let rendered = render_inlines(match &blocks[0] {
            MarkdownBlock::Paragraph(inlines) => inlines,
            other => panic!("expected paragraph, got {other:?}"),
        });
        assert!(!rendered.contains("**"));
        assert!(!rendered.contains('`'));
        assert!(rendered.contains('*'));
    }

    #[test]
    fn markdown_ordered_list_accepts_dot_paren_and_ideographic_marker() {
        let blocks = parse_markdown("1. one\n2) two\n3、三");
        assert_eq!(
            blocks,
            vec![
                MarkdownBlock::Ordered(1, vec![Inline::Text(s("one"))]),
                MarkdownBlock::Ordered(2, vec![Inline::Text(s("two"))]),
                MarkdownBlock::Ordered(3, vec![Inline::Text(s("三"))]),
            ]
        );
        assert_eq!(
            parse_markdown("## 标题 ##"),
            vec![MarkdownBlock::Paragraph(vec![Inline::Text(s("标题"))])]
        );
        assert_eq!(
            parse_markdown("# C#"),
            vec![MarkdownBlock::Paragraph(vec![Inline::Text(s("C#"))])]
        );
    }

    #[test]
    fn display_answer_translate_formats_dictionary_and_sentence() {
        let raw = "WORD: allocate\nPHON: 英 /ˈæləkeɪt/ | 美 /ˈæləkeɪt/\nPOS: v. 分配；拨出\nCOLLOC: allocate resources = 分配资源\nEXAMPLE: We allocated funds. || 我们分配了资金。";
        let out = display_answer(SelectionAction::Translate, raw);
        assert_eq!(
            out,
            "allocate\n英 /ˈæləkeɪt/  美 /ˈæləkeɪt/\nv. 分配；拨出\n- allocate resources = 分配资源\nWe allocated funds.\n我们分配了资金。"
        );
        assert!(!out.contains("WORD:"));
        assert!(!out.contains("POS:"));
        assert!(!out.contains("**"));

        let out = display_answer(
            SelectionAction::Translate,
            "WORD: test\nPHON: 英 /test/\nPOS: n. 测试",
        );
        assert_eq!(out, "test\n英 /test/\nn. 测试");

        assert_eq!(
            display_answer(SelectionAction::Translate, "TEXT: **你好**"),
            "你好"
        );
        assert_eq!(
            display_answer(SelectionAction::Translate, "**plain** `text`"),
            "plain text"
        );
    }

    #[test]
    fn display_answer_summarize_formats_points_and_takeaway() {
        let raw = "POINT: **第一点**\nPOINT: 第二点\nTAKEAWAY: 总结一下";
        let out = display_answer(SelectionAction::Summarize, raw);
        assert_eq!(out, "• 第一点\n• 第二点\n\n结论：总结一下");
        assert!(!out.contains("**"));
        assert_eq!(
            display_answer(SelectionAction::Summarize, "只有一句话"),
            "• 只有一句话"
        );
        assert_eq!(
            display_answer(SelectionAction::Summarize, "POINT: 只有一点"),
            "• 只有一点"
        );
    }

    #[test]
    fn display_answer_ai_search_renders_markdown_as_plain_lines() {
        let raw = "## **标题**\n\n第一段\n继续\n\n- 项 `a`\n1. 有序\n\n---\n**加粗** 文本";
        let out = display_answer(SelectionAction::AiSearch, raw);
        assert_eq!(out, "标题\n第一段继续\n• 项 a\n1. 有序\n加粗 文本");
        assert!(!out.contains("**"));
        assert!(!out.contains('`'));
        assert!(!out.contains('#'));
    }

    #[test]
    fn clean_markup_strips_prefixes_and_markers_into_one_line() {
        let raw = "> # 标题\n\n- **要点** 一\n1. `代码` 说明\n---\n> 引用";
        assert_eq!(clean_markup(raw), "标题 要点 一 代码 说明 引用");
        assert_eq!(clean_markup("**a**\n__b__\n`c`\n## d\n> e"), "a b c d e");
        assert_eq!(clean_markup("   \n\n"), "");
    }

    #[test]
    fn ask_handoff_trims_only_answer_and_question_but_keeps_prompt() {
        let handoff = ask_handoff("  首次 prompt  ", "  答案  \n", "  问题？ ").unwrap();
        assert_eq!(handoff.prompt, "  首次 prompt  ");
        assert_eq!(handoff.answer, "答案");
        assert_eq!(handoff.question, "问题？");
    }

    #[test]
    fn ask_handoff_enforces_limits_and_exact_errors() {
        assert_eq!(ask_handoff("", "a", "q").unwrap_err(), "缺少首次提问内容");
        assert_eq!(
            ask_handoff("   ", "a", "q").unwrap_err(),
            "缺少首次提问内容"
        );
        let long_prompt = "a".repeat(MAX_PROMPT_CHARS + 1);
        assert_eq!(
            ask_handoff(&long_prompt, "a", "q").unwrap_err(),
            "首次提问内容过长"
        );
        assert!(ask_handoff(&"a".repeat(MAX_PROMPT_CHARS), "a", "q").is_ok());

        assert_eq!(
            ask_handoff("p", "   ", "q").unwrap_err(),
            "暂无可沿用的回答"
        );
        let long_answer = "a".repeat(MAX_RESULT_CHARS + 1);
        assert_eq!(ask_handoff("p", &long_answer, "q").unwrap_err(), "回答过长");
        assert!(ask_handoff("p", &"a".repeat(MAX_RESULT_CHARS), "q").is_ok());

        assert_eq!(ask_handoff("p", "a", "   ").unwrap_err(), "请输入问题");
        let long_question = "问".repeat(MAX_QUESTION_CHARS + 1);
        assert_eq!(
            ask_handoff("p", "a", &long_question).unwrap_err(),
            "问题过长（上限 2000 字）"
        );
        assert_eq!(
            ask_handoff("p", "a", &long_question).unwrap_err(),
            format!("问题过长（上限 {} 字）", MAX_QUESTION_CHARS)
        );
        let handoff = ask_handoff("p", "a", &"问".repeat(MAX_QUESTION_CHARS)).unwrap();
        assert_eq!(handoff.question.chars().count(), MAX_QUESTION_CHARS);
    }

    #[test]
    fn context_clamping_counts_chars_and_keeps_the_right_side() {
        let repeated = "abcdefghij".repeat(60);
        assert_eq!(clamp_before(&repeated), "abcdefghij".repeat(50));
        assert_eq!(clamp_after(&repeated), "abcdefghij".repeat(50));
        assert_eq!(clamp_before(&repeated).chars().count(), MAX_CONTEXT_CHARS);
        assert_eq!(clamp_after(&repeated).chars().count(), MAX_CONTEXT_CHARS);

        let distinct: String = format!("{}Z", "0123456789".repeat(50));
        let before = clamp_before(&distinct);
        assert_eq!(before.chars().count(), MAX_CONTEXT_CHARS);
        assert!(before.starts_with('1'));
        assert!(before.ends_with('Z'));
        let after = clamp_after(&distinct);
        assert_eq!(after.chars().count(), MAX_CONTEXT_CHARS);
        assert!(after.starts_with('0'));
        assert!(after.ends_with('9'));
        assert!(!after.contains('Z'));

        let short = "你好🙂世界";
        assert_eq!(clamp_before(short), short);
        assert_eq!(clamp_after(short), short);
        let cjk = "界".repeat(600);
        let clamped = clamp_before(&cjk);
        assert_eq!(clamped.chars().count(), MAX_CONTEXT_CHARS);
        assert!(clamped.chars().all(|c| c == '界'));
        let emoji = "🙂".repeat(501);
        assert_eq!(clamp_before(&emoji), "🙂".repeat(MAX_CONTEXT_CHARS));
        assert_eq!(clamp_after(&emoji), "🙂".repeat(MAX_CONTEXT_CHARS));
    }
}
