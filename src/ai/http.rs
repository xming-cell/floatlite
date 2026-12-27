//! WinHTTP 流式请求：响应头/错误分类/超时；SSE 解码交给 `ai::sse`。
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use windows::core::PCWSTR;
use windows::Win32::Foundation::GetLastError;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts, ERROR_WINHTTP_CANNOT_CONNECT,
    ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_INVALID_SERVER_RESPONSE,
    ERROR_WINHTTP_NAME_NOT_RESOLVED, ERROR_WINHTTP_OPERATION_CANCELLED,
    ERROR_WINHTTP_SECURE_FAILURE, ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_CONTENT_TYPE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_RETRY_AFTER, WINHTTP_QUERY_STATUS_CODE,
};

use super::config::HttpUrl;

const HEADER_BUFFER_CHARS: usize = 128;
const READ_BUFFER_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct HttpTimeouts {
    pub(crate) resolve_ms: i32,
    pub(crate) connect_ms: i32,
    pub(crate) send_ms: i32,
    pub(crate) receive_ms: i32,
}

impl Default for HttpTimeouts {
    fn default() -> Self {
        Self {
            resolve_ms: 15_000,
            connect_ms: 15_000,
            send_ms: 30_000,
            receive_ms: 60_000,
        }
    }
}

/// 一次 HTTP 请求的墙钟分段（只用于诊断日志，不改变超时/请求语义）。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct HttpTiming {
    /// WinHttpSendRequest 返回耗时（含解析代理、建连、TLS、发送）。
    pub(crate) send_ms: u64,
    /// WinHttpReceiveResponse 等待响应头耗时。
    pub(crate) headers_ms: u64,
    /// 读完响应体耗时（含 WinHttpQueryDataAvailable/ReadData）。
    pub(crate) body_ms: u64,
    pub(crate) body_bytes: u64,
}

