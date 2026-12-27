//! 014 本地只读工具：计算器、单位换算、常见方程求解与当前日期时间。
//! 纯 Rust 数值/单位逻辑，不联网、不读写文件、不执行任意代码；只接受有限长度的参数。

use serde_json::{json, Value};
use std::collections::BTreeSet;
#[cfg(windows)]
use std::time::{SystemTime, UNIX_EPOCH};

/// 每次回答最多执行多少次本地工具调用。
pub(crate) const MAX_LOCAL_TOOL_CALLS: usize = 8;

const MAX_ARGUMENT_CHARS: usize = 16 * 1024;
const MAX_EXPRESSION_CHARS: usize = 320;
const MAX_EQUATION_CHARS: usize = 280;
const MAX_EQUATIONS: usize = 2;
const MAX_UNIT_CHARS: usize = 32;
const MAX_PARSE_DEPTH: usize = 48;
const ROOT_MIN: f64 = -1_000_000.0;
const ROOT_MAX: f64 = 1_000_000.0;
const ROOT_STEP_INNER: f64 = 2.0;
const ROOT_STEP_OUTER: f64 = 100.0;
const MAX_NUMERIC_ROOTS: usize = 8;

/// 解析校验后的本地工具调用。工具名与参数结构在这里固定，模型不能自由扩展。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LocalCall {
    Calculate {
        expression: String,
    },
    Convert {
        value: f64,
        from: String,
        to: String,
    },
    Solve {
        equations: Vec<String>,
    },
    CurrentDatetime,
}

impl LocalCall {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Calculate { .. } => "calculate",
            Self::Convert { .. } => "convert_units",
            Self::Solve { .. } => "solve_equations",
            Self::CurrentDatetime => "current_datetime",
        }
    }

    /// 展示在工具卡片中的简短输入摘要（不含任何 HTML）。
    pub(crate) fn input_summary(&self) -> String {
        match self {
            Self::Calculate { expression } => expression.trim().to_string(),
            Self::Convert { value, from, to } => {
                format!("{} {} → {}", format_number(*value), from.trim(), to.trim())
            }
            Self::Solve { equations } => equations.join("；"),
            Self::CurrentDatetime => "本地日期时间".to_string(),
        }
    }
}

pub(crate) fn is_local_tool(name: &str) -> bool {
    matches!(
        name,
        "calculate" | "convert_units" | "solve_equations" | "current_datetime"
    )
}

/// 给支持 function calling 的聊天模型声明的本地工具定义。
pub(crate) fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "calculate",
                "description": "纯本地算术/数值表达式求值，不联网、不执行代码。支持 + - * /、^（幂，右结合）、括号、一元正负号、sqrt()、abs()、pi、e 与百分号（如 15% = 0.15）。只做数值计算；单位换算请用 convert_units，解方程请用 solve_equations。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "expression": {
                            "type": "string",
                            "description": "要计算的单个数值表达式，例如 (12.5*4+3)/2 或 sqrt(16)+2^3"
                        }
                    },
                    "required": ["expression"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "convert_units",
                "description": "纯本地单位换算，不联网。支持长度、面积、体积、质量、温度、速度、时间、数据、压力、能量。KB/MB/GB 为十进制（1000 进制），KiB/MiB/GiB 为二进制（1024 进制），b 表示字节、bit 表示位。不支持货币汇率。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "value": { "type": "number", "description": "要换算的数值" },
                        "from": { "type": "string", "description": "源单位，例如 km、°C、GB、mph" },
                        "to": { "type": "string", "description": "目标单位，例如 m、°F、MB、km/h" }
                    },
                    "required": ["value", "from", "to"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "solve_equations",
                "description": "纯本地解常见方程，不联网。传入 1–2 个方程字符串：一元一次/二次方程（如 x^2-5x+6=0）、二元一次方程组（如 ['2x+3y=8','x-y=1']）、比例（a:b=c:d 或分式）、含 sqrt/abs 的一元方程（在 [-1000000,1000000] 内数值求实根）。不是任意符号计算器；不支持的方程会返回说明。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "equations": {
                            "type": "array",
                            "items": { "type": "string" },
                            "minItems": 1,
                            "maxItems": 2,
                            "description": "1–2 个含等号的方程字符串；变量用字母表示。多个方程请分成数组元素（也接受单个字符串内用分号分隔）"
                        }
                    },
                    "required": ["equations"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "current_datetime",
                "description": "获取当前本地日期时间、星期、UTC 时间与 Unix 毫秒时间戳；纯本地读取系统时钟，不联网。询问现在几点、今天几号、星期几时调用。",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
    ]
}

/// 解析本地工具参数；结构/类型/长度错误按协议错误处理（由引擎回退普通对话）。
pub(crate) fn parse_local_call(name: &str, raw: &str) -> Result<LocalCall, &'static str> {
    if raw.trim().is_empty() {
        if name == "current_datetime" {
            return Ok(LocalCall::CurrentDatetime);
        }
        return Err("empty arguments");
    }
    if raw.chars().count() > MAX_ARGUMENT_CHARS {
        return Err("arguments too large");
    }
    let value: Value = serde_json::from_str(raw).map_err(|_| "bad json")?;
    let Some(object) = value.as_object() else {
        return Err("arguments not object");
    };
    match name {
        "calculate" => {
            if object.len() != 1 {
                return Err("unexpected fields");
            }
            let Some(expression) = object.get("expression").and_then(Value::as_str) else {
                return Err("expression missing");
            };
            let expression = expression.trim();
            if expression.is_empty() {
                return Err("expression empty");
            }
            if expression.chars().count() > MAX_EXPRESSION_CHARS {
                return Err("expression too long");
            }
            Ok(LocalCall::Calculate {
                expression: expression.to_string(),
            })
        }
        "convert_units" => {
            if object.len() != 3 {
                return Err("unexpected fields");
            }
            let Some(value) = object.get("value").and_then(Value::as_f64) else {
                return Err("value missing");
            };
            if !value.is_finite() {
                return Err("value not finite");
            }
            let Some(from) = object.get("from").and_then(Value::as_str) else {
                return Err("from missing");
            };
            let Some(to) = object.get("to").and_then(Value::as_str) else {
                return Err("to missing");
            };
            let from = clean_unit(from)?;
            let to = clean_unit(to)?;
            Ok(LocalCall::Convert { value, from, to })
        }
        "solve_equations" => {
            if object.len() != 1 {
                return Err("unexpected fields");
            }
            let raw_items: Vec<&str> = match object.get("equations") {
                Some(Value::String(text)) => vec![text.as_str()],
                Some(Value::Array(items)) => {
                    let mut texts = Vec::with_capacity(items.len());
                    for item in items {
                        let Some(text) = item.as_str() else {
                            return Err("equation not string");
                        };
                        texts.push(text);
                    }
                    texts
                }
                _ => return Err("equations missing"),
            };
            let mut equations = Vec::new();
            for text in raw_items {
                for part in text.split([';', '；', '\n']) {
                    let part = part.trim();
                    if part.is_empty() {
                        continue;
                    }
                    if part.chars().count() > MAX_EQUATION_CHARS {
                        return Err("equation too long");
                    }
                    equations.push(part.to_string());
                    if equations.len() > MAX_EQUATIONS {
                        return Err("too many equations");
                    }
                }
            }
            if equations.is_empty() {
                return Err("equations empty");
            }
            Ok(LocalCall::Solve { equations })
        }
        "current_datetime" => {
            if !object.is_empty() {
                return Err("unexpected fields");
            }
            Ok(LocalCall::CurrentDatetime)
        }
        _ => Err("unknown local tool"),
    }
}

fn clean_unit(raw: &str) -> Result<String, &'static str> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("unit empty");
    }
    if text.chars().count() > MAX_UNIT_CHARS {
        return Err("unit too long");
    }
    if text.chars().any(char::is_control) {
        return Err("unit has control char");
    }
    Ok(text.to_string())
}

