//! 013b 网页读取：URL 安全校验、HTML 主文抽取、find 摘句与内存短 TTL 缓存。
//! 只用纯 Rust HTTP 与字符串处理读取公开 http/https 页面；不执行脚本、不解析 PDF、不做浏览器渲染。

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::config::{parse_http_url, HttpUrl};
use super::http::{self, HttpError, HttpErrorKind, HttpTimeouts, RedirectPolicy};

pub(crate) const MAX_PAGE_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_PAGE_EXTRACT_CHARS: usize = 6_000;
pub(crate) const MAX_PAGE_EXCERPT_CHARS: usize = 2_400;
pub(crate) const MAX_FIND_EXCERPT_CHARS: usize = 1_200;
pub(crate) const MAX_FIND_CHARS: usize = 100;
pub(crate) const MAX_REDIRECTS: usize = 5;
pub(crate) const PAGE_CACHE_TTL: Duration = Duration::from_secs(120);
pub(crate) const PAGE_CACHE_CAPACITY: usize = 16;
const MAX_FIND_TERMS: usize = 4;
const MAX_FIND_SENTENCES: usize = 6;
const MIN_MAIN_CHARS: usize = 80;
const DOH_TIMEOUT: Duration = Duration::from_secs(4);
/// 系统 DNS 预检的最长等待；到点后继续走现有有界 DoH，不能把共享预算耗在不可取消的同步解析上。
const SYSTEM_DNS_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_DOH_RESPONSE_BYTES: usize = 32 * 1024;
const DOH_ENDPOINT: &str = "https://223.5.5.5/resolve";

/// 读取网页后的正文节选；`find` 为 None 时返回正文开头。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageResult {
    pub(crate) title: String,
    pub(crate) site: String,
    pub(crate) url: String,
    pub(crate) published: String,
    pub(crate) excerpt: String,
    pub(crate) find: Option<String>,
    pub(crate) matched: bool,
    pub(crate) cached: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageErrorKind {
    BadUrl,
    Blocked,
    Redirect,
    Unsupported,
    TooLarge,
    Timeout,
    Cancelled,
    Network,
    Http,
    Extract,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageError {
    pub(crate) kind: PageErrorKind,
    pub(crate) reason: &'static str,
}

impl PageError {
    fn new(kind: PageErrorKind, reason: &'static str) -> Self {
        Self { kind, reason }
    }

    fn bad_url() -> Self {
        Self::new(PageErrorKind::BadUrl, "bad-url")
    }

    pub(crate) fn message(&self) -> &'static str {
        match self.kind {
            PageErrorKind::BadUrl => "网址无效（仅支持 http/https 的公开网页）。",
            PageErrorKind::Blocked => "该地址指向本机或内网，已拦截。",
            PageErrorKind::Redirect => "网页重定向无效或次数过多。",
            PageErrorKind::Unsupported => "该网页类型不支持（仅读取 HTML/纯文本，不解析 PDF）。",
            PageErrorKind::TooLarge => "网页内容过大，已停止读取。",
            PageErrorKind::Timeout => "读取网页超时。",
            PageErrorKind::Cancelled => "读取网页已取消。",
            PageErrorKind::Network => "网页无法访问。",
            PageErrorKind::Http => "网页返回了错误状态，无法读取。",
            PageErrorKind::Extract => "未能从网页中抽取正文。",
        }
    }
}

pub(crate) struct FetchedPage {
    pub(crate) status: u16,
    pub(crate) location: Option<String>,
    pub(crate) content_type: Option<String>,
    pub(crate) body: Vec<u8>,
}

/// 单次 read_page 的诊断统计（只打耗时/计数/类别，不记 URL、host、IP、正文）。
#[derive(Default)]
struct ReadStats {
    /// 进入 read_page_with 时距共享 deadline 的剩余毫秒（入口采样，不是后续每阶段实时的值）。
    entry_remaining_ms: u64,
    cached: bool,
    /// 通过公开主机校验、即将调用 fetcher 的次数。
    hops: usize,
    /// 成功解析 Location 并继续跟随的次数；不含 Location 缺失/非法或达到跳数上限。
    redirects: usize,
    validate_ms: u128,
    fetch_ms: u128,
    extract_ms: u128,
    /// fetcher 成功返回的响应体长度之和；HTTP 层失败前已收到但未交给 fetcher 的字节见 `page: http` 行的 recv_bytes。
    bytes: usize,
    /// 抽取出的主文字符数（最多 6000）；失败时为 0。
    main_chars: usize,
    /// 传入的 find 在 trim 后是否非空。
    find_requested: bool,
}

pub(crate) type PageFetcher<'a> =
    dyn Fn(&HttpUrl, &AtomicBool, Instant) -> Result<FetchedPage, PageError> + Sync + 'a;
pub(crate) type HostResolver<'a> = dyn Fn(&str, u16) -> Result<Vec<IpAddr>, PageError> + Sync + 'a;

#[derive(Debug, Clone)]
struct ExtractedPage {
    title: String,
    site: String,
    url: String,
    published: String,
    text: String,
}

struct CachedPage {
    key: String,
    page: ExtractedPage,
    fetched_at: Instant,
}

struct PageCache {
    ttl: Duration,
    capacity: usize,
    entries: VecDeque<CachedPage>,
}

impl PageCache {
    fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity: capacity.max(1),
            entries: VecDeque::new(),
        }
    }

    fn get(&mut self, key: &str, now: Instant) -> Option<ExtractedPage> {
        self.entries
            .retain(|entry| now.saturating_duration_since(entry.fetched_at) < self.ttl);
        let position = self.entries.iter().position(|entry| entry.key == key)?;
        let entry = self.entries.remove(position)?;
        let page = entry.page.clone();
        self.entries.push_back(entry);
        Some(page)
    }

    fn insert(&mut self, key: String, page: ExtractedPage, now: Instant) {
        self.entries.retain(|entry| entry.key != key);
        self.entries.push_back(CachedPage {
            key,
            page,
            fetched_at: now,
        });
        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
    }

    #[cfg(test)]
    fn clear(&mut self) {
        self.entries.clear();
    }
}

fn global_cache() -> &'static Mutex<PageCache> {
    static CACHE: OnceLock<Mutex<PageCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(PageCache::new(PAGE_CACHE_TTL, PAGE_CACHE_CAPACITY)))
}

#[cfg(test)]
pub(crate) fn clear_cache() {
    if let Ok(mut cache) = global_cache().lock() {
        cache.clear();
    }
}