type ChunkCallback<'a> = dyn FnMut(&ResponseHead, &[u8]) -> Result<(), HttpError> + 'a;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HttpErrorKind {
    Cancelled,
    Timeout,
    CannotConnect,
    ConnectionError,
    Tls,
    TooLarge,
    WinHttp(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpError {
    pub(crate) kind: HttpErrorKind,
    pub(crate) code: Option<u32>,
}

impl HttpError {
    fn new(kind: HttpErrorKind, code: Option<u32>) -> Self {
        Self { kind, code }
    }

    pub(crate) fn cancelled() -> Self {
        Self::new(
            HttpErrorKind::Cancelled,
            Some(ERROR_WINHTTP_OPERATION_CANCELLED),
        )
    }

    pub(crate) fn too_large() -> Self {
        Self::new(HttpErrorKind::TooLarge, None)
    }

    pub(crate) fn timeout() -> Self {
        Self::new(HttpErrorKind::Timeout, None)
    }

    fn from_thread() -> Self {
        let code = unsafe { GetLastError() }.0;
        Self::from_code(code)
    }

    fn from_windows(err: &windows::core::Error) -> Self {
        let hresult = err.code().0 as u32;
        let code = if hresult & 0xFFFF_0000 == 0x8007_0000 {
            hresult & 0xFFFF
        } else {
            hresult
        };
        Self::from_code(code)
    }

    fn from_code(code: u32) -> Self {
        let kind = match code {
            ERROR_WINHTTP_OPERATION_CANCELLED => HttpErrorKind::Cancelled,
            ERROR_WINHTTP_TIMEOUT => HttpErrorKind::Timeout,
            ERROR_WINHTTP_CANNOT_CONNECT | ERROR_WINHTTP_NAME_NOT_RESOLVED => {
                HttpErrorKind::CannotConnect
            }
            ERROR_WINHTTP_CONNECTION_ERROR | ERROR_WINHTTP_INVALID_SERVER_RESPONSE => {
                HttpErrorKind::ConnectionError
            }
            ERROR_WINHTTP_SECURE_FAILURE => HttpErrorKind::Tls,
            other => HttpErrorKind::WinHttp(other),
        };
        Self::new(kind, Some(code))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResponseHead {
    pub(crate) status: u16,
    pub(crate) retry_after_seconds: Option<u64>,
    pub(crate) https: bool,
    /// 3xx 时的 `Location` 头（未做相对地址解析）。
    pub(crate) location: Option<String>,
    /// 响应 `Content-Type` 头（含 charset 参数）。
    pub(crate) content_type: Option<String>,
}

/// 响应头重定向策略。
///
/// AI 对话请求带 `Authorization`，必须保持 `Never` 以免凭据被转发到其它主机；
/// 联网搜索不带凭据，且 Bing 会 302 到 `cn.bing.com`，需要 `Follow`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RedirectPolicy {
    Never,
    Follow,
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 发送一个 HTTP(S) 请求，并在读取响应体时逐块回调。
///
/// - `redirect` 决定是否跟随 3xx；带 `Authorization` 的 AI 请求必须传
///   [`RedirectPolicy::Never`]，以免凭据被转发到其它主机。
/// - 使用系统自动代理（IE/系统设置）。
/// - `cancel` 在每个网络读取边界检查；Windows 阻塞调用最多等待接收超时。
// 8 个参数都是一次请求的独立维度（方法 / 地址 / 头 / 体 / 超时 / 重定向 / 取消 / 流式回调），
// 合成结构体只会把同样的字段换个地方写，故显式放行 clippy 的参数数量上限。
#[allow(clippy::too_many_arguments)]
pub(crate) fn request(
    method: &str,
    url: &HttpUrl,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeouts: HttpTimeouts,
    redirect: RedirectPolicy,
    cancel: &AtomicBool,
    mut on_chunk: impl FnMut(&ResponseHead, &[u8]) -> Result<(), HttpError>,
) -> Result<ResponseHead, HttpError> {
    let mut timing = HttpTiming::default();
    request_inner(
        method,
        url,
        headers,
        body,
        timeouts,
        redirect,
        cancel,
        &mut on_chunk,
        &mut timing,
    )
}

/// 与 `request` 相同，另带分阶段墙钟耗时；只给 read_page 的诊断日志用。
#[allow(clippy::too_many_arguments)]
pub(crate) fn request_timed(
    method: &str,
    url: &HttpUrl,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeouts: HttpTimeouts,
    redirect: RedirectPolicy,
    cancel: &AtomicBool,
    mut on_chunk: impl FnMut(&ResponseHead, &[u8]) -> Result<(), HttpError>,
    timing: &mut HttpTiming,
) -> Result<ResponseHead, HttpError> {
    *timing = HttpTiming::default();
    request_inner(
        method,
        url,
        headers,
        body,
        timeouts,
        redirect,
        cancel,
        &mut on_chunk,
        timing,
    )
}

#[allow(clippy::too_many_arguments)]
fn request_inner(
    method: &str,
    url: &HttpUrl,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeouts: HttpTimeouts,
    redirect: RedirectPolicy,
    cancel: &AtomicBool,
    on_chunk: &mut ChunkCallback<'_>,
    timing: &mut HttpTiming,
) -> Result<ResponseHead, HttpError> {
    if body.map_or(0, |b| b.len()) > u32::MAX as usize {
        return Err(HttpError::too_large());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(HttpError::cancelled());
    }

    let agent = wide("FloatLite/0.4");
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err(HttpError::from_thread());
    }
    let session = Handle(session);
    unsafe {
        WinHttpSetTimeouts(
            session.0,
            timeouts.resolve_ms,
            timeouts.connect_ms,
            timeouts.send_ms,
            timeouts.receive_ms,
        )
    }
    .map_err(|err| HttpError::from_windows(&err))?;

    let host = wide(&url.host);
    let connection = unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), url.port, 0) };
    if connection.is_null() {
        return Err(HttpError::from_thread());
    }
    let connection = Handle(connection);

    let verb = wide(method);
    let path = wide(&url.path);
    let flags = if url.secure {
        windows::Win32::Networking::WinHttp::WINHTTP_FLAG_SECURE
    } else {
        WINHTTP_OPEN_REQUEST_FLAGS(0)
    };
    let request = unsafe {
        WinHttpOpenRequest(
            connection.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    };
    if request.is_null() {
        return Err(HttpError::from_thread());
    }
    let request = Handle(request);

    let redirect = match redirect {
        RedirectPolicy::Never => WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes(),
        RedirectPolicy::Follow => WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS.to_ne_bytes(),
    };
    unsafe {
        WinHttpSetOption(
            Some(request.0 as *const c_void),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&redirect),
        )
    }
    .map_err(|err| HttpError::from_windows(&err))?;

    let mut header_text = String::new();
    for (name, value) in headers {
        header_text.push_str(name);
        header_text.push_str(": ");
        header_text.push_str(value);
        header_text.push_str("\r\n");
    }
    // WinHttpSendRequest 以显式长度接收头部；不要把结尾 NUL 计入长度。
    let mut header_wide: Vec<u16> = header_text.encode_utf16().collect();
    header_text.clear();

    if cancel.load(Ordering::Relaxed) {
        header_wide.fill(0);
        return Err(HttpError::cancelled());
    }
    let body_ptr = body.map(|b| b.as_ptr() as *const c_void);
    let body_len = body.map_or(0, |b| b.len()) as u32;
    let send_started = Instant::now();
    let send_result = unsafe {
        WinHttpSendRequest(
            request.0,
            if header_wide.is_empty() {
                None
            } else {
                Some(&header_wide)
            },
            body_ptr,
            body_len,
            body_len,
            0,
        )
    };
    let send_ms = send_started.elapsed().as_millis() as u64;
    timing.send_ms = send_ms;
    header_wide.fill(0);
    send_result.map_err(|err| HttpError::from_windows(&err))?;

    let headers_started = Instant::now();
    let headers_result = unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) };
    timing.headers_ms = headers_started.elapsed().as_millis() as u64;
    headers_result.map_err(|err| HttpError::from_windows(&err))?;

    let mut status: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
    }
    .map_err(|err| HttpError::from_windows(&err))?;
    let status = u16::try_from(status).unwrap_or(0);

    let mut retry_after = [0u16; HEADER_BUFFER_CHARS];
    let mut retry_len = (retry_after.len() * std::mem::size_of::<u16>()) as u32;
    let retry_ok = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_RETRY_AFTER,
            PCWSTR::null(),
            Some(retry_after.as_mut_ptr() as *mut c_void),
            &mut retry_len,
            std::ptr::null_mut(),
        )
    }
    .is_ok();
    let retry_after_seconds = if retry_ok {
        parse_retry_after(&retry_after, retry_len as usize)
    } else {
        None
    };
    let head = ResponseHead {
        status,
        retry_after_seconds,
        https: url.secure,
        location: if (300..400).contains(&status) {
            query_header_text(request.0, WINHTTP_QUERY_LOCATION)
        } else {
            None
        },
        content_type: query_header_text(request.0, WINHTTP_QUERY_CONTENT_TYPE),
    };

    let mut buffer = vec![0u8; READ_BUFFER_BYTES];
    let body_started = Instant::now();
    let mut body_bytes: u64 = 0;
    let body_result = (|| -> Result<(), HttpError> {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(HttpError::cancelled());
            }
            let mut available: u32 = 0;
            unsafe { WinHttpQueryDataAvailable(request.0, &mut available) }
                .map_err(|err| HttpError::from_windows(&err))?;
            if available == 0 {
                break;
            }
            let want = available.min(buffer.len() as u32);
            let mut read: u32 = 0;
            unsafe {
                WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr() as *mut c_void,
                    want,
                    &mut read,
                )
            }
            .map_err(|err| HttpError::from_windows(&err))?;
            if read == 0 {
                break;
            }
            body_bytes = body_bytes.saturating_add(read as u64);
            if cancel.load(Ordering::Relaxed) {
                return Err(HttpError::cancelled());
            }
            on_chunk(&head, &buffer[..read as usize])?;
        }
        Ok(())
    })();
    timing.body_ms = body_started.elapsed().as_millis() as u64;
    timing.body_bytes = body_bytes;
    body_result?;
    Ok(head)
}