/// 执行一个本地工具；错误文本是面向模型/用户的简短说明，可直接放进 tool 消息。
pub(crate) fn execute(call: &LocalCall) -> Result<String, String> {
    match call {
        LocalCall::Calculate { expression } => {
            let value = eval_calculator(expression).map_err(|err| format!("计算失败：{err}"))?;
            Ok(format!("{} = {}", expression.trim(), format_number(value)))
        }
        LocalCall::Convert { value, from, to } => {
            let result =
                convert_units(*value, from, to).map_err(|err| format!("换算失败：{err}"))?;
            Ok(format!(
                "{} {} = {} {}",
                format_number(*value),
                from.trim(),
                format_number(result),
                to.trim()
            ))
        }
        LocalCall::Solve { equations } => {
            solve_equations(equations).map_err(|err| format!("求解失败：{err}"))
        }
        LocalCall::CurrentDatetime => Ok(current_datetime_text()),
    }
}

// ---------------------------------------------------------------------------
// 数字格式化
// ---------------------------------------------------------------------------

fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "未定义".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let abs = value.abs();
    if !(1e-6..1e15).contains(&abs) {
        let raw = format!("{value:.11e}");
        let Some((mantissa, exponent)) = raw.split_once('e') else {
            return raw;
        };
        let mantissa = trim_decimal_zeros(mantissa);
        let exponent = exponent.trim_start_matches('+');
        let exponent = exponent
            .strip_prefix('-')
            .map(|rest| format!("-{}", rest.trim_start_matches('0')))
            .unwrap_or_else(|| exponent.trim_start_matches('0').to_string());
        let exponent = if exponent.is_empty() || exponent == "-" {
            "0".to_string()
        } else {
            exponent
        };
        return format!("{mantissa}e{exponent}");
    }
    let digits_before = abs.log10().floor() as i32 + 1;
    let decimals = (12 - digits_before).clamp(0, 12) as usize;
    trim_decimal_zeros(&format!("{value:.decimals$}"))
}

fn trim_decimal_zeros(text: &str) -> String {
    if !text.contains('.') {
        return text.to_string();
    }
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

// ---------------------------------------------------------------------------
// 表达式解析与求值
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Number(f64),
    Var(String),
    Neg(Box<Expr>),
    Binary(Box<Expr>, BinaryOp, Box<Expr>),
    Call(String, Box<Expr>),
}

fn normalize_expression(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '×' | '·' | '⋅' => out.push('*'),
            '÷' | '∕' | '⁄' => out.push('/'),
            '−' | '–' | '—' => out.push('-'),
            '＋' => out.push('+'),
            '（' => out.push('('),
            '）' => out.push(')'),
            '，' => out.push(','),
            '；' => out.push(';'),
            '：' => out.push(':'),
            '％' => out.push('%'),
            '²' => out.push_str("^2"),
            '³' => out.push_str("^3"),
            'π' => out.push_str("pi"),
            _ => out.push(ch),
        }
    }
    out
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let normalized = normalize_expression(input);
    let chars: Vec<char> = normalized.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = index;
            let mut saw_digit = false;
            while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '.') {
                if chars[index].is_ascii_digit() {
                    saw_digit = true;
                }
                index += 1;
            }
            if index < chars.len() && (chars[index] == 'e' || chars[index] == 'E') {
                let exp_start = index;
                index += 1;
                if index < chars.len() && (chars[index] == '+' || chars[index] == '-') {
                    index += 1;
                }
                let digits_start = index;
                while index < chars.len() && chars[index].is_ascii_digit() {
                    index += 1;
                }
                if index == digits_start {
                    index = exp_start;
                }
            }
            let text: String = chars[start..index].iter().collect();
            if !saw_digit {
                return Err("数字格式不正确".to_string());
            }
            let number = text
                .parse::<f64>()
                .map_err(|_| "数字格式不正确".to_string())?;
            if !number.is_finite() {
                return Err("数值超出范围".to_string());
            }
            tokens.push(Token::Number(number));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = index;
            index += 1;
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric() || chars[index] == '_')
            {
                index += 1;
            }
            let text: String = chars[start..index].iter().collect();
            tokens.push(Token::Ident(text.to_ascii_lowercase()));
            continue;
        }
        let token = match ch {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '^' => Token::Caret,
            '(' => Token::LParen,
            ')' => Token::RParen,
            '%' => Token::Percent,
            '=' | ':' => return Err("表达式里不应包含等号或冒号".to_string()),
            other => return Err(format!("不支持的字符：{other}")),
        };
        tokens.push(token);
        index += 1;
    }
    if tokens.is_empty() {
        return Err("表达式为空".to_string());
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn parse(mut self) -> Result<Expr, String> {
        let expr = self.expr(0)?;
        if self.pos < self.tokens.len() {
            return Err("表达式有多余内容".to_string());
        }
        Ok(expr)
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn expr(&mut self, depth: usize) -> Result<Expr, String> {
        check_depth(depth)?;
        let mut lhs = self.term(depth + 1)?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinaryOp::Add,
                Some(Token::Minus) => BinaryOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.term(depth + 1)?;
            lhs = Expr::Binary(Box::new(lhs), op, Box::new(rhs));
        }
        Ok(lhs)
    }

    fn term(&mut self, depth: usize) -> Result<Expr, String> {
        check_depth(depth)?;
        let mut lhs = self.unary(depth + 1)?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => Some(BinaryOp::Mul),
                Some(Token::Slash) => Some(BinaryOp::Div),
                Some(Token::Number(_)) | Some(Token::Ident(_)) | Some(Token::LParen) => {
                    Some(BinaryOp::Mul)
                }
                _ => None,
            };
            let Some(op) = op else { break };
            if !matches!(
                self.peek(),
                Some(Token::Number(_)) | Some(Token::Ident(_)) | Some(Token::LParen)
            ) {
                self.pos += 1;
            }
            let rhs = self.unary(depth + 1)?;
            lhs = Expr::Binary(Box::new(lhs), op, Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self, depth: usize) -> Result<Expr, String> {
        check_depth(depth)?;
        match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                self.unary(depth + 1)
            }
            Some(Token::Minus) => {
                self.pos += 1;
                let inner = self.unary(depth + 1)?;
                Ok(Expr::Neg(Box::new(inner)))
            }
            _ => self.power(depth + 1),
        }
    }

    fn power(&mut self, depth: usize) -> Result<Expr, String> {
        check_depth(depth)?;
        let base = self.postfix(depth + 1)?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let exponent = self.unary(depth + 1)?;
            return Ok(Expr::Binary(
                Box::new(base),
                BinaryOp::Pow,
                Box::new(exponent),
            ));
        }
        Ok(base)
    }

    fn postfix(&mut self, depth: usize) -> Result<Expr, String> {
        let mut expr = self.primary(depth + 1)?;
        while matches!(self.peek(), Some(Token::Percent)) {
            self.pos += 1;
            expr = Expr::Binary(Box::new(expr), BinaryOp::Div, Box::new(Expr::Number(100.0)));
        }
        Ok(expr)
    }

    fn primary(&mut self, depth: usize) -> Result<Expr, String> {
        check_depth(depth)?;
        let Some(token) = self.peek().cloned() else {
            return Err("表达式不完整".to_string());
        };
        self.pos += 1;
        match token {
            Token::Number(value) => Ok(Expr::Number(value)),
            Token::Ident(name) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.pos += 1;
                    let arg = self.expr(depth + 1)?;
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        return Err("函数缺少右括号".to_string());
                    }
                    self.pos += 1;
                    if name == "sqrt" || name == "abs" {
                        Ok(Expr::Call(name, Box::new(arg)))
                    } else {
                        Err(format!("不支持的函数：{name}"))
                    }
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Token::LParen => {
                let inner = self.expr(depth + 1)?;
                if !matches!(self.peek(), Some(Token::RParen)) {
                    return Err("缺少右括号".to_string());
                }
                self.pos += 1;
                Ok(inner)
            }
            _ => Err("表达式项不合法".to_string()),
        }
    }
}

