//! AI 对话的本地能力：配置、凭据、历史、SSE 解析、WinHTTP 请求与壳侧引擎。
//! 密钥只在 Rust 进程中使用，不进入日志、配置或历史文件。

pub(crate) mod config;
pub(crate) mod context;
pub(crate) mod credentials;
pub(crate) mod draft;
pub(crate) mod engine;
pub(crate) mod history;
pub(crate) mod http;
pub(crate) mod local_tools;
pub(crate) mod protocol;
pub(crate) mod search;
pub(crate) mod sse;
pub(crate) mod tools;
pub(crate) mod web_page;
