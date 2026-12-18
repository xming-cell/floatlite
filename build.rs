use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=frontend/dist/index.html");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if !Path::new("frontend/dist/index.html").exists() {
        panic!("frontend/dist/index.html 不存在：请先运行 pnpm --dir frontend build");
    }
    embed_icon();
}

/// 把 assets/icon.ico 编译成 .res 并交给链接器，使 exe 自身带 RT_ICON / RT_GROUP_ICON。
/// rc.exe 不要求加入 PATH：优先 RC 环境变量 / PATH，其次 Windows SDK 默认安装目录。
fn embed_icon() {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("缺少 CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("缺少 OUT_DIR"));
    let icon = manifest_dir.join("assets").join("icon.ico");
    if !icon.is_file() {
        panic!("assets/icon.ico 不存在：无法嵌入 exe 图标资源");
    }
    let rc = find_rc().unwrap_or_else(|| {
        panic!(
            "找不到 Windows SDK rc.exe：请安装 Visual Studio Build Tools / Windows SDK，或设置 RC 环境变量指向 rc.exe"
        )
    });
    let rc_file = out_dir.join("floatlite-icon.rc");
    let res_file = out_dir.join("floatlite-icon.res");
    // 正斜杠路径在 rc.exe 中可直接使用，且不涉及反斜杠转义。
    let ico = icon.to_string_lossy().replace('\\', "/");
    std::fs::write(&rc_file, format!("1 ICON \"{ico}\"\n"))
        .unwrap_or_else(|err| panic!("写入 {} 失败：{err}", rc_file.display()));
    let output = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .output()
        .unwrap_or_else(|err| panic!("执行 {} 失败：{err}", rc.display()));
    if !output.status.success() {
        panic!(
            "rc.exe 编译图标资源失败（{}）：{}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}

fn find_rc() -> Option<PathBuf> {
    if let Some(rc) = env::var_os("RC") {
        let path = PathBuf::from(rc);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let host = env::var("HOST").unwrap_or_default();
    let host_arch = if host.starts_with("x86_64") {
        "x64"
    } else if host.starts_with("aarch64") {
        "arm64"
    } else if host.starts_with("i686") {
        "x86"
    } else {
        "x64"
    };
    let mut roots = Vec::new();
    if let Some(sdk) = env::var_os("WindowsSdkDir") {
        roots.push(PathBuf::from(sdk).join("bin"));
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(program_files) = env::var_os(key) {
            roots.push(
                PathBuf::from(program_files)
                    .join("Windows Kits")
                    .join("10")
                    .join("bin"),
            );
        }
    }
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        // 版本号按数字段排序，取最新 SDK。
        versions.sort_by_key(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| {
                    name.split('.')
                        .map(|part| part.parse::<u64>().unwrap_or(0))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        for version in versions.iter().rev() {
            for arch in [host_arch, "x64", "x86"] {
                let candidate = version.join(arch).join("rc.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}