/// 读取一个公开网页；超时、取消、重定向、体积与内网校验都在这里兜底。
pub(crate) fn read_page(
    url: &str,
    find: Option<&str>,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<PageResult, PageError> {
    let resolver = |host: &str, port: u16| resolve_host(host, port, cancel, deadline);
    read_page_with(url, find, cancel, deadline, &fetch_once, &resolver)
}

pub(crate) fn read_page_with(
    url: &str,
    find: Option<&str>,
    cancel: &AtomicBool,
    deadline: Instant,
    fetcher: &PageFetcher<'_>,
    resolver: &HostResolver<'_>,
) -> Result<PageResult, PageError> {
    let started = Instant::now();
    let mut stats = ReadStats {
        entry_remaining_ms: deadline.saturating_duration_since(started).as_millis() as u64,
        ..ReadStats::default()
    };
    let result = read_page_inner(url, find, cancel, deadline, fetcher, resolver, &mut stats);
    let (ok, kind, reason) = match &result {
        Ok(_) => ("true".to_string(), "none".to_string(), "none".to_string()),
        Err(error) => (
            "false".to_string(),
            format!("{:?}", error.kind),
            error.reason.to_string(),
        ),
    };
    let (excerpt_chars, matched) = match &result {
        Ok(page) => (page.excerpt.chars().count(), page.matched),
        Err(_) => (0, false),
    };
    log::info!(
        "page: read ok={ok} kind={kind} reason={reason} total_ms={} entry_rem_ms={} cached={} hops={} redirects={} validate_ms={} fetch_ms={} extract_ms={} bytes={} main_chars={} excerpt_chars={excerpt_chars} find={} matched={matched}",
        started.elapsed().as_millis(),
        stats.entry_remaining_ms,
        stats.cached,
        stats.hops,
        stats.redirects,
        stats.validate_ms,
        stats.fetch_ms,
        stats.extract_ms,
        stats.bytes,
        stats.main_chars,
        stats.find_requested,
    );
    result
}

fn read_page_inner(
    url: &str,
    find: Option<&str>,
    cancel: &AtomicBool,
    deadline: Instant,
    fetcher: &PageFetcher<'_>,
    resolver: &HostResolver<'_>,
    stats: &mut ReadStats,
) -> Result<PageResult, PageError> {
    let find = find
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    stats.find_requested = find.is_some();
    let parsed = parse_page_url(url)?;
    let key = url_string(&parsed);
    if let Ok(mut cache) = global_cache().lock() {
        if let Some(page) = cache.get(&key, Instant::now()) {
            stats.cached = true;
            stats.main_chars = page.text.chars().count();
            return Ok(build_result(page, find, true));
        }
    }
    let page = fetch_and_extract(&parsed, cancel, deadline, fetcher, resolver, stats)?;
    if let Ok(mut cache) = global_cache().lock() {
        let now = Instant::now();
        if page.url != key {
            cache.insert(page.url.clone(), page.clone(), now);
        }
        cache.insert(key, page.clone(), now);
    }
    Ok(build_result(page, find, false))
}

fn parse_page_url(input: &str) -> Result<HttpUrl, PageError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(PageError::bad_url());
    }
    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);
    parse_http_url(without_fragment).map_err(|_| PageError::bad_url())
}

fn url_string(url: &HttpUrl) -> String {
    let scheme = if url.secure { "https" } else { "http" };
    let default_port = if url.secure { 443 } else { 80 };
    if url.port == default_port {
        format!("{}://{}{}", scheme, url.host, url.path)
    } else {
        format!("{}://{}:{}{}", scheme, url.host, url.port, url.path)
    }
}

fn resolve_host(
    host: &str,
    port: u16,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<Vec<IpAddr>, PageError> {
    let bare = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        log::info!("page: dns mode=ip sys_ms=0 sys_status=ok sys_code=0 sys_addrs=1 doh_ms=0 doh_status=none doh_addrs=0");
        return Ok(vec![ip]);
    }
    let sys_started = Instant::now();
    let remaining = deadline.saturating_duration_since(sys_started);
    let (sys_kind, sys_code, ips) = if remaining.is_zero() {
        ("skipped", 0, Vec::new())
    } else {
        let sys_timeout = remaining.min(SYSTEM_DNS_TIMEOUT);
        match system_resolve(bare, port, sys_timeout) {
            Ok(ips) if !ips.is_empty() => ("ok", 0, ips),
            Ok(_) => ("empty", 0, Vec::new()),
            Err(code) => ("error", code, Vec::new()),
        }
    };
    let sys_ms = sys_started.elapsed().as_millis();
    if !ips.is_empty() {
        log::info!(
            "page: dns mode=system sys_ms={sys_ms} sys_status={sys_kind} sys_code={sys_code} sys_addrs={} doh_ms=0 doh_status=none doh_addrs=0",
            ips.len()
        );
        return Ok(ips);
    }
    // 系统 DNS 不可用时（例如只能经系统代理出网的测试机/受限网络）走
    // 明文 JSON DoH 拿公网地址，仍交给 validate_public_host 校验私网；
    // 代理解析出的真实目标 IP 无法在这里复核，这是该回退的已知边界。
    let doh_started = Instant::now();
    let doh = resolve_doh(bare.trim_end_matches('.'), cancel, deadline);
    let doh_ms = doh_started.elapsed().as_millis();
    let (doh_status, doh_addrs) = match &doh {
        Ok(ips) => ("ok", ips.len()),
        Err(error) => (error.reason, 0),
    };
    log::info!(
        "page: dns mode=doh sys_ms={sys_ms} sys_status={sys_kind} sys_code={sys_code} sys_addrs=0 doh_ms={doh_ms} doh_status={doh_status} doh_addrs={doh_addrs}"
    );
    doh
}

/// 有界的系统 DNS 解析（Windows 8+ 的 GetAddrInfoExW 同步超时），只取地址用于公开 IP 校验；
/// 到点返回错误，由调用方继续走 DoH。原 `to_socket_addrs` 在 DNS 不可达时可阻塞十余秒且不理会 deadline。
/// 用一个短期线程跑系统解析并最多等待 `timeout`；超时后该线程由系统解析超时自行结束，不阻塞读页主路径。
fn system_resolve(host: &str, port: u16, timeout: Duration) -> Result<Vec<IpAddr>, i32> {
    let host = host.to_string();
    let (sender, receiver) = std::sync::mpsc::channel::<Result<Vec<IpAddr>, i32>>();
    let _ = std::thread::Builder::new()
        .name("dns-preflight".to_string())
        .spawn(move || {
            let result = (host.as_str(), port)
                .to_socket_addrs()
                .map(|addrs| addrs.map(|addr| addr.ip()).collect::<Vec<IpAddr>>())
                .map_err(|_| 1);
            let _ = sender.send(result);
        });
    match receiver.recv_timeout(timeout) {
        Ok(Ok(ips)) => Ok(ips),
        Ok(Err(code)) => Err(code),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(-4),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(-5),
    }
}

