use std::path::PathBuf;

/// 命令行参数。目前只有调试向的开关；`--panel` 等切片 002 的参数以后加在这里。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Cli {
    pub(crate) dev_url: Option<String>,
    pub(crate) devtools: bool,
    pub(crate) log_file: Option<PathBuf>,
}

impl Cli {
    pub(crate) fn parse_env() -> Result<Self, String> {
        Self::parse(std::env::args().skip(1))
    }

    pub(crate) fn parse<I>(args: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = String>,
    {
        let mut cli = Cli::default();
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--dev-url" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| "--dev-url 缺少地址".to_string())?;
                    if !is_loopback_http(&value) {
                        return Err(format!(
                            "--dev-url 只允许本机 http 地址（127.0.0.1 或 localhost）：{value}"
                        ));
                    }
                    cli.dev_url = Some(value);
                }
                "--devtools" => cli.devtools = true,
                "--log-file" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| "--log-file 缺少路径".to_string())?;
                    cli.log_file = Some(PathBuf::from(value));
                }
                other => return Err(format!("未知参数：{other}")),
            }
        }
        Ok(cli)
    }

    /// 开发向参数只在 debug 构建生效，release 构建明确拒绝。
    pub(crate) fn check_runtime_support(&self) -> Result<(), String> {
        #[cfg(not(debug_assertions))]
        {
            if self.dev_url.is_some() {
                return Err("release 构建不支持 --dev-url（仅 debug 构建可用）".to_string());
            }
            if self.devtools {
                return Err("release 构建不支持 --devtools（仅 debug 构建可用）".to_string());
            }
        }
        Ok(())
    }
}

fn is_loopback_http(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_all_supported_arguments() {
        let cli = Cli::parse(args(&[
            "--dev-url",
            "http://127.0.0.1:5173/",
            "--devtools",
            "--log-file",
            "out/floatlite.log",
        ]))
        .unwrap();
        assert_eq!(cli.dev_url.as_deref(), Some("http://127.0.0.1:5173/"));
        assert!(cli.devtools);
        assert_eq!(cli.log_file, Some(PathBuf::from("out/floatlite.log")));
    }

    #[test]
    fn defaults_to_embedded_frontend() {
        let cli = Cli::parse(Vec::<String>::new()).unwrap();
        assert_eq!(cli, Cli::default());
        assert!(cli.check_runtime_support().is_ok());
    }

    #[test]
    fn allows_localhost_dev_url() {
        let cli = Cli::parse(args(&["--dev-url", "http://localhost:5173/"])).unwrap();
        assert_eq!(cli.dev_url.as_deref(), Some("http://localhost:5173/"));
    }

    #[test]
    fn rejects_non_loopback_dev_url() {
        for url in [
            "http://example.com:5173/",
            "https://127.0.0.1:5173/",
            "file:///tmp/a.html",
        ] {
            assert!(
                Cli::parse(args(&["--dev-url", url])).is_err(),
                "{url} 应被拒绝"
            );
        }
    }

    #[test]
    fn rejects_missing_values_and_unknown_arguments() {
        assert!(Cli::parse(args(&["--dev-url"])).is_err());
        assert!(Cli::parse(args(&["--log-file"])).is_err());
        assert!(Cli::parse(args(&["--nope"])).is_err());
    }
}
