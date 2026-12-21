//! FloatLite 库入口：声明模块并导出 `run_from_env`（供 `main.rs` 调用）。
mod ai;
mod app;
mod capture;
mod cli;
mod core;
mod events;
mod imaging;
mod logging;
mod panel_child;
mod panel_host;
mod panel_state;
mod platform;
mod selection;
mod tts;
mod ui;

pub use app::run_from_env;