fn resolve_doh(
    host: &str,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<Vec<IpAddr>, PageError> {
    let host = host.to_ascii_lowercase();
    if host.is_empty() {
        return Err(dns_error());
    }
    let a = doh_query(&host, 1, cancel, deadline)?;
    if !a.is_empty() {
        return Ok(a);
    }
    doh_query(&host, 28, cancel, deadline)
}

fn dns_error() -> PageError {
    PageError::new(PageErrorKind::Network, "dns")
}

fn doh_query(
    host: &str,
    record_type: u16,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<Vec<IpAddr>, PageError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(PageError::new(PageErrorKind::Timeout, "deadline"));
    }
    let ms = remaining
        .min(DOH_TIMEOUT)
        .as_millis()
        .min(i32::MAX as u128)
        .max(1) as i32;
    let timeouts = HttpTimeouts {
        resolve_ms: ms,
        connect_ms: ms,
        send_ms: ms,
        receive_ms: ms,
    };
    let url_text = format!(
        "{}?name={}&type={}",
        DOH_ENDPOINT,
        encode_query_value(host),
        record_type
    );
    let url = parse_http_url(&url_text).map_err(|_| dns_error())?;
    let mut body = Vec::new();
    let headers = [
        ("Accept", "application/dns-json"),
        ("User-Agent", "FloatLite/0.4"),
    ];
    let head = http::request(
        "GET",
        &url,
        &headers,
        None,
        timeouts,
        RedirectPolicy::Never,
        cancel,
        |_head, chunk| {
            if body.len().saturating_add(chunk.len()) > MAX_DOH_RESPONSE_BYTES {
                return Err(HttpError::too_large());
            }
            body.extend_from_slice(chunk);
            Ok(())
        },
    )
    .map_err(|error| match error.kind {
        HttpErrorKind::Cancelled => PageError::new(PageErrorKind::Cancelled, "cancelled"),
        HttpErrorKind::Timeout => PageError::new(PageErrorKind::Timeout, "timeout"),
        _ => dns_error(),
    })?;
    if head.status != 200 {
        return Err(dns_error());
    }
    parse_doh_addresses(&body, record_type)
}

fn encode_query_value(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn parse_doh_addresses(body: &[u8], record_type: u16) -> Result<Vec<IpAddr>, PageError> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|_| dns_error())?;
    if value.get("Status").and_then(|status| status.as_u64()) != Some(0) {
        return Err(dns_error());
    }
    let mut ips = Vec::new();
    if let Some(answers) = value.get("Answer").and_then(|answer| answer.as_array()) {
        for answer in answers {
            if answer.get("type").and_then(|kind| kind.as_u64()) != Some(record_type as u64) {
                continue;
            }
            if let Some(ip) = answer
                .get("data")
                .and_then(|data| data.as_str())
                .and_then(|text| text.parse::<IpAddr>().ok())
            {
                ips.push(ip);
            }
        }
    }
    Ok(ips)
}

fn validate_public_host(url: &HttpUrl, resolver: &HostResolver<'_>) -> Result<(), PageError> {
    let host = url.host.trim_end_matches('.').to_ascii_lowercase();
    let bare = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host.as_str());
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return check_public_ip(ip);
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host == "localhost.localdomain"
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
        || host.ends_with(".lan")
        || !host.contains('.')
    {
        return Err(PageError::new(PageErrorKind::Blocked, "local-host"));
    }
    let ips = resolver(&url.host, url.port)?;
    if ips.is_empty() {
        return Err(PageError::new(PageErrorKind::Network, "dns-empty"));
    }
    for ip in ips {
        check_public_ip(ip)?;
    }
    Ok(())
}

fn check_public_ip(ip: IpAddr) -> Result<(), PageError> {
    if is_public_ip(ip) {
        Ok(())
    } else {
        Err(PageError::new(PageErrorKind::Blocked, "private-ip"))
    }
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(v4: Ipv4Addr) -> bool {
    let [a, b, c, _] = v4.octets();
    !(a == 0
        || a == 10
        || a == 127
        || (a == 100 && (b & 0xc0) == 64)
        || (a == 169 && b == 254)
        || (a == 172 && (b & 0xf0) == 16)
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 198 && (b & 0xfe) == 18)
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 224)
}

fn is_public_v6(v6: Ipv6Addr) -> bool {
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let segments = v6.segments();
    if segments[..6].iter().all(|segment| *segment == 0) {
        return false;
    }
    if segments[0] == 0x2001 && segments[1] == 0x0db8 {
        return false;
    }
    let first = segments[0];
    !((first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || (first & 0xff00) == 0xff00
        || (first & 0xff00) == 0x0100)
}

fn fetch_once(
    url: &HttpUrl,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<FetchedPage, PageError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(PageError::new(PageErrorKind::Timeout, "deadline"));
    }
    let ms = remaining.as_millis().min(i32::MAX as u128).max(1) as i32;
    let timeouts = HttpTimeouts {
        resolve_ms: ms,
        connect_ms: ms,
        send_ms: ms,
        receive_ms: ms,
    };
    let mut body = Vec::new();
    let headers = [
        (
            "Accept",
            "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.1",
        ),
        ("Accept-Encoding", "identity"),
        ("User-Agent", "FloatLite/0.4"),
    ];
    let request_started = Instant::now();
    let mut timing = http::HttpTiming::default();
    let head_result = http::request_timed(
        "GET",
        url,
        &headers,
        None,
        timeouts,
        RedirectPolicy::Never,
        cancel,
        |_head, chunk| {
            check_body_size(body.len(), chunk.len()).map_err(|_| HttpError::too_large())?;
            if Instant::now() >= deadline {
                return Err(HttpError::timeout());
            }
            body.extend_from_slice(chunk);
            Ok(())
        },
        &mut timing,
    );
    let request_ms = request_started.elapsed().as_millis();
    match &head_result {
        Ok(head) => log::info!(
            "page: http ok=true ms={request_ms} send_ms={} headers_ms={} body_ms={} status={} bytes={} recv_bytes={}",
            timing.send_ms,
            timing.headers_ms,
            timing.body_ms,
            head.status,
            body.len(),
            timing.body_bytes,
        ),
        Err(error) => log::info!(
            "page: http ok=false ms={request_ms} send_ms={} headers_ms={} body_ms={} kind={:?} bytes={} recv_bytes={}",
            timing.send_ms,
            timing.headers_ms,
            timing.body_ms,
            error.kind,
            body.len(),
            timing.body_bytes,
        ),
    }
    let head = head_result.map_err(|error| map_http_error(error.kind))?;
    Ok(FetchedPage {
        status: head.status,
        location: head.location,
        content_type: head.content_type,
        body,
    })
}

fn map_http_error(kind: HttpErrorKind) -> PageError {
    match kind {
        HttpErrorKind::Cancelled => PageError::new(PageErrorKind::Cancelled, "cancelled"),
        HttpErrorKind::Timeout => PageError::new(PageErrorKind::Timeout, "timeout"),
        HttpErrorKind::TooLarge => PageError::new(PageErrorKind::TooLarge, "too-large"),
        HttpErrorKind::CannotConnect
        | HttpErrorKind::ConnectionError
        | HttpErrorKind::Tls
        | HttpErrorKind::WinHttp(_) => PageError::new(PageErrorKind::Network, "network"),
    }
}

fn check_body_size(current: usize, chunk: usize) -> Result<(), PageError> {
    if current.saturating_add(chunk) > MAX_PAGE_RESPONSE_BYTES {
        Err(PageError::new(PageErrorKind::TooLarge, "too-large"))
    } else {
        Ok(())
    }
}