fn check_depth(depth: usize) -> Result<(), String> {
    if depth > MAX_PARSE_DEPTH {
        Err("表达式嵌套过深".to_string())
    } else {
        Ok(())
    }
}

fn parse_expression(text: &str) -> Result<Expr, String> {
    let tokens = tokenize(text)?;
    Parser { tokens, pos: 0 }.parse()
}

fn eval_expr(expr: &Expr, vars: &[(&str, f64)]) -> Result<f64, String> {
    let value = match expr {
        Expr::Number(value) => *value,
        Expr::Var(name) => {
            if name == "pi" {
                std::f64::consts::PI
            } else if name == "e" {
                std::f64::consts::E
            } else if let Some((_, value)) = vars.iter().find(|(key, _)| *key == name) {
                *value
            } else {
                return Err(format!("未知变量：{name}"));
            }
        }
        Expr::Neg(inner) => -eval_expr(inner, vars)?,
        Expr::Binary(lhs, op, rhs) => {
            let left = eval_expr(lhs, vars)?;
            let right = eval_expr(rhs, vars)?;
            match op {
                BinaryOp::Add => left + right,
                BinaryOp::Sub => left - right,
                BinaryOp::Mul => left * right,
                BinaryOp::Div => {
                    if right == 0.0 {
                        return Err("除数不能为 0".to_string());
                    }
                    left / right
                }
                BinaryOp::Pow => {
                    let result = left.powf(right);
                    if !result.is_finite() && left.is_finite() && right.is_finite() {
                        return Err("幂运算结果不是实数或超出范围".to_string());
                    }
                    result
                }
            }
        }
        Expr::Call(name, arg) => {
            let value = eval_expr(arg, vars)?;
            match name.as_str() {
                "sqrt" => {
                    if value < 0.0 {
                        return Err("负数不能开平方".to_string());
                    }
                    value.sqrt()
                }
                "abs" => value.abs(),
                _ => return Err(format!("不支持的函数：{name}")),
            }
        }
    };
    if !value.is_finite() {
        return Err("结果超出可计算范围".to_string());
    }
    Ok(value)
}

fn eval_calculator(expression: &str) -> Result<f64, String> {
    if expression.chars().count() > MAX_EXPRESSION_CHARS {
        return Err("表达式过长".to_string());
    }
    let expr = parse_expression(expression)?;
    let mut vars = BTreeSet::new();
    collect_vars(&expr, &mut vars);
    if !vars.is_empty() {
        let name = vars.iter().next().cloned().unwrap_or_default();
        return Err(format!("不支持的变量：{name}"));
    }
    eval_expr(&expr, &[])
}

fn collect_vars(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Number(_) => {}
        Expr::Var(name) => {
            if name != "pi" && name != "e" {
                out.insert(name.clone());
            }
        }
        Expr::Neg(inner) => collect_vars(inner, out),
        Expr::Binary(lhs, _, rhs) => {
            collect_vars(lhs, out);
            collect_vars(rhs, out);
        }
        Expr::Call(_, arg) => collect_vars(arg, out),
    }
}

// ---------------------------------------------------------------------------
// 单位换算
// ---------------------------------------------------------------------------

type UnitTable = &'static [(&'static [&'static str], f64)];

const LENGTH_UNITS: UnitTable = &[
    (&["nm", "纳米"], 1e-9),
    (&["um", "μm", "µm", "微米"], 1e-6),
    (&["mm", "毫米"], 1e-3),
    (&["cm", "厘米"], 1e-2),
    (&["dm", "分米"], 0.1),
    (&["m", "meter", "meters", "metre", "metres", "米"], 1.0),
    (
        &[
            "km",
            "kilometer",
            "kilometers",
            "kilometre",
            "kilometres",
            "千米",
            "公里",
        ],
        1000.0,
    ),
    (&["in", "inch", "inches", "英寸"], 0.0254),
    (&["ft", "foot", "feet", "英尺"], 0.3048),
    (&["yd", "yard", "yards", "码"], 0.9144),
    (&["mi", "mile", "miles", "英里"], 1609.344),
    (&["nmi", "海里"], 1852.0),
    (&["li", "里"], 500.0),
];

const AREA_UNITS: UnitTable = &[
    (&["mm2", "平方毫米"], 1e-6),
    (&["cm2", "平方厘米"], 1e-4),
    (&["m2", "sqm", "平方米"], 1.0),
    (&["km2", "sqkm", "平方公里"], 1e6),
    (&["ha", "hectare", "hectares", "公顷"], 10_000.0),
    (&["acre", "acres", "英亩"], 4046.8564224),
    (&["mu", "亩"], 666.666_666_666_666_7),
    (&["in2", "sqin", "平方英寸"], 0.000_645_16),
    (&["ft2", "sqft", "平方英尺"], 0.092_903_04),
    (&["yd2", "sqyd", "平方码"], 0.836_127_36),
];

const VOLUME_UNITS: UnitTable = &[
    (&["ml", "milliliter", "millilitre", "毫升"], 1e-3),
    (&["l", "liter", "litre", "liters", "litres", "升"], 1.0),
    (&["m3", "立方米"], 1000.0),
    (&["cm3", "立方厘米"], 1e-3),
    (
        &["gal", "gallon", "gallons", "usgal", "加仑"],
        3.785_411_784,
    ),
    (&["qt", "quart", "quarts"], 0.946_352_946),
    (&["pt", "pint", "pints"], 0.473_176_473),
    (&["cup", "cups"], 0.236_588_236_5),
    (&["floz", "flounce", "液量盎司"], 0.029_573_529_562_5),
    (&["tbsp", "tablespoon"], 0.014_786_764_781_25),
    (&["tsp", "teaspoon"], 0.004_928_921_593_75),
];

const MASS_UNITS: UnitTable = &[
    (&["ug", "μg", "µg", "微克"], 1e-9),
    (&["mg", "毫克"], 1e-6),
    (&["g", "gram", "grams", "克"], 1e-3),
    (&["kg", "kilogram", "kilograms", "千克", "公斤"], 1.0),
    (&["t", "tonne", "tonnes", "metricton", "吨"], 1000.0),
    (&["lb", "lbs", "pound", "pounds", "磅"], 0.453_592_37),
    (&["oz", "ounce", "ounces", "盎司"], 0.028_349_523_125),
    (&["st", "stone"], 6.350_293_18),
    (&["jin", "斤"], 0.5),
    (&["liang", "两"], 0.05),
];

const SPEED_UNITS: UnitTable = &[
    (&["m/s", "mps", "米每秒"], 1.0),
    (
        &["km/h", "kmh", "kph", "公里每小时", "千米每小时"],
        1.0 / 3.6,
    ),
    (&["mph", "milesperhour"], 0.447_04),
    (&["knot", "knots", "kn", "节"], 0.514_444_444_444_444_4),
    (&["ft/s", "fps"], 0.3048),
    (&["km/s", "kms"], 1000.0),
];

const TIME_UNITS: UnitTable = &[
    (&["ns", "纳秒"], 1e-9),
    (&["us", "µs", "μs", "微秒"], 1e-6),
    (&["ms", "毫秒"], 1e-3),
    (&["s", "sec", "second", "seconds", "秒"], 1.0),
    (&["min", "minute", "minutes", "分钟"], 60.0),
    (&["h", "hr", "hour", "hours", "小时"], 3600.0),
    (&["d", "day", "days", "天", "日"], 86_400.0),
    (&["week", "weeks", "wk", "周", "星期"], 604_800.0),
    (&["year", "years", "yr", "年"], 31_557_600.0),
];

const DATA_UNITS: UnitTable = &[
    (&["bit", "bits", "位"], 0.125),
    (&["kbit", "kilobit", "kilobits", "千位"], 125.0),
    (&["mbit", "megabit", "megabits", "兆位"], 125_000.0),
    (&["gbit", "gigabit", "gigabits", "吉位"], 125_000_000.0),
    (&["b", "byte", "bytes", "字节"], 1.0),
    (&["kb", "kilobyte", "kilobytes", "千字节"], 1_000.0),
    (&["mb", "megabyte", "megabytes", "兆字节"], 1_000_000.0),
    (&["gb", "gigabyte", "gigabytes", "吉字节"], 1_000_000_000.0),
    (
        &["tb", "terabyte", "terabytes", "太字节"],
        1_000_000_000_000.0,
    ),
    (&["kib", "kibibyte", "kibibytes"], 1024.0),
    (&["mib", "mebibyte", "mebibytes"], 1_048_576.0),
    (&["gib", "gibibyte", "gibibytes"], 1_073_741_824.0),
    (&["tib", "tebibyte", "tebibytes"], 1_099_511_627_776.0),
];

const PRESSURE_UNITS: UnitTable = &[
    (&["pa", "pascal", "pascals", "帕"], 1.0),
    (&["kpa", "kilopascal", "kilopascals", "千帕"], 1_000.0),
    (&["mpa", "megapascal", "megapascals", "兆帕"], 1_000_000.0),
    (&["bar", "巴"], 100_000.0),
    (&["mbar", "毫巴"], 100.0),
    (&["atm", "标准大气压"], 101_325.0),
    (&["mmhg", "毫米汞柱"], 133.322_387_415),
    (&["torr", "托"], 101_325.0 / 760.0),
    (&["psi", "磅每平方英寸"], 6_894.757_293_168),
];

const ENERGY_UNITS: UnitTable = &[
    (&["j", "joule", "joules", "焦", "焦耳"], 1.0),
    (&["kj", "kilojoule", "kilojoules", "千焦"], 1_000.0),
    (&["mj", "megajoule", "megajoules", "兆焦"], 1_000_000.0),
    (&["cal", "calorie", "calories", "卡"], 4.184),
    (
        &["kcal", "kilocalorie", "kilocalories", "千卡", "大卡"],
        4_184.0,
    ),
    (&["wh", "watthour", "瓦时"], 3_600.0),
    (&["kwh", "kilowatthour", "千瓦时", "度"], 3_600_000.0),
    (&["mwh", "megawatthour", "兆瓦时"], 3_600_000_000.0),
    (&["ev", "electronvolt", "电子伏"], 1.602_176_634e-19),
    (&["btu"], 1_055.055_852_62),
    (&["ftlb", "footpound"], 1.355_817_948_331_4),
];

const CATEGORIES: &[(&str, UnitTable)] = &[
    ("length", LENGTH_UNITS),
    ("area", AREA_UNITS),
    ("volume", VOLUME_UNITS),
    ("mass", MASS_UNITS),
    ("speed", SPEED_UNITS),
    ("time", TIME_UNITS),
    ("data", DATA_UNITS),
    ("pressure", PRESSURE_UNITS),
    ("energy", ENERGY_UNITS),
];

fn normalize_unit(name: &str) -> String {
    let lowered = name.trim().to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    for ch in lowered.chars() {
        match ch {
            ' ' | '\u{00a0}' | '_' | '-' => {}
            '²' => out.push('2'),
            '³' => out.push('3'),
            'μ' | 'µ' => out.push('u'),
            _ => out.push(ch),
        }
    }
    out
}

fn category_label(key: &str) -> &'static str {
    match key {
        "length" => "长度",
        "area" => "面积",
        "volume" => "体积",
        "mass" => "质量",
        "speed" => "速度",
        "time" => "时间",
        "data" => "数据",
        "pressure" => "压力",
        "energy" => "能量",
        "temperature" => "温度",
        _ => "未知类别",
    }
}

