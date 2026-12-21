#![windows_subsystem = "windows"]
//! 薄入口：Windows 子系统窗口程序，转调 `floatlite::run_from_env`。

fn main() {
    floatlite::run_from_env();
}