/// 读取一个文本响应头（最多 512 个 UTF-16 单元）；缺失或非 UTF-16 时返回 None。
fn query_header_text(request: *mut c_void, flag: u32) -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut len = (buffer.len() * std::mem::size_of::<u16>()) as u32;
    unsafe {
        WinHttpQueryHeaders(
            request,
            flag,
            PCWSTR::null(),
            Some(buffer.as_mut_ptr() as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    let chars = (len as usize) / std::mem::size_of::<u16>();
    let text: String = buffer
        .iter()
        .take(chars)
        .take_while(|c| **c != 0)
        .map(|c| char::from_u32(*c as u32).unwrap_or(' '))
        .collect();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn parse_retry_after(buffer: &[u16], bytes: usize) -> Option<u64> {
    let chars = bytes / std::mem::size_of::<u16>();
    let text: String = buffer
        .iter()
        .take(chars)
        .take_while(|c| **c != 0)
        .map(|c| char::from_u32(*c as u32).unwrap_or(' '))
        .collect();
    let trimmed = text.trim();
    trimmed.parse::<u64>().ok().map(|secs| secs.min(3600))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::time::Duration;

    #[derive(Debug)]
    struct MockServer {
        port: u16,
        received: Arc<std::sync::Mutex<String>>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl MockServer {
        fn start(status: &'static str, headers: &'static str, body: &'static str) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let received = Arc::new(std::sync::Mutex::new(String::new()));
            let sink = received.clone();
            let handle = std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut request = Vec::new();
                    let mut chunk = [0u8; 1024];
                    loop {
                        let n = match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        request.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&request);
                        if let Some(pos) = text.find("\r\n\r\n") {
                            let length = text
                                .lines()
                                .find_map(|line| {
                                    line.strip_prefix("Content-Length: ")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            if request.len() >= pos + 4 + length {
                                break;
                            }
                        }
                    }
                    *sink.lock().unwrap() = String::from_utf8_lossy(&request).into_owned();
                    let response = format!(
                        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                }
            });
            Self {
                port,
                received,
                handle: Some(handle),
            }
        }

        fn url(&self, path: &str) -> HttpUrl {
            HttpUrl {
                secure: false,
                host: "127.0.0.1".to_string(),
                port: self.port,
                path: path.to_string(),
            }
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            // 客户端可能根本没连上；主动连接一次让 accept 返回，避免测试线程悬挂。
            let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    #[test]
    fn posts_headers_and_body_and_streams_response() {
        let server = MockServer::start(
            "200 OK",
            "Content-Type: text/event-stream\r\n",
            "data: one\n\ndata: two\n\n",
        );
        let cancel = AtomicBool::new(false);
        let mut chunks = Vec::new();
        let head = request(
            "POST",
            &server.url("/v1/chat/completions"),
            &[
                ("Content-Type", "application/json"),
                ("Accept", "text/event-stream"),
                ("Authorization", "Bearer test-key"),
            ],
            Some(br#"{"stream":true}"#),
            HttpTimeouts::default(),
            RedirectPolicy::Never,
            &cancel,
            |head, chunk| {
                assert_eq!(head.status, 200);
                chunks.extend_from_slice(chunk);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(head.status, 200);
        assert!(!head.https);
        assert_eq!(
            String::from_utf8(chunks).unwrap(),
            "data: one\n\ndata: two\n\n"
        );
        let request = server.received.lock().unwrap().clone();
        assert!(
            request.starts_with("POST /v1/chat/completions HTTP/1.1"),
            "{request}"
        );
        assert!(
            request.contains("Authorization: Bearer test-key"),
            "{request}"
        );
        assert!(request.contains("Content-Length: 15"), "{request}");
        assert!(request.contains("{\"stream\":true}"), "{request}");
    }

    #[test]
    fn reports_http_status_and_retry_after() {
        let server = MockServer::start(
            "429 Too Many Requests",
            "Retry-After: 7\r\n",
            r#"{"error":{"message":"slow down"}}"#,
        );
        let cancel = AtomicBool::new(false);
        let mut body = Vec::new();
        let head = request(
            "GET",
            &server.url("/models"),
            &[("Authorization", "Bearer k")],
            None,
            HttpTimeouts::default(),
            RedirectPolicy::Never,
            &cancel,
            |_, chunk| {
                body.extend_from_slice(chunk);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(head.status, 429);
        assert_eq!(head.retry_after_seconds, Some(7));
        assert_eq!(
            String::from_utf8(body).unwrap(),
            r#"{"error":{"message":"slow down"}}"#
        );
    }

    #[test]
    fn maps_connection_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let url = HttpUrl {
            secure: false,
            host: "127.0.0.1".to_string(),
            port,
            path: "/models".to_string(),
        };
        let cancel = AtomicBool::new(false);
        let err = request(
            "GET",
            &url,
            &[],
            None,
            HttpTimeouts {
                resolve_ms: 1000,
                connect_ms: 1000,
                send_ms: 1000,
                receive_ms: 1000,
            },
            RedirectPolicy::Never,
            &cancel,
            |_, _| Ok(()),
        )
        .unwrap_err();
        assert!(
            matches!(
                err.kind,
                HttpErrorKind::CannotConnect | HttpErrorKind::ConnectionError
            ),
            "{err:?}"
        );
    }

    #[test]
    fn cancelled_before_request_is_cancelled() {
        let cancel = AtomicBool::new(true);
        let url = HttpUrl {
            secure: false,
            host: "127.0.0.1".to_string(),
            port: 1,
            path: "/".to_string(),
        };
        let err = request(
            "GET",
            &url,
            &[],
            None,
            HttpTimeouts::default(),
            RedirectPolicy::Never,
            &cancel,
            |_, _| Ok(()),
        )
        .unwrap_err();
        assert_eq!(err.kind, HttpErrorKind::Cancelled);
    }
}