fn find_unit(key: &str) -> Option<(&'static str, f64)> {
    for (category, units) in CATEGORIES {
        for (aliases, factor) in *units {
            if aliases.contains(&key) {
                return Some((*category, *factor));
            }
        }
    }
    None
}

fn temperature_kind(key: &str) -> Option<&'static str> {
    match key {
        "c" | "°c" | "℃" | "celsius" | "摄氏度" => Some("c"),
        "f" | "°f" | "℉" | "fahrenheit" | "华氏度" => Some("f"),
        "k" | "kelvin" | "开尔文" | "开氏度" => Some("k"),
        "r" | "°r" | "rankine" | "兰氏度" => Some("r"),
        _ => None,
    }
}

fn convert_units(value: f64, from: &str, to: &str) -> Result<f64, String> {
    if !value.is_finite() {
        return Err("数值必须是有限数".to_string());
    }
    let from_key = normalize_unit(from);
    let to_key = normalize_unit(to);
    if from_key.is_empty() || to_key.is_empty() {
        return Err("单位不能为空".to_string());
    }
    let from_temp = temperature_kind(&from_key);
    let to_temp = temperature_kind(&to_key);
    if from_temp.is_some() || to_temp.is_some() {
        let (Some(from_temp), Some(to_temp)) = (from_temp, to_temp) else {
            return Err(format!("温度单位不能与「{from}」或「{to}」直接换算"));
        };
        let celsius = match from_temp {
            "c" => value,
            "f" => (value - 32.0) * 5.0 / 9.0,
            "k" => value - 273.15,
            "r" => (value - 491.67) * 5.0 / 9.0,
            _ => return Err("未知温度单位".to_string()),
        };
        if !celsius.is_finite() || celsius < -273.15 - 1e-9 {
            return Err("温度低于绝对零度".to_string());
        }
        let result = match to_temp {
            "c" => celsius,
            "f" => celsius * 9.0 / 5.0 + 32.0,
            "k" => celsius + 273.15,
            "r" => (celsius + 273.15) * 9.0 / 5.0,
            _ => return Err("未知温度单位".to_string()),
        };
        if !result.is_finite() {
            return Err("换算结果超出范围".to_string());
        }
        return Ok(result);
    }
    let (from_category, from_factor) =
        find_unit(&from_key).ok_or_else(|| format!("未知单位：{from}"))?;
    let (to_category, to_factor) = find_unit(&to_key).ok_or_else(|| format!("未知单位：{to}"))?;
    if from_category != to_category {
        return Err(format!(
            "不能把{}（{from}）换算为{}（{to}）",
            category_label(from_category),
            category_label(to_category)
        ));
    }
    let result = value * from_factor / to_factor;
    if !result.is_finite() {
        return Err("换算结果超出范围".to_string());
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// 方程求解
// ---------------------------------------------------------------------------

fn parse_equation(text: &str) -> Result<(Expr, Expr), String> {
    let normalized = normalize_expression(text).replace(':', "/");
    let parts: Vec<&str> = normalized.split('=').collect();
    if parts.len() != 2 {
        return Err("每个方程需要且只能有一个等号".to_string());
    }
    let lhs_text = parts[0].trim();
    let rhs_text = parts[1].trim();
    if lhs_text.is_empty() || rhs_text.is_empty() {
        return Err("等号两侧不能为空".to_string());
    }
    let lhs = parse_expression(lhs_text)?;
    let rhs = parse_expression(rhs_text)?;
    Ok((lhs, rhs))
}

fn solve_equations(equations: &[String]) -> Result<String, String> {
    if equations.is_empty() || equations.len() > MAX_EQUATIONS {
        return Err("一次只能解 1–2 个方程".to_string());
    }
    let mut parsed = Vec::with_capacity(equations.len());
    for equation in equations {
        if equation.chars().count() > MAX_EQUATION_CHARS {
            return Err("方程过长".to_string());
        }
        let (lhs, rhs) = parse_equation(equation)?;
        let diff = Expr::Binary(Box::new(lhs), BinaryOp::Sub, Box::new(rhs));
        parsed.push(diff);
    }
    if parsed.len() == 1 {
        return solve_single(&parsed[0]);
    }
    solve_system(&parsed[0], &parsed[1])
}

fn solve_single(diff: &Expr) -> Result<String, String> {
    let mut vars = BTreeSet::new();
    collect_vars(diff, &mut vars);
    if vars.is_empty() {
        let value = eval_expr(diff, &[])?;
        return if value.abs() <= 1e-10 {
            Ok("恒等式：任意实数都是解".to_string())
        } else {
            Ok("无解".to_string())
        };
    }
    if vars.len() > 1 {
        return Err("一个方程包含多个未知数；二元方程请给出两个方程组成的方程组".to_string());
    }
    let var = vars.iter().next().cloned().unwrap_or_default();
    let polynomial = to_poly(diff, &var);
    match polynomial {
        Ok(poly) => solve_polynomial(&var, &poly),
        Err(_) => Ok(solve_numeric(diff, &var)),
    }
}

fn trim_poly(mut poly: Vec<f64>) -> Vec<f64> {
    while poly.len() > 1 && poly.last().is_some_and(|value| value.abs() <= 1e-14) {
        poly.pop();
    }
    poly
}

fn to_poly(expr: &Expr, var: &str) -> Result<Vec<f64>, String> {
    let poly = match expr {
        Expr::Number(value) => vec![*value],
        Expr::Var(name) if name == var => vec![0.0, 1.0],
        Expr::Var(name) if name == "pi" => vec![std::f64::consts::PI],
        Expr::Var(name) if name == "e" => vec![std::f64::consts::E],
        Expr::Var(name) => return Err(format!("含其他变量：{name}")),
        Expr::Neg(inner) => to_poly(inner, var)?
            .into_iter()
            .map(|value| -value)
            .collect(),
        Expr::Binary(lhs, BinaryOp::Add, rhs) => {
            let left = to_poly(lhs, var)?;
            let right = to_poly(rhs, var)?;
            let mut out = vec![0.0; left.len().max(right.len())];
            for (index, value) in left.iter().enumerate() {
                out[index] += *value;
            }
            for (index, value) in right.iter().enumerate() {
                out[index] += *value;
            }
            out
        }
        Expr::Binary(lhs, BinaryOp::Sub, rhs) => {
            let left = to_poly(lhs, var)?;
            let right = to_poly(rhs, var)?;
            let mut out = vec![0.0; left.len().max(right.len())];
            for (index, value) in left.iter().enumerate() {
                out[index] += *value;
            }
            for (index, value) in right.iter().enumerate() {
                out[index] -= *value;
            }
            out
        }
        Expr::Binary(lhs, BinaryOp::Mul, rhs) => {
            let left = to_poly(lhs, var)?;
            let right = to_poly(rhs, var)?;
            multiply_poly(&left, &right)?
        }
        Expr::Binary(lhs, BinaryOp::Div, rhs) => {
            let left = to_poly(lhs, var)?;
            let right = to_poly(rhs, var)?;
            if right.len() != 1 || right[0] == 0.0 {
                return Err("分母含变量或为 0".to_string());
            }
            left.into_iter().map(|value| value / right[0]).collect()
        }
        Expr::Binary(lhs, BinaryOp::Pow, rhs) => {
            let base = to_poly(lhs, var)?;
            let exponent = eval_expr(rhs, &[])?;
            if exponent.fract().abs() > 1e-9 || exponent < 0.0 || exponent > 8.0 {
                return Err("幂指数不是 0–8 的整数".to_string());
            }
            let mut out = vec![1.0];
            for _ in 0..(exponent.round() as usize) {
                out = multiply_poly(&out, &base)?;
            }
            out
        }
        Expr::Call(_, _) => return Err("含非多项式函数".to_string()),
    };
    let poly = trim_poly(poly);
    if poly.len() > 3 {
        return Err("方程次数超过二次".to_string());
    }
    if poly.iter().any(|value| !value.is_finite()) {
        return Err("系数超出范围".to_string());
    }
    Ok(poly)
}

fn multiply_poly(left: &[f64], right: &[f64]) -> Result<Vec<f64>, String> {
    if left.len() + right.len() - 1 > 3 {
        return Err("方程次数超过二次".to_string());
    }
    let mut out = vec![0.0; left.len() + right.len() - 1];
    for (i, a) in left.iter().enumerate() {
        for (j, b) in right.iter().enumerate() {
            out[i + j] += a * b;
        }
    }
    Ok(trim_poly(out))
}

fn solve_polynomial(var: &str, poly: &[f64]) -> Result<String, String> {
    let c = poly.first().copied().unwrap_or(0.0);
    let b = poly.get(1).copied().unwrap_or(0.0);
    let a = poly.get(2).copied().unwrap_or(0.0);
    let scale = a.abs().max(b.abs()).max(c.abs());
    let zero_tolerance = 1e-12 * scale;
    if a.abs() <= zero_tolerance {
        if b.abs() <= zero_tolerance {
            return Ok(if c.abs() <= zero_tolerance * 10.0 {
                "恒等式：任意实数都是解".to_string()
            } else {
                "无解".to_string()
            });
        }
        let root = -c / b;
        if !root.is_finite() {
            return Err("解超出范围".to_string());
        }
        return Ok(format!("{var} = {}", format_number(root)));
    }
    let discriminant = b * b - 4.0 * a * c;
    let disc_scale = (b * b + (4.0 * a * c).abs()).max(f64::MIN_POSITIVE);
    let disc_tolerance = 1e-12 * disc_scale;
    if discriminant.abs() <= disc_tolerance {
        let root = -b / (2.0 * a);
        if !root.is_finite() {
            return Err("解超出范围".to_string());
        }
        return Ok(format!("{var} = {}（重根）", format_number(root)));
    }
    if discriminant > 0.0 {
        let sqrt_disc = discriminant.sqrt();
        let mut roots = [(-b - sqrt_disc) / (2.0 * a), (-b + sqrt_disc) / (2.0 * a)];
        if !roots.iter().all(|value| value.is_finite()) {
            return Err("解超出范围".to_string());
        }
        roots.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
        return Ok(format!(
            "{var} = {} 或 {var} = {}",
            format_number(roots[0]),
            format_number(roots[1])
        ));
    }
    let real = -b / (2.0 * a);
    let imaginary = (-discriminant).sqrt() / (2.0 * a).abs();
    if !real.is_finite() || !imaginary.is_finite() {
        return Err("解超出范围".to_string());
    }
    let real = if real.abs() <= 1e-12 * scale {
        0.0
    } else {
        real
    };
    let sign = if imaginary >= 0.0 { '+' } else { '-' };
    let imaginary = imaginary.abs();
    Ok(format!(
        "无实数根；复数根：{var} = {} {sign} {}i 或 {var} = {} - {}i",
        format_number(real),
        format_number(imaginary),
        format_number(real),
        format_number(imaginary)
    ))
}

fn eval_at(expr: &Expr, var: &str, x: f64) -> Result<f64, String> {
    eval_expr(expr, &[(var, x)])
}

fn solve_numeric(diff: &Expr, var: &str) -> String {
    let mut samples: Vec<(f64, Option<f64>)> = Vec::new();
    let mut x = ROOT_MIN;
    loop {
        samples.push((x, eval_at(diff, var, x).ok()));
        if x >= ROOT_MAX {
            break;
        }
        let step = if (-1000.0..1000.0).contains(&x) {
            ROOT_STEP_INNER
        } else {
            ROOT_STEP_OUTER
        };
        x = (x + step).min(ROOT_MAX);
    }
    let mut roots: Vec<f64> = Vec::new();
    for pair in samples.windows(2) {
        let (left, left_value) = pair[0];
        let (right, right_value) = pair[1];
        let (Some(left_value), Some(right_value)) = (left_value, right_value) else {
            continue;
        };
        let pair_scale = left_value
            .abs()
            .max(right_value.abs())
            .max(f64::MIN_POSITIVE);
        let pair_tolerance = 1e-12 * pair_scale;
        if left_value.abs() <= pair_tolerance {
            push_numeric_root(&mut roots, left);
        }
        if right_value.abs() <= pair_tolerance {
            push_numeric_root(&mut roots, right);
        }
        if left_value * right_value < 0.0 {
            if let Some(root) = bisect(diff, var, left, right, left_value) {
                push_numeric_root(&mut roots, root);
            }
        }
        let middle = (left + right) / 2.0;
        if let Ok(middle_value) = eval_at(diff, var, middle) {
            let mid_scale = pair_scale.max(middle_value.abs()).max(f64::MIN_POSITIVE);
            if middle_value.abs() <= 1e-12 * mid_scale {
                push_numeric_root(&mut roots, middle);
            }
            if left_value * middle_value < 0.0 {
                if let Some(root) = bisect(diff, var, left, middle, left_value) {
                    push_numeric_root(&mut roots, root);
                }
            }
            if middle_value * right_value < 0.0 {
                if let Some(root) = bisect(diff, var, middle, right, middle_value) {
                    push_numeric_root(&mut roots, root);
                }
            }
        }
    }
    // 对不变号的切触根（如 (|x|-1)^2=0）在一个采样点两侧做局部 |f| 极小化；
    // 这是数值求根，结果仍受搜索范围与采样步长限制。
    if samples.len() >= 3 {
        for index in 1..samples.len() - 1 {
            let (left, left_value) = samples[index - 1];
            let (_, middle_value) = samples[index];
            let (right, right_value) = samples[index + 1];
            let (Some(left_value), Some(middle_value), Some(right_value)) =
                (left_value, middle_value, right_value)
            else {
                continue;
            };
            let middle_magnitude = middle_value.abs();
            if middle_magnitude > 1e-12
                && middle_magnitude < left_value.abs()
                && middle_magnitude < right_value.abs()
            {
                if let Some((root, residual)) = minimize_abs(diff, var, left, right) {
                    if residual <= 1e-7 * (1.0 + root.abs()) {
                        push_numeric_root(&mut roots, root);
                    }
                }
            }
        }
    }
    if roots.is_empty() {
        return format!(
            "在范围 [{}, {}] 内未找到实数根（数值求解；可能没有实根或根不在该范围内）",
            format_number(ROOT_MIN),
            format_number(ROOT_MAX)
        );
    }
    let rendered = roots
        .iter()
        .take(MAX_NUMERIC_ROOTS)
        .map(|root| format!("{var} ≈ {}", format_number(*root)))
        .collect::<Vec<_>>()
        .join(" 或 ");
    format!(
        "{rendered}（数值实数根，搜索范围 [{}, {}]）",
        format_number(ROOT_MIN),
        format_number(ROOT_MAX)
    )
}

/// 黄金分割法在 [left, right] 上找 |f(x)| 的局部极小；仅用于数值回退的切触根补充。
fn minimize_abs(diff: &Expr, var: &str, left: f64, right: f64) -> Option<(f64, f64)> {
    let phi = (5.0_f64.sqrt() - 1.0) / 2.0;
    let mut a = left;
    let mut b = right;
    let mut c = b - phi * (b - a);
    let mut d = a + phi * (b - a);
    let mut fc = eval_at(diff, var, c).ok()?.abs();
    let mut fd = eval_at(diff, var, d).ok()?.abs();
    for _ in 0..80 {
        if (b - a).abs() <= 1e-12 * (1.0 + a.abs().max(b.abs())) {
            break;
        }
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - phi * (b - a);
            fc = eval_at(diff, var, c).ok()?.abs();
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + phi * (b - a);
            fd = eval_at(diff, var, d).ok()?.abs();
        }
    }
    let root = (a + b) / 2.0;
    let residual = eval_at(diff, var, root).ok()?.abs();
    Some((root, residual))
}

fn push_numeric_root(roots: &mut Vec<f64>, root: f64) {
    if !root.is_finite() {
        return;
    }
    let duplicate = roots
        .iter()
        .any(|existing| (existing - root).abs() <= 1e-6 * (1.0 + root.abs()));
    if !duplicate && roots.len() < MAX_NUMERIC_ROOTS {
        roots.push(root);
    }
}

fn bisect(diff: &Expr, var: &str, left: f64, right: f64, left_value: f64) -> Option<f64> {
    let mut a = left;
    let mut b = right;
    let mut fa = left_value;
    for _ in 0..90 {
        let mid = (a + b) / 2.0;
        if mid == a || mid == b {
            break;
        }
        let fm = eval_at(diff, var, mid).ok()?;
        if fm == 0.0 {
            a = mid;
            b = mid;
            break;
        }
        if fa * fm < 0.0 {
            b = mid;
        } else {
            a = mid;
            fa = fm;
        }
    }
    let root = (a + b) / 2.0;
    let residual = eval_at(diff, var, root).ok()?;
    if residual.abs() <= 1e-6 * (1.0 + root.abs()) {
        Some(root)
    } else {
        None
    }
}

fn solve_system(first: &Expr, second: &Expr) -> Result<String, String> {
    let mut vars = BTreeSet::new();
    collect_vars(first, &mut vars);
    collect_vars(second, &mut vars);
    let names: Vec<String> = vars.into_iter().collect();
    if names.len() != 2 {
        return Err(format!(
            "二元一次方程组需要恰好 2 个未知数（当前为 {} 个）；请检查方程或改为单个方程",
            names.len()
        ));
    }
    let x_name = names[0].as_str();
    let y_name = names[1].as_str();
    let (a1, b1, c1) = linearize(first, x_name, y_name)
        .map_err(|err| format!("目前只支持二元一次方程组：{err}"))?;
    let (a2, b2, c2) = linearize(second, x_name, y_name)
        .map_err(|err| format!("目前只支持二元一次方程组：{err}"))?;
    let rhs1 = -c1;
    let rhs2 = -c2;
    let det = a1 * b2 - a2 * b1;
    let det_scale = (a1 * b2).abs() + (a2 * b1).abs();
    let det_tolerance = 1e-10 * det_scale;
    if det.abs() <= det_tolerance {
        let coeff_scale = a1.abs().max(b1.abs()).max(a2.abs()).max(b2.abs());
        let zero = 1e-12 * coeff_scale;
        let row1_zero = a1.abs() <= zero && b1.abs() <= zero;
        let row2_zero = a2.abs() <= zero && b2.abs() <= zero;
        if (row1_zero && rhs1 != 0.0) || (row2_zero && rhs2 != 0.0) {
            return Ok("无解（方程组不相容）".to_string());
        }
        if row1_zero && row2_zero {
            return Ok("有无穷多组解（两个方程都是恒等式）".to_string());
        }
        let cross1 = a1 * rhs2 - a2 * rhs1;
        let cross2 = b1 * rhs2 - b2 * rhs1;
        let scale1 = (a1.abs() * rhs2.abs() + a2.abs() * rhs1.abs()).max(f64::MIN_POSITIVE);
        let scale2 = (b1.abs() * rhs2.abs() + b2.abs() * rhs1.abs()).max(f64::MIN_POSITIVE);
        let consistent = cross1.abs() <= 1e-9 * scale1 && cross2.abs() <= 1e-9 * scale2;
        return Ok(if consistent {
            "有无穷多组解（两个方程相关）".to_string()
        } else {
            "无解（方程组不相容）".to_string()
        });
    }
    let x = (rhs1 * b2 - rhs2 * b1) / det;
    let y = (a1 * rhs2 - a2 * rhs1) / det;
    if !x.is_finite() || !y.is_finite() {
        return Err("解超出范围".to_string());
    }
    Ok(format!(
        "{x_name} = {}，{y_name} = {}",
        format_number(x),
        format_number(y)
    ))
}

/// 把表达式严格化为 ax + by + c；任何未知数乘积、变量高次幂、变量分母或非线性函数直接拒绝。
fn linearize(expr: &Expr, x_name: &str, y_name: &str) -> Result<(f64, f64, f64), String> {
    let has_var = |a: f64, b: f64| a != 0.0 || b != 0.0;
    let result = match expr {
        Expr::Number(value) => (0.0, 0.0, *value),
        Expr::Var(name) if name == x_name => (1.0, 0.0, 0.0),
        Expr::Var(name) if name == y_name => (0.0, 1.0, 0.0),
        Expr::Var(name) if name == "pi" => (0.0, 0.0, std::f64::consts::PI),
        Expr::Var(name) if name == "e" => (0.0, 0.0, std::f64::consts::E),
        Expr::Var(name) => return Err(format!("不支持的变量：{name}")),
        Expr::Neg(inner) => {
            let (a, b, c) = linearize(inner, x_name, y_name)?;
            (-a, -b, -c)
        }
        Expr::Binary(left, BinaryOp::Add, right) => {
            let (a1, b1, c1) = linearize(left, x_name, y_name)?;
            let (a2, b2, c2) = linearize(right, x_name, y_name)?;
            (a1 + a2, b1 + b2, c1 + c2)
        }
        Expr::Binary(left, BinaryOp::Sub, right) => {
            let (a1, b1, c1) = linearize(left, x_name, y_name)?;
            let (a2, b2, c2) = linearize(right, x_name, y_name)?;
            (a1 - a2, b1 - b2, c1 - c2)
        }
        Expr::Binary(left, BinaryOp::Mul, right) => {
            let (a1, b1, c1) = linearize(left, x_name, y_name)?;
            let (a2, b2, c2) = linearize(right, x_name, y_name)?;
            let left_has_var = has_var(a1, b1);
            let right_has_var = has_var(a2, b2);
            if left_has_var && right_has_var {
                return Err("含未知数乘积".to_string());
            }
            if left_has_var {
                (a1 * c2, b1 * c2, c1 * c2)
            } else if right_has_var {
                (a2 * c1, b2 * c1, c2 * c1)
            } else {
                (0.0, 0.0, c1 * c2)
            }
        }
        Expr::Binary(left, BinaryOp::Div, right) => {
            let (a1, b1, c1) = linearize(left, x_name, y_name)?;
            let (a2, b2, c2) = linearize(right, x_name, y_name)?;
            if has_var(a2, b2) {
                return Err("分母含未知数".to_string());
            }
            if c2 == 0.0 {
                return Err("除数不能为 0".to_string());
            }
            (a1 / c2, b1 / c2, c1 / c2)
        }
        Expr::Binary(left, BinaryOp::Pow, right) => {
            let exponent = eval_expr(right, &[])?;
            let (a, b, c) = linearize(left, x_name, y_name)?;
            if (exponent - 0.0).abs() <= 1e-9 {
                (0.0, 0.0, 1.0)
            } else if (exponent - 1.0).abs() <= 1e-9 {
                (a, b, c)
            } else if !has_var(a, b) {
                let value = c.powf(exponent);
                if !value.is_finite() {
                    return Err("幂运算结果不是实数或超出范围".to_string());
                }
                (0.0, 0.0, value)
            } else {
                return Err("含未知数的高次幂或非常数指数".to_string());
            }
        }
        Expr::Call(_, _) => {
            let value = eval_expr(expr, &[]).map_err(|_| "含未知数的非一次函数".to_string())?;
            (0.0, 0.0, value)
        }
    };
    if !result.0.is_finite() || !result.1.is_finite() || !result.2.is_finite() {
        return Err("系数超出范围".to_string());
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// 当前日期时间
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateParts {
    year: u16,
    month: u16,
    day: u16,
    weekday: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millisecond: u16,
}

fn weekday_name(weekday: u16) -> &'static str {
    match weekday {
        0 => "日",
        1 => "一",
        2 => "二",
        3 => "三",
        4 => "四",
        5 => "五",
        6 => "六",
        _ => "?",
    }
}

fn format_datetime(local: &DateParts, utc: &DateParts, unix_ms: u128) -> String {
    format!(
        "本地时间：{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}（星期{}）\nUTC 时间：{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}\nUnix 毫秒：{}",
        local.year,
        local.month,
        local.day,
        local.hour,
        local.minute,
        local.second,
        local.millisecond,
        weekday_name(local.weekday),
        utc.year,
        utc.month,
        utc.day,
        utc.hour,
        utc.minute,
        utc.second,
        utc.millisecond,
        unix_ms
    )
}

fn brief_datetime(local: &DateParts) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}（星期{}）",
        local.year,
        local.month,
        local.day,
        local.hour,
        local.minute,
        weekday_name(local.weekday)
    )
}