fn fetch_and_extract(
    initial: &HttpUrl,
    cancel: &AtomicBool,
    deadline: Instant,
    fetcher: &PageFetcher<'_>,
    resolver: &HostResolver<'_>,
    stats: &mut ReadStats,
) -> Result<ExtractedPage, PageError> {
    let mut current = initial.clone();
    for hop in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(PageError::new(PageErrorKind::Cancelled, "cancelled"));
        }
        if Instant::now() >= deadline {
            return Err(PageError::new(PageErrorKind::Timeout, "deadline"));
        }
        let validate_started = Instant::now();
        let validation = validate_public_host(&current, resolver);
        stats.validate_ms += validate_started.elapsed().as_millis();
        validation?;
        stats.hops += 1;
        let fetch_started = Instant::now();
        let fetched_result = fetcher(&current, cancel, deadline);
        stats.fetch_ms += fetch_started.elapsed().as_millis();
        let fetched = fetched_result?;
        stats.bytes += fetched.body.len();
        if cancel.load(Ordering::Relaxed) {
            return Err(PageError::new(PageErrorKind::Cancelled, "cancelled"));
        }
        if Instant::now() >= deadline {
            return Err(PageError::new(PageErrorKind::Timeout, "deadline"));
        }
        if (300..400).contains(&fetched.status) {
            if hop == MAX_REDIRECTS {
                return Err(PageError::new(PageErrorKind::Redirect, "redirect-limit"));
            }
            let location = fetched
                .location
                .as_deref()
                .ok_or_else(|| PageError::new(PageErrorKind::Redirect, "redirect-missing"))?;
            current = resolve_location(&current, location)?;
            stats.redirects += 1;
            continue;
        }
        if !(200..300).contains(&fetched.status) {
            return Err(PageError::new(PageErrorKind::Http, "http-status"));
        }
        let content_type = fetched.content_type.as_deref().unwrap_or("");
        let extract_started = Instant::now();
        let extracted = extract_page(&current, content_type, &fetched.body);
        stats.extract_ms += extract_started.elapsed().as_millis();
        if let Ok(page) = &extracted {
            stats.main_chars = page.text.chars().count();
        }
        return extracted;
    }
    Err(PageError::new(PageErrorKind::Redirect, "redirect-limit"))
}

fn resolve_location(base: &HttpUrl, location: &str) -> Result<HttpUrl, PageError> {
    let location = location.trim();
    if location.is_empty() {
        return Err(PageError::new(PageErrorKind::Redirect, "redirect-empty"));
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return parse_page_url(location);
    }
    if let Some(rest) = location.strip_prefix("//") {
        let scheme = if base.secure { "https" } else { "http" };
        return parse_page_url(&format!("{scheme}://{rest}"));
    }
    let without_fragment = location.split('#').next().unwrap_or(location);
    let base_scheme = if base.secure { "https" } else { "http" };
    let default_port = if base.secure { 443 } else { 80 };
    let authority = if base.port == default_port {
        base.host.clone()
    } else {
        format!("{}:{}", base.host, base.port)
    };
    let (base_path, _) = base
        .path
        .split_once('?')
        .unwrap_or((base.path.as_str(), ""));
    let target = if without_fragment.starts_with('/') {
        without_fragment.to_string()
    } else if without_fragment.starts_with('?') {
        format!("{base_path}{without_fragment}")
    } else {
        let directory = base_path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
        format!("{directory}/{without_fragment}")
    };
    parse_page_url(&format!("{base_scheme}://{authority}{target}"))
}

fn extract_page(
    final_url: &HttpUrl,
    content_type: &str,
    body: &[u8],
) -> Result<ExtractedPage, PageError> {
    let lower_type = content_type.to_ascii_lowercase();
    let mime = lower_type.split(';').next().unwrap_or("").trim();
    if mime == "application/pdf" || body.starts_with(b"%PDF-") {
        return Err(PageError::new(PageErrorKind::Unsupported, "pdf"));
    }
    let is_plain = mime == "text/plain";
    let is_html = mime.is_empty()
        || mime.contains("html")
        || mime == "application/xhtml+xml"
        || mime == "text/xml"
        || mime == "application/xml";
    if !is_plain && !is_html {
        return Err(PageError::new(PageErrorKind::Unsupported, "content-type"));
    }
    let raw = String::from_utf8_lossy(body);
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let site = final_url.host.trim_start_matches("www.").to_string();
    let url = url_string(final_url);
    if is_plain {
        let text = truncate_chars(&normalize_text(raw), MAX_PAGE_EXTRACT_CHARS);
        if text.is_empty() {
            return Err(PageError::new(PageErrorKind::Extract, "empty-text"));
        }
        let title = text
            .lines()
            .next()
            .unwrap_or(site.as_str())
            .chars()
            .take(80)
            .collect::<String>();
        return Ok(ExtractedPage {
            title,
            site,
            url,
            published: String::new(),
            text,
        });
    }
    let cleaned = strip_non_content(raw);
    let title = element_text(&cleaned, "title")
        .or_else(|| meta_content(&cleaned, &["og:title", "twitter:title"]))
        .or_else(|| element_text(&cleaned, "h1"))
        .unwrap_or_else(|| site.clone());
    let published = extract_published(raw);
    let text = extract_main_text(&cleaned);
    if text.is_empty() {
        return Err(PageError::new(PageErrorKind::Extract, "empty-text"));
    }
    Ok(ExtractedPage {
        title: truncate_chars(&title, 200),
        site,
        url,
        published,
        text: truncate_chars(&text, MAX_PAGE_EXTRACT_CHARS),
    })
}

fn build_result(page: ExtractedPage, find: Option<String>, cached: bool) -> PageResult {
    let (excerpt, matched) = match find.as_deref() {
        Some(needle) => find_excerpt(&page.text, needle),
        None => (truncate_chars(&page.text, MAX_PAGE_EXCERPT_CHARS), true),
    };
    PageResult {
        title: page.title,
        site: page.site,
        url: page.url,
        published: page.published,
        excerpt,
        find,
        matched,
        cached,
    }
}

fn strip_non_content(input: &str) -> String {
    let without_comments = remove_comments(input);
    let mut cleaned = without_comments;
    for tag in ["script", "style", "noscript", "svg", "template"] {
        cleaned = remove_blocks(&cleaned, tag);
    }
    cleaned
}

fn remove_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut start = 0;
    while i + 3 < bytes.len() {
        if &bytes[i..i + 4] == b"<!--" {
            out.push_str(&input[start..i]);
            if let Some(end) = find_bytes(&bytes[i + 4..], b"-->") {
                i = i + 4 + end + 3;
                start = i;
                continue;
            }
            return out;
        }
        i += 1;
    }
    out.push_str(&input[start..]);
    out
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn find_byte(lower: &str, needle: u8, from: usize) -> Option<usize> {
    lower.as_bytes()[from..]
        .iter()
        .position(|byte| *byte == needle)
        .map(|offset| from + offset)
}

