use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=frontend/dist/index.html");
    if !Path::new("frontend/dist/index.html").exists() {
        panic!("frontend/dist/index.html 不存在：请先运行 pnpm --dir frontend build");
    }
}