#[cfg(windows)]
fn local_parts() -> DateParts {
    let time = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    DateParts {
        year: time.wYear,
        month: time.wMonth,
        day: time.wDay,
        weekday: time.wDayOfWeek,
        hour: time.wHour,
        minute: time.wMinute,
        second: time.wSecond,
        millisecond: time.wMilliseconds,
    }
}

#[cfg(windows)]
fn utc_parts() -> DateParts {
    let time = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    DateParts {
        year: time.wYear,
        month: time.wMonth,
        day: time.wDay,
        weekday: time.wDayOfWeek,
        hour: time.wHour,
        minute: time.wMinute,
        second: time.wSecond,
        millisecond: time.wMilliseconds,
    }
}

#[cfg(windows)]
fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

/// 写入 system prompt 的简短本地时间提示。
pub(crate) fn local_now_brief() -> String {
    brief_datetime(&local_parts())
}

pub(crate) fn current_datetime_text() -> String {
    format_datetime(&local_parts(), &utc_parts(), unix_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: &str) -> LocalCall {
        parse_local_call(name, args).unwrap()
    }

    #[test]
    fn calculator_handles_precedence_functions_percent_and_errors() {
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"1+2*3"}"#)).unwrap(),
            "1+2*3 = 7"
        );
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"(1+2)*3"}"#)).unwrap(),
            "(1+2)*3 = 9"
        );
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"2^3^2"}"#)).unwrap(),
            "2^3^2 = 512"
        );
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"-2^2"}"#)).unwrap(),
            "-2^2 = -4"
        );
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"sqrt(16)+abs(-3)"}"#)).unwrap(),
            "sqrt(16)+abs(-3) = 7"
        );
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"15%*200"}"#)).unwrap(),
            "15%*200 = 30"
        );
        assert_eq!(
            execute(&call("calculate", r#"{"expression":"2(3+4)"}"#)).unwrap(),
            "2(3+4) = 14"
        );
        assert!(execute(&call("calculate", r#"{"expression":"1/0"}"#))
            .unwrap_err()
            .contains("除数"));
        assert!(execute(&call("calculate", r#"{"expression":"sqrt(-1)"}"#))
            .unwrap_err()
            .contains("负数"));
        assert!(execute(&call("calculate", r#"{"expression":"__import__('os')"}"#)).is_err());
        assert!(execute(&call("calculate", r#"{"expression":"(1+2"}"#)).is_err());
    }

    #[test]
    fn calculator_unknown_var_and_limit_are_rejected() {
        assert!(execute(&call("calculate", r#"{"expression":"x+1"}"#))
            .unwrap_err()
            .contains("变量"));
        let long = format!(r#"{{"expression":"{}"}}"#, "1+".repeat(200) + "1");
        assert!(parse_local_call("calculate", &long).is_err());
        assert!(parse_local_call("calculate", r#"{"expression":""}"#).is_err());
        assert!(parse_local_call("calculate", r#"{"expression":1}"#).is_err());
    }

    #[test]
    fn unit_conversions_cover_categories_and_temperature() {
        let cases = [
            ("1", "km", "m", 1000.0),
            ("2.5", "m", "cm", 250.0),
            ("1", "ha", "m2", 10_000.0),
            ("1", "L", "mL", 1000.0),
            ("1", "kg", "g", 1000.0),
            ("1", "km/h", "m/s", 0.2777777777777778),
            ("1", "h", "min", 60.0),
            ("1", "GB", "MB", 1000.0),
            ("1", "GiB", "MiB", 1024.0),
            ("1", "atm", "Pa", 101_325.0),
            ("1", "kWh", "J", 3_600_000.0),
        ];
        for (value, from, to, expected) in cases {
            let got = convert_units(value.parse().unwrap(), from, to).unwrap();
            assert!(
                (got - expected).abs() <= expected.abs().max(1.0) * 1e-12,
                "{value} {from} -> {to}: {got}"
            );
        }
        assert!((convert_units(0.0, "C", "F").unwrap() - 32.0).abs() < 1e-12);
        assert!((convert_units(-40.0, "°C", "°F").unwrap() + 40.0).abs() < 1e-12);
        assert!((convert_units(212.0, "F", "C").unwrap() - 100.0).abs() < 1e-12);
        assert!((convert_units(0.0, "C", "K").unwrap() - 273.15).abs() < 1e-12);
        assert!((convert_units(273.15, "K", "C").unwrap()).abs() < 1e-12);
        assert!(convert_units(-300.0, "C", "K").is_err());
        assert!(convert_units(1.0, "km", "kg")
            .unwrap_err()
            .contains("不能把"));
        assert!(convert_units(1.0, "km", "furlong")
            .unwrap_err()
            .contains("未知单位"));
        assert!(convert_units(1.0, "C", "m").unwrap_err().contains("温度"));
    }

    #[test]
    fn solve_linear_quadratic_and_special_cases() {
        let solve = |equations: &[&str]| {
            solve_equations(&equations.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
        };
        assert_eq!(solve(&["2x+3=7"]), "x = 2");
        assert_eq!(solve(&["0x=1"]), "无解");
        assert_eq!(solve(&["0x=0"]), "恒等式：任意实数都是解");
        assert_eq!(solve(&["x^2-5x+6=0"]), "x = 2 或 x = 3");
        assert_eq!(solve(&["x^2-4x+4=0"]), "x = 2（重根）");
        let complex = solve(&["x^2+1=0"]);
        assert!(complex.contains("无实数根"));
        assert!(complex.contains("复数根"));
        assert!(complex.contains('i'));
        assert_eq!(solve(&["x/2=3"]), "x = 6");
    }

    #[test]
    fn solve_systems_proportions_and_radicals() {
        assert_eq!(
            solve_equations(&["2x+3y=8".to_string(), "x-y=1".to_string()]).unwrap(),
            "x = 2.2，y = 1.2"
        );
        assert_eq!(
            solve_equations(&["x+y=2".to_string(), "2x+2y=4".to_string()]).unwrap(),
            "有无穷多组解（两个方程相关）"
        );
        assert_eq!(
            solve_equations(&["x+y=2".to_string(), "2x+2y=5".to_string()]).unwrap(),
            "无解（方程组不相容）"
        );
        assert_eq!(
            solve_equations(&["x:3=4:5".to_string()]).unwrap(),
            "x = 2.4"
        );
        let radical = solve_equations(&["sqrt(x+2)=3".to_string()]).unwrap();
        assert!(radical.contains("x ≈ 7"), "{radical}");
        let abs_solution = solve_equations(&["abs(x)=2".to_string()]).unwrap();
        assert!(
            abs_solution.contains("2") && abs_solution.contains("-2"),
            "{abs_solution}"
        );
        let ratio = solve_equations(&["3/x=4/5".to_string()]).unwrap();
        assert!(ratio.contains("x ≈ 3.75"), "{ratio}");
    }

    #[test]
    fn solve_rejects_multiple_variables_and_bad_equations() {
        assert!(solve_equations(&["x+y=3".to_string()])
            .unwrap_err()
            .contains("多个未知数"));
        assert!(
            solve_equations(&["x+y=3".to_string(), "x-y=1".to_string(), "x=2".to_string()])
                .is_err()
        );
        assert!(solve_equations(&["x=1=2".to_string()])
            .unwrap_err()
            .contains("一个等号"));
        assert!(solve_equations(&["x^3=1".to_string()])
            .unwrap()
            .contains("≈ 1"));
    }

    #[test]
    fn datetime_format_is_fixed_for_test_parts() {
        let local = DateParts {
            year: 2026,
            month: 12,
            day: 27,
            weekday: 0,
            hour: 13,
            minute: 5,
            second: 9,
            millisecond: 7,
        };
        let utc = DateParts {
            year: 2026,
            month: 12,
            day: 27,
            weekday: 0,
            hour: 5,
            minute: 5,
            second: 9,
            millisecond: 7,
        };
        let text = format_datetime(&local, &utc, 1_798_000_000_000);
        assert!(text.contains("本地时间：2026-12-27 13:05:09.007（星期日）"));
        assert!(text.contains("UTC 时间：2026-12-27 05:05:09.007"));
        assert!(text.contains("Unix 毫秒：1798000000000"));
        assert_eq!(brief_datetime(&local), "2026-12-27 13:05（星期日）");
    }

    #[test]
    fn parse_local_call_accepts_semicolon_equations_and_validates_units() {
        let parsed = call("solve_equations", r#"{"equations":"2x+3y=8; x-y=1"}"#);
        assert!(matches!(parsed, LocalCall::Solve { equations } if equations.len() == 2));
        assert!(parse_local_call("convert_units", r#"{"value":1,"from":"km","to":7}"#).is_err());
        assert!(parse_local_call("convert_units", r#"{"value":1,"from":"","to":"m"}"#).is_err());
        assert!(parse_local_call("current_datetime", "{}").is_ok());
        assert!(parse_local_call("current_datetime", "").is_ok());
        assert_eq!(tool_definitions().len(), 4);
        assert!(is_local_tool("calculate"));
        assert!(!is_local_tool("web_search"));
    }

    #[test]
    fn numerical_edge_cases_and_strict_arguments_are_stable() {
        let tiny = solve_equations(&["1e-13*x=1e-13".to_string()]).unwrap();
        assert_eq!(tiny, "x = 1");
        let tiny_system =
            solve_equations(&["1e-6*x=1e-6".to_string(), "1e-6*y=2e-6".to_string()]).unwrap();
        assert_eq!(tiny_system, "x = 1，y = 2");
        let tangent = solve_equations(&["((abs(x)-1)^2)=0".to_string()]).unwrap();
        assert!(
            tangent.contains("x ≈ -1") && tangent.contains("x ≈ 1"),
            "{tangent}"
        );
        let false_positive = solve_equations(&[
            "(x-1)*(x-2)*(x-3)*(x+1)+y=0".to_string(),
            "x+y=4".to_string(),
        ])
        .unwrap_err();
        assert!(false_positive.contains("二元一次"), "{false_positive}");
        assert!(parse_local_call("calculate", r#"{"expression":"1+1","extra":1}"#).is_err());
        assert!(parse_local_call(
            "convert_units",
            r#"{"value":1,"from":"m","to":"cm","extra":1}"#
        )
        .is_err());
        assert!(parse_local_call("solve_equations", r#"{"equations":["x=1"],"extra":1}"#).is_err());
        assert!(parse_local_call("current_datetime", r#"{"extra":1}"#).is_err());
    }

    #[test]
    fn number_formatting_avoids_float_noise() {
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(1.0 / 3.0), "0.333333333333");
        assert_eq!(format_number(1e-7), "1e-7");
        assert_eq!(format_number(1234567890123.0), "1234567890123");
        assert_eq!(format_number(1.0e16), "1e16");
    }
}