fn find_open_tag(lower: &str, from: usize, tag: &str) -> Option<usize> {
    let bytes = lower.as_bytes();
    let tag_bytes = tag.as_bytes();
    let mut i = from;
    while i + 1 + tag_bytes.len() <= bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] != b'/' {
            let end = i + 1 + tag_bytes.len();
            if &bytes[i + 1..end] == tag_bytes
                && (end >= bytes.len()
                    || matches!(bytes[end], b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r'))
            {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn find_close_tag(lower: &str, from: usize, tag: &str) -> Option<usize> {
    let bytes = lower.as_bytes();
    let tag_bytes = tag.as_bytes();
    let mut i = from;
    while i + 2 + tag_bytes.len() <= bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'/' {
            let end = i + 2 + tag_bytes.len();
            if &bytes[i + 2..end] == tag_bytes
                && (end >= bytes.len()
                    || matches!(bytes[end], b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r'))
            {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn remove_blocks(input: &str, tag: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(start) = find_open_tag(&lower, cursor, tag) {
        let Some(open_end) = find_byte(&lower, b'>', start) else {
            break;
        };
        let self_closing = open_end > start && lower.as_bytes()[open_end - 1] == b'/';
        if self_closing {
            out.push_str(&input[cursor..=open_end]);
            cursor = open_end + 1;
            continue;
        }
        out.push_str(&input[cursor..start]);
        let Some(close) = find_close_tag(&lower, open_end + 1, tag) else {
            return out;
        };
        let Some(close_end) = find_byte(&lower, b'>', close) else {
            return out;
        };
        cursor = close_end + 1;
    }
    out.push_str(&input[cursor..]);
    out
}

fn element_text(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = find_open_tag(&lower, 0, tag)?;
    let open_end = find_byte(&lower, b'>', start)?;
    let close = find_close_tag(&lower, open_end + 1, tag)?;
    let text = html_to_text(&html[open_end + 1..close]);
    let text = one_line(&text);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn first_element_inner(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = find_open_tag(&lower, 0, tag)?;
    let open_end = find_byte(&lower, b'>', start)?;
    let close = find_close_tag(&lower, open_end + 1, tag)?;
    Some(html[open_end + 1..close].to_string())
}

fn largest_element_inner(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut best: Option<(usize, String)> = None;
    let mut cursor = 0;
    while let Some(start) = find_open_tag(&lower, cursor, tag) {
        let Some(open_end) = find_byte(&lower, b'>', start) else {
            break;
        };
        let Some(close) = find_close_tag(&lower, open_end + 1, tag) else {
            break;
        };
        let inner = &html[open_end + 1..close];
        if best
            .as_ref()
            .map(|(len, _)| inner.len() > *len)
            .unwrap_or(true)
        {
            best = Some((inner.len(), inner.to_string()));
        }
        cursor = close + 1;
    }
    best.map(|(_, inner)| inner)
}

fn meta_tags(html: &str) -> Vec<&str> {
    let lower = html.to_ascii_lowercase();
    let mut tags = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open_tag(&lower, cursor, "meta") {
        let Some(end) = find_byte(&lower, b'>', start) else {
            break;
        };
        tags.push(&html[start..=end]);
        cursor = end + 1;
    }
    tags
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let attr_bytes = attr.as_bytes();
    let mut from = 0;
    while from < bytes.len() {
        let Some(position) = find_bytes(&bytes[from..], attr_bytes) else {
            break;
        };
        let position = from + position;
        let boundary_ok = position == 0 || bytes[position - 1].is_ascii_whitespace();
        if boundary_ok {
            let mut i = position + attr_bytes.len();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'=' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let quote = bytes[i];
                    i += 1;
                    let start = i;
                    while i < bytes.len() && bytes[i] != quote {
                        i += 1;
                    }
                    if i <= tag.len() {
                        return Some(decode_entities(&tag[start..i]));
                    }
                }
            }
        }
        from = position + attr_bytes.len();
    }
    None
}

fn meta_content(html: &str, keys: &[&str]) -> Option<String> {
    for tag in meta_tags(html) {
        let name = attr_value(tag, "name")
            .or_else(|| attr_value(tag, "property"))
            .or_else(|| attr_value(tag, "itemprop"));
        let Some(name) = name else {
            continue;
        };
        if keys.iter().any(|key| name.eq_ignore_ascii_case(key)) {
            if let Some(content) = attr_value(tag, "content") {
                let text = one_line(&content);
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn extract_published(html: &str) -> String {
    let keys = [
        "article:published_time",
        "og:article:published_time",
        "datePublished",
        "pubdate",
        "date",
        "og:updated_time",
    ];
    for tag in meta_tags(html) {
        let name = attr_value(tag, "property")
            .or_else(|| attr_value(tag, "name"))
            .or_else(|| attr_value(tag, "itemprop"));
        let Some(name) = name else {
            continue;
        };
        if keys.iter().any(|key| name.eq_ignore_ascii_case(key)) {
            if let Some(content) = attr_value(tag, "content") {
                let cleaned = normalize_published(&content);
                if !cleaned.is_empty() {
                    return cleaned;
                }
            }
        }
    }
    if let Some(date) = json_ld_date(html) {
        return date;
    }
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(start) = find_open_tag(&lower, cursor, "time") {
        let Some(end) = find_byte(&lower, b'>', start) else {
            break;
        };
        if let Some(value) = attr_value(&html[start..=end], "datetime") {
            let cleaned = normalize_published(&value);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
        cursor = end + 1;
    }
    String::new()
}

fn json_ld_date(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let key = "\"datepublished\"";
    let mut from = 0;
    while let Some(offset) = lower[from..].find(key) {
        let position = from + offset;
        let bytes = html.as_bytes();
        let mut i = position + key.len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b':' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'"' {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
                if i <= html.len() {
                    let cleaned = normalize_published(&html[start..i]);
                    if !cleaned.is_empty() {
                        return Some(cleaned);
                    }
                }
            }
        }
        from = position + 1;
    }
    None
}

fn normalize_published(value: &str) -> String {
    let text = one_line(&decode_entities(value));
    let bytes = text.as_bytes();
    if bytes.len() >= 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return text.chars().take(10).collect();
    }
    truncate_chars(&text, 40)
}

fn extract_main_text(html: &str) -> String {
    for tag in ["article", "main"] {
        if let Some(inner) = largest_element_inner(html, tag) {
            let text = paragraph_text(&inner);
            if text.chars().count() >= MIN_MAIN_CHARS {
                return text;
            }
        }
    }
    let body = first_element_inner(html, "body").unwrap_or_else(|| html.to_string());
    paragraph_text(&body)
}

fn paragraph_text(fragment: &str) -> String {
    let mut cleaned = fragment.to_string();
    for tag in ["nav", "footer", "header", "aside", "form"] {
        cleaned = remove_blocks(&cleaned, tag);
    }
    html_to_text(&cleaned)
}

fn html_to_text(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut text_start = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if i > text_start {
                out.push_str(&decode_entities(&input[text_start..i]));
            }
            let Some(end) = find_byte(input, b'>', i) else {
                text_start = bytes.len();
                break;
            };
            let tag_content = input[i + 1..end].trim();
            let tag_content = tag_content.strip_prefix('/').unwrap_or(tag_content);
            let tag_name: String = tag_content
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if tag_name == "br" || tag_name == "hr" || is_block_tag(&tag_name) {
                out.push('\n');
            }
            i = end + 1;
            text_start = i;
        } else {
            i += 1;
        }
    }
    if text_start < bytes.len() {
        out.push_str(&decode_entities(&input[text_start..]));
    }
    normalize_text(&out)
}

fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "div"
            | "section"
            | "article"
            | "main"
            | "li"
            | "ul"
            | "ol"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "tr"
            | "table"
            | "blockquote"
            | "pre"
            | "figure"
            | "figcaption"
            | "header"
            | "footer"
            | "nav"
            | "aside"
            | "form"
    )
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let limit = (i + 12).min(bytes.len());
            if let Some(offset) = bytes[i + 1..limit].iter().position(|byte| *byte == b';') {
                let end = i + 1 + offset;
                if let Some(ch) = decode_entity(&text[i + 1..end]) {
                    out.push(ch);
                    i = end + 1;
                    continue;
                }
            }
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn decode_entity(entity: &str) -> Option<char> {
    if let Some(rest) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        return u32::from_str_radix(rest, 16).ok().and_then(char::from_u32);
    }
    if let Some(rest) = entity.strip_prefix('#') {
        return rest.parse::<u32>().ok().and_then(char::from_u32);
    }
    match entity.to_ascii_lowercase().as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "hellip" => Some('…'),
        "copy" => Some('©'),
        "reg" => Some('®'),
        "ldquo" => Some('“'),
        "rdquo" => Some('”'),
        "lsquo" => Some('‘'),
        "rsquo" => Some('’'),
        "middot" => Some('·'),
        "bull" => Some('•'),
        "sect" => Some('§'),
        "para" => Some('¶'),
        _ => None,
    }
}

fn normalize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
        } else if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = false;
    for ch in decode_entities(text).chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim().to_string()
}

fn truncate_chars(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn find_terms(find: &str) -> Vec<String> {
    find.split_whitespace()
        .filter(|term| !term.is_empty())
        .take(MAX_FIND_TERMS)
        .map(|term| term.to_ascii_lowercase())
        .collect()
}

fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut iter = text.char_indices().peekable();
    while let Some((index, ch)) = iter.next() {
        let boundary = matches!(ch, '。' | '！' | '？' | '!' | '?' | '\n')
            || (ch == '.'
                && iter
                    .peek()
                    .map(|(_, next)| next.is_whitespace())
                    .unwrap_or(true));
        if boundary {
            let end = index + ch.len_utf8();
            let sentence = text[start..end].trim();
            if !sentence.is_empty() {
                out.push(sentence);
            }
            start = end;
        }
    }
    if start < text.len() {
        let sentence = text[start..].trim();
        if !sentence.is_empty() {
            out.push(sentence);
        }
    }
    out
}

fn find_excerpt(text: &str, find: &str) -> (String, bool) {
    let terms = find_terms(find);
    if terms.is_empty() {
        return (truncate_chars(text, MAX_PAGE_EXCERPT_CHARS), true);
    }
    let sentences = sentences(text);
    let mut matched_indices = Vec::new();
    let mut partial_matches: Vec<(usize, usize)> = Vec::new();
    for (index, sentence) in sentences.iter().enumerate() {
        let lower = sentence.to_ascii_lowercase();
        let hits = terms
            .iter()
            .filter(|term| lower.contains(term.as_str()))
            .count();
        if hits == terms.len() {
            matched_indices.push(index);
        } else if hits > 0 {
            partial_matches.push((hits, index));
        }
    }
    let matched = !matched_indices.is_empty();
    if !matched {
        // 多个关键词很少出现在同一句；退而返回命中词最多的句子，避免整页只剩开头片段。
        partial_matches
            .sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        matched_indices = partial_matches
            .into_iter()
            .take(MAX_FIND_SENTENCES)
            .map(|(_, index)| index)
            .collect();
    }
    if matched_indices.is_empty() {
        return (truncate_chars(text, MAX_PAGE_EXCERPT_CHARS), false);
    }
    let mut picked: Vec<usize> = Vec::new();
    for index in matched_indices {
        let last = sentences.len().saturating_sub(1);
        for neighbor in index.saturating_sub(1)..=(index + 1).min(last) {
            if !picked.contains(&neighbor) {
                picked.push(neighbor);
            }
        }
        if picked.len() >= MAX_FIND_SENTENCES {
            break;
        }
    }
    picked.sort_unstable();
    picked.truncate(MAX_FIND_SENTENCES);
    let mut out = String::new();
    for index in picked {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(sentences[index]);
    }
    (truncate_chars(&out, MAX_FIND_EXCERPT_CHARS), matched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    fn public_resolver() -> impl Fn(&str, u16) -> Result<Vec<IpAddr>, PageError> {
        |_host, _port| Ok(vec!["93.184.216.34".parse().unwrap()])
    }

    #[test]
    fn parses_doh_addresses_and_rejects_error_status() {
        let body = br#"{"Status":0,"Answer":[
            {"name":"example.com.","type":1,"TTL":60,"data":"93.184.216.34"},
            {"name":"example.com.","type":28,"TTL":60,"data":"2606:2800:220:1:248:1893:25c8:1946"}
        ]}"#;
        assert_eq!(
            parse_doh_addresses(body, 1).unwrap(),
            vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))]
        );
        assert_eq!(parse_doh_addresses(body, 28).unwrap().len(), 1);
        assert!(parse_doh_addresses(br#"{"Status":3}"#, 1).is_err());
        assert!(parse_doh_addresses(b"oops", 1).is_err());
        assert!(
            parse_doh_addresses(br#"{"Status":0,"Answer":[{"type":1,"data":"not-ip"}]}"#, 1)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn encodes_doh_query_values() {
        assert_eq!(encode_query_value("example.com"), "example.com");
        assert_eq!(encode_query_value("a b"), "a%20b");
    }

    fn html_page(body: &str) -> FetchedPage {
        FetchedPage {
            status: 200,
            location: None,
            content_type: Some("text/html; charset=utf-8".to_string()),
            body: body.as_bytes().to_vec(),
        }
    }

    fn fetch_ok(
        body: &str,
    ) -> impl Fn(&HttpUrl, &AtomicBool, Instant) -> Result<FetchedPage, PageError> + Sync {
        let body = body.to_string();
        move |_url, _cancel, _deadline| Ok(html_page(&body))
    }

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(20)
    }

    #[test]
    fn extracts_article_title_date_and_text() {
        let body = r#"<html><head><title>示例标题 - 站点</title><meta property="article:published_time" content="2026-12-23T10:00:00Z"></head><body><nav>导航栏文字</nav><article><h1>正文标题</h1><p>这是第一段正文，包含足够多的文字以便被识别为文章主体内容。</p><p>第二段提到 Skydive 的发布细节，以及更多用于测试的中文内容，确保长度超过八十字。</p><script>var secret = 1;</script></article><footer>页脚</footer></body></html>"#;
        let cancel = AtomicBool::new(false);
        let result = read_page_with(
            "https://example.com/news",
            None,
            &cancel,
            deadline(),
            &fetch_ok(body),
            &public_resolver(),
        )
        .unwrap();
        assert_eq!(result.title, "示例标题 - 站点");
        assert_eq!(result.site, "example.com");
        assert_eq!(result.url, "https://example.com/news");
        assert_eq!(result.published, "2026-12-23");
        assert!(result.excerpt.contains("这是第一段正文"));
        assert!(result.excerpt.contains("Skydive 的发布细节"));
        assert!(!result.excerpt.contains("导航栏文字"));
        assert!(!result.excerpt.contains("页脚"));
        assert!(!result.excerpt.contains("var secret"));
        assert!(result.matched);
        assert!(!result.cached);
    }

    #[test]
    fn extracts_meta_title_and_entities() {
        let body = r#"<html><head><meta name="og:title" content="Meta &amp; 标题"></head><body><main><p>段落一 &lt;tag&gt; &#x4E2D;&#25991; &nbsp; 结束。</p><p>段落二。</p></main></body></html>"#;
        let cancel = AtomicBool::new(false);
        let result = read_page_with(
            "https://www.example.com/a#frag",
            None,
            &cancel,
            deadline(),
            &fetch_ok(body),
            &public_resolver(),
        )
        .unwrap();
        assert_eq!(result.title, "Meta & 标题");
        assert_eq!(result.site, "example.com");
        assert_eq!(result.url, "https://www.example.com/a");
        assert!(result.excerpt.contains("段落一 <tag> 中文 结束。"));
        assert!(result.excerpt.contains("段落二。"));
    }

    #[test]
    fn rejects_private_and_local_urls_without_fetching() {
        let cancel = AtomicBool::new(false);
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let fetcher = move |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(html_page("<html><body>ok</body></html>"))
        };
        for url in [
            "http://127.0.0.1/",
            "http://10.0.0.1/",
            "http://192.168.1.1/",
            "http://[::1]/",
            "http://localhost/",
            "http://foo.local/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::ffff:127.0.0.1]/",
            "http://example.com/",
        ] {
            let resolver = |host: &str, _port: u16| -> Result<Vec<IpAddr>, PageError> {
                if host == "example.com" {
                    Ok(vec!["10.0.0.5".parse().unwrap()])
                } else {
                    Ok(vec!["93.184.216.34".parse().unwrap()])
                }
            };
            let error =
                read_page_with(url, None, &cancel, deadline(), &fetcher, &resolver).unwrap_err();
            assert_eq!(error.kind, PageErrorKind::Blocked, "{url}");
        }
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn rejects_bad_urls_and_userinfo() {
        let cancel = AtomicBool::new(false);
        for url in [
            "",
            "file:///c:/windows/win.ini",
            "ftp://example.com/file",
            "http://user:pass@example.com/",
            "not a url",
        ] {
            let error = read_page_with(
                url,
                None,
                &cancel,
                deadline(),
                &fetch_ok("<html></html>"),
                &public_resolver(),
            )
            .unwrap_err();
            assert_eq!(error.kind, PageErrorKind::BadUrl, "{url}");
        }
    }

    #[test]
    fn blocks_redirect_to_private_host_and_follows_public_relative_redirect() {
        let cancel = AtomicBool::new(false);
        let redirect = FetchedPage {
            status: 302,
            location: Some("http://127.0.0.1/admin".to_string()),
            content_type: Some("text/html".to_string()),
            body: Vec::new(),
        };
        let count = AtomicUsize::new(0);
        let fetcher = |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(FetchedPage {
                status: redirect.status,
                location: redirect.location.clone(),
                content_type: redirect.content_type.clone(),
                body: redirect.body.clone(),
            })
        };
        let error = read_page_with(
            "https://example.com/start",
            None,
            &cancel,
            deadline(),
            &fetcher,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Blocked);
        assert_eq!(count.load(Ordering::Relaxed), 1);

        let relative = |url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            if url.path == "/start" {
                Ok(FetchedPage {
                    status: 301,
                    location: Some("/final".to_string()),
                    content_type: None,
                    body: Vec::new(),
                })
            } else {
                Ok(html_page("<html><body><article><p>最终页面的正文内容，这里故意写得更长一些以通过最小区分阈值。</p></article></body></html>"))
            }
        };
        let result = read_page_with(
            "https://example.com/start",
            None,
            &cancel,
            deadline(),
            &relative,
            &public_resolver(),
        )
        .unwrap();
        assert_eq!(result.url, "https://example.com/final");
    }

    #[test]
    fn rejects_redirect_loops() {
        let cancel = AtomicBool::new(false);
        let count = AtomicUsize::new(0);
        let fetcher = |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(FetchedPage {
                status: 302,
                location: Some("/loop".to_string()),
                content_type: None,
                body: Vec::new(),
            })
        };
        let error = read_page_with(
            "https://example.com/loop",
            None,
            &cancel,
            deadline(),
            &fetcher,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Redirect);
        assert_eq!(count.load(Ordering::Relaxed), MAX_REDIRECTS + 1);
    }

    #[test]
    fn rejects_pdf_and_non_text_content() {
        let cancel = AtomicBool::new(false);
        let pdf = |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            Ok(FetchedPage {
                status: 200,
                location: None,
                content_type: Some("application/pdf".to_string()),
                body: b"%PDF-1.7".to_vec(),
            })
        };
        let error = read_page_with(
            "https://example.com/a.pdf",
            None,
            &cancel,
            deadline(),
            &pdf,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Unsupported);

        let json = |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            Ok(FetchedPage {
                status: 200,
                location: None,
                content_type: Some("application/json".to_string()),
                body: b"{\"a\":1}".to_vec(),
            })
        };
        let error = read_page_with(
            "https://example.com/api",
            None,
            &cancel,
            deadline(),
            &json,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Unsupported);
    }

    #[test]
    fn limits_response_body_size() {
        assert!(check_body_size(MAX_PAGE_RESPONSE_BYTES - 1, 1).is_ok());
        assert_eq!(
            check_body_size(MAX_PAGE_RESPONSE_BYTES, 1)
                .unwrap_err()
                .kind,
            PageErrorKind::TooLarge
        );
    }

    #[test]
    fn stops_on_cancel_and_deadline() {
        let cancel = AtomicBool::new(true);
        let count = AtomicUsize::new(0);
        let fetcher = |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(html_page("<html><body>ok</body></html>"))
        };
        let error = read_page_with(
            "https://example.com/",
            None,
            &cancel,
            deadline(),
            &fetcher,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Cancelled);
        assert_eq!(count.load(Ordering::Relaxed), 0);

        let cancel = AtomicBool::new(false);
        let expired = Instant::now() - Duration::from_secs(1);
        let error = read_page_with(
            "https://example.com/",
            None,
            &cancel,
            expired,
            &fetcher,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Timeout);
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn slow_fetch_that_overruns_deadline_is_reported_as_timeout() {
        let cancel = AtomicBool::new(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let fetcher = move |_url: &HttpUrl, _cancel: &AtomicBool, _deadline: Instant| {
            counter.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(150));
            Ok(html_page(
                "<html><body><article><p>较慢的正文响应，已经超过调用方给的截止时间，仍然必须判为超时而不是成功。</p></article></body></html>",
            ))
        };
        let error = read_page_with(
            "https://example.com/slow-fetch",
            None,
            &cancel,
            Instant::now() + Duration::from_millis(80),
            &fetcher,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Timeout);
        assert_eq!(error.reason, "deadline");
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn slow_resolver_overrun_still_calls_fetch_then_deadline_times_out() {
        let cancel = AtomicBool::new(false);
        let resolver = |_host: &str, _port: u16| {
            std::thread::sleep(Duration::from_millis(350));
            Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let fetcher = move |_url: &HttpUrl, _cancel: &AtomicBool, _deadline: Instant| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(html_page(
                "<html><body><article><p>解析已经超过截止时间，随后取回也必须被判定为超时；这里记录解析阶段本身不受 deadline 约束。正文继续补足字数。</p></article></body></html>",
            ))
        };
        let error = read_page_with(
            "https://example.com/slow-resolve",
            None,
            &cancel,
            Instant::now() + Duration::from_millis(250),
            &fetcher,
            &resolver,
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Timeout);
        assert_eq!(error.reason, "deadline");
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn stops_when_cancelled_inside_fetch() {
        let cancel = AtomicBool::new(false);
        let fetcher = |_url: &HttpUrl, cancel: &AtomicBool, _deadline| {
            cancel.store(true, Ordering::Relaxed);
            Ok(html_page("<html><body>ok</body></html>"))
        };
        let error = read_page_with(
            "https://example.com/",
            None,
            &cancel,
            deadline(),
            &fetcher,
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Cancelled);
    }

    #[test]
    fn find_returns_matching_sentence_and_fallback() {
        let text =
            "第一段介绍背景。第二段说明发布日期是 2026-12-23。第三段补充细节。第四段是结尾。";
        let (excerpt, matched) = find_excerpt(text, "发布日期");
        assert!(matched);
        assert!(excerpt.contains("发布日期是 2026-12-23"));
        assert!(excerpt.contains("第一段") || excerpt.contains("第三段"));
        let (fallback, matched) = find_excerpt(text, "不存在的关键词");
        assert!(!matched);
        assert!(fallback.starts_with("第一段"));
    }

    #[test]
    fn find_falls_back_to_partial_sentences_and_longer_excerpt() {
        let text = "第一段说明 WAL 模式。第二段讲配置。第三段说明条件与限制。第四段是结尾。";
        let (partial, matched) = find_excerpt(text, "WAL 条件");
        assert!(!matched);
        assert!(partial.contains("WAL 模式"));
        assert!(partial.contains("条件与限制"));
        let long = "字".repeat(700);
        let (full, matched) = find_excerpt(&long, "不存在的关键词");
        assert!(!matched);
        assert_eq!(full.chars().count(), 700);
    }

    #[test]
    fn find_excerpt_can_be_much_shorter_than_the_main_text() {
        let filler = format!("{}。", "背景信息".repeat(40));
        let text = format!(
            "{filler}{filler}{filler}紧邻上一句。官方公告原文：This stabilizes the 2024 edition as well. 紧邻下一句。{filler}{filler}{filler}"
        );
        let (excerpt, matched) = find_excerpt(&text, "2024 edition");
        assert!(matched);
        assert!(excerpt.contains("stabilizes the 2024 edition"));
        assert!(excerpt.chars().count() < 80);
        assert!(text.chars().count() > 80);
    }

    #[test]
    fn cache_hits_ttl_and_lru() {
        clear_cache();
        let cancel = AtomicBool::new(false);
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let fetcher = move |_url: &HttpUrl, _cancel: &AtomicBool, _deadline| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(html_page("<html><body><article><p>缓存正文内容，长度超过八十个字符以便识别为文章主体，重复读取时不应该再次访问网络。这里继续补充更多中文文字以达到最小长度要求。</p></article></body></html>"))
        };
        let first = read_page_with(
            "https://example.com/cache",
            None,
            &cancel,
            deadline(),
            &fetcher,
            &public_resolver(),
        )
        .unwrap();
        assert!(!first.cached);
        let second = read_page_with(
            "https://example.com/cache",
            Some("缓存"),
            &cancel,
            deadline(),
            &fetcher,
            &public_resolver(),
        )
        .unwrap();
        assert!(second.cached);
        assert_eq!(second.find.as_deref(), Some("缓存"));
        assert_eq!(count.load(Ordering::Relaxed), 1);

        let base = Instant::now();
        let mut cache = PageCache::new(Duration::from_secs(60), 2);
        let page = ExtractedPage {
            title: "t".to_string(),
            site: "s".to_string(),
            url: "u".to_string(),
            published: String::new(),
            text: "x".to_string(),
        };
        cache.insert("a".to_string(), page.clone(), base);
        cache.insert("b".to_string(), page.clone(), base);
        assert!(cache.get("a", base + Duration::from_secs(10)).is_some());
        cache.insert(
            "c".to_string(),
            page.clone(),
            base + Duration::from_secs(20),
        );
        assert!(cache.get("b", base + Duration::from_secs(21)).is_none());
        assert!(cache.get("a", base + Duration::from_secs(21)).is_some());
        assert!(cache.get("c", base + Duration::from_secs(21)).is_some());
        assert!(cache.get("a", base + Duration::from_secs(61)).is_none());
    }

    #[test]
    fn extract_failure_degrades() {
        let cancel = AtomicBool::new(false);
        let error = read_page_with(
            "https://example.com/empty",
            None,
            &cancel,
            deadline(),
            &fetch_ok("<html><body><script>var x = 1;</script></body></html>"),
            &public_resolver(),
        )
        .unwrap_err();
        assert_eq!(error.kind, PageErrorKind::Extract);
    }

    #[test]
    fn private_ip_classification() {
        let cases = [
            ("127.0.0.1", false),
            ("10.1.2.3", false),
            ("172.20.1.1", false),
            ("192.168.0.1", false),
            ("100.64.0.1", false),
            ("169.254.169.254", false),
            ("0.0.0.0", false),
            ("224.0.0.1", false),
            ("93.184.216.34", true),
            ("::1", false),
            ("fc00::1", false),
            ("fe80::1", false),
            ("ff02::1", false),
            ("2001:db8::1", false),
            ("::ffff:10.0.0.1", false),
            ("::ffff:93.184.216.34", true),
            ("2606:2800:220:1:248:1893:25c8:1946", true),
        ];
        for (ip, expected) in cases {
            assert_eq!(is_public_ip(ip.parse().unwrap()), expected, "{ip}");
        }
    }
}
