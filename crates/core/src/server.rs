//! The loopback media server.
//!
//! `http://127.0.0.1:<port>/raw/<name>?path=<abs>&t=<token>` streams a file with
//! HTTP Range support (206, `Accept-Ranges`, `Content-Range`), the right content
//! type and `Content-Disposition: inline; filename=…`; `/thumb?path=&size=&t=` and
//! `/cover?path=&t=` answer PNG / image bytes; `/text/<name>?path=&t=[&enc=][&max=]`
//! answers the file's text as UTF-8 whatever it was written in ([`crate::text`]), with
//! `X-Ewe-Encoding` / `X-Ewe-Encoding-Confident` / `X-Ewe-Truncated`;
//! `/picture/<name>?path=&t=` answers a JPEG of a HEIC/HEIF ([`crate::picture`]);
//! `/app-icon?path=&t=` the icon embedded in an eep card or an app's folder
//! ([`crate::eep`]).
//! Every route needs the per-run token
//! or it is 403; only regular files are served. The port is random, the token is
//! 32 random bytes in hex, both handed to the webview through `media_server`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::thumbs::Thumbs;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaServerInfo {
    pub port: u16,
    pub token: String,
}

struct Shared {
    token: String,
    thumbs: Thumbs,
    /// converted HEIC copies (`$XDG_CACHE_HOME/ewe-apps/pictures`)
    pictures: PathBuf,
    /// at most two HEIC conversions at once (a folder of phone pictures, ← → prefetch)
    convert: tokio::sync::Semaphore,
}

impl Shared {
    fn new(token: String, thumbs: Thumbs) -> Shared {
        Shared {
            token,
            pictures: crate::picture::root_beside(thumbs.root()),
            thumbs,
            convert: tokio::sync::Semaphore::new(2),
        }
    }
}

/// How much of a file `/text` reads when the page does not say: the text views' 2 MB.
pub const TEXT_MAX_DEFAULT: u64 = 2 * 1024 * 1024;
/// The most `/text` reads at all.
pub const TEXT_MAX_LIMIT: u64 = 32 * 1024 * 1024;

pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("os randomness");
    hex::encode(bytes)
}

/// Constant-time token comparison.
pub fn token_ok(expected: &str, given: Option<&str>) -> bool {
    let Some(given) = given else { return false };
    let a = expected.as_bytes();
    let b = given.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// What a `Range` header asks for, against a file of `len` bytes.
#[derive(Debug, PartialEq, Eq)]
pub enum Range {
    /// no (usable) Range header: the whole file, 200
    Full,
    /// `start..=end`, 206
    Partial { start: u64, end: u64 },
    /// 416
    Unsatisfiable,
}

/// Parse `bytes=a-b`, `bytes=a-`, `bytes=-n`. Several ranges or another unit mean
/// the whole file (allowed by RFC 9110); an empty file is only satisfiable whole.
pub fn parse_range(header: Option<&str>, len: u64) -> Range {
    let Some(h) = header else { return Range::Full };
    let Some(spec) = h.trim().strip_prefix("bytes=") else {
        return Range::Full;
    };
    if spec.contains(',') {
        return Range::Full;
    }
    let Some((a, b)) = spec.split_once('-') else {
        return Range::Full;
    };
    let (a, b) = (a.trim(), b.trim());
    if len == 0 {
        return Range::Unsatisfiable;
    }
    if a.is_empty() {
        // suffix: the last n bytes
        let Ok(n) = b.parse::<u64>() else {
            return Range::Full;
        };
        if n == 0 {
            return Range::Unsatisfiable;
        }
        let n = n.min(len);
        return Range::Partial {
            start: len - n,
            end: len - 1,
        };
    }
    let Ok(start) = a.parse::<u64>() else {
        return Range::Full;
    };
    if start >= len {
        return Range::Unsatisfiable;
    }
    let end = if b.is_empty() {
        len - 1
    } else {
        match b.parse::<u64>() {
            Ok(e) if e >= start => e.min(len - 1),
            _ => return Range::Full,
        }
    };
    Range::Partial { start, end }
}

/// Content type for a file name; audio and video containers that `mime_guess`
/// leaves generic get their media type so `<video>` and `<audio>` accept them.
pub fn content_type(name: &str) -> String {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let fixed = match ext.as_str() {
        "mkv" => Some("video/x-matroska"),
        "mka" => Some("audio/x-matroska"),
        "m4v" => Some("video/mp4"),
        "mov" => Some("video/quicktime"),
        "webm" => Some("video/webm"),
        "ts" | "m2ts" => Some("video/mp2t"),
        "opus" => Some("audio/ogg"),
        "oga" => Some("audio/ogg"),
        "flac" => Some("audio/flac"),
        "m4a" => Some("audio/mp4"),
        "aac" => Some("audio/aac"),
        "wav" => Some("audio/wav"),
        "avif" => Some("image/avif"),
        "jxl" => Some("image/jxl"),
        "heic" | "heif" => Some("image/heif"),
        "md" | "markdown" => Some("text/markdown; charset=utf-8"),
        "vtt" => Some("text/vtt; charset=utf-8"),
        "srt" => Some("application/x-subrip"),
        _ => None,
    };
    if let Some(t) = fixed {
        return t.to_string();
    }
    let guess = mime_guess::from_ext(&ext).first_or_octet_stream();
    if guess.type_() == mime_guess::mime::TEXT {
        format!("{}; charset=utf-8", guess.essence_str())
    } else {
        guess.essence_str().to_string()
    }
}

fn etag_for(meta: &std::fs::Metadata) -> String {
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("\"{:x}-{:x}\"", meta.len(), mtime)
}

fn check(shared: &Shared, q: &HashMap<String, String>) -> Result<PathBuf, StatusCode> {
    if !token_ok(&shared.token, q.get("t").map(String::as_str)) {
        return Err(StatusCode::FORBIDDEN);
    }
    let path = q.get("path").ok_or(StatusCode::BAD_REQUEST)?;
    if !path.starts_with('/') || path.contains('\0') || path.len() > 4096 {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(PathBuf::from(path))
}

fn not_modified(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"))
        .unwrap_or(false)
}

async fn raw(
    State(shared): State<Arc<Shared>>,
    axum::extract::Path(name): axum::extract::Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let path = match check(&shared, &q) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    let meta = match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_file() => m,
        Ok(_) => return StatusCode::FORBIDDEN.into_response(),
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let len = meta.len();
    let etag = etag_for(&meta);
    let mut out = HeaderMap::new();
    out.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    // CORS (a `<video crossorigin="anonymous">` for Web Audio above 100 % and frame
    // grabs, `fetch()` for text and PDFs) comes from the `cors` layer: the app's own
    // origins only. The token still gates every byte.
    out.insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    // no-store, not no-cache: WebKit's network cache keeps aborted partial bodies and,
    // after a 304 on revalidation, hands them back as the whole file — a <video> then
    // sits at "buffering 5 %" forever. These are local files; caching gains nothing.
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(v) = HeaderValue::from_str(&content_type(&name)) {
        out.insert(header::CONTENT_TYPE, v);
    }
    let safe_name: String = name
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\')
        .collect();
    if let Ok(v) = HeaderValue::from_str(&format!("inline; filename=\"{safe_name}\"")) {
        out.insert(header::CONTENT_DISPOSITION, v);
    }
    if not_modified(&headers, &etag) {
        return (StatusCode::NOT_MODIFIED, out).into_response();
    }
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (status, start, count) = match parse_range(range, len) {
        Range::Full => (StatusCode::OK, 0, len),
        Range::Partial { start, end } => {
            out.insert(
                header::CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes {start}-{end}/{len}")).unwrap(),
            );
            (StatusCode::PARTIAL_CONTENT, start, end - start + 1)
        }
        Range::Unsatisfiable => {
            out.insert(
                header::CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{len}")).unwrap(),
            );
            return (StatusCode::RANGE_NOT_SATISFIABLE, out).into_response();
        }
    };
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    if start > 0 && file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    out.insert(header::CONTENT_LENGTH, HeaderValue::from(count));
    let stream = ReaderStream::with_capacity(file.take(count), 256 * 1024);
    (status, out, Body::from_stream(stream)).into_response()
}

fn image_response(bytes: Vec<u8>, mime: &str, etag: Option<String>) -> Response {
    let mut out = HeaderMap::new();
    if let Ok(v) = HeaderValue::from_str(mime) {
        out.insert(header::CONTENT_TYPE, v);
    }
    out.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    if let Some(tag) = etag
        && let Ok(v) = HeaderValue::from_str(&tag)
    {
        out.insert(header::ETAG, v);
    }
    (StatusCode::OK, out, bytes).into_response()
}

async fn thumb(
    State(shared): State<Arc<Shared>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let path = match check(&shared, &q) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    let size = q
        .get("size")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(256);
    let meta = match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_file() => m,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let etag = format!("\"t{size}-{}\"", etag_for(&meta).trim_matches('"'));
    if not_modified(&headers, &etag) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    match shared.thumbs.get(path, size).await {
        Some(png) => image_response(png, "image/png", Some(etag)),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn cover(
    State(shared): State<Arc<Shared>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let path = match check(&shared, &q) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    let meta = match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_file() => m,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let etag = format!("\"c-{}\"", etag_for(&meta).trim_matches('"'));
    if not_modified(&headers, &etag) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    match tokio::task::spawn_blocking(move || crate::cover::find(&path)).await {
        Ok(Some(c)) => image_response(c.bytes, &c.mime, Some(etag)),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The file's text as UTF-8: `enc` = a WHATWG label to force (`auto` or none: detect,
/// with the language in the file name or the system locale as the hint), `max` = bytes
/// to read (default 2 MB). A cut-off file says so in `X-Ewe-Truncated: 1`.
async fn text(
    State(shared): State<Arc<Shared>>,
    axum::extract::Path(name): axum::extract::Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let path = match check(&shared, &q) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    let max = q
        .get("max")
        .and_then(|m| m.parse::<u64>().ok())
        .unwrap_or(TEXT_MAX_DEFAULT)
        .clamp(1, TEXT_MAX_LIMIT);
    let file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let len = match file.metadata().await {
        Ok(m) if m.is_file() => m.len(),
        Ok(_) => return StatusCode::FORBIDDEN.into_response(),
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let mut bytes = Vec::with_capacity(len.min(max) as usize);
    if file.take(max).read_to_end(&mut bytes).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let truncated = len > max;
    let label = q.get("enc").cloned();
    let decoded = tokio::task::spawn_blocking(move || {
        let hint = crate::text::language_in_name(&name).or_else(crate::text::locale_hint);
        crate::text::decode_with(&bytes, label.as_deref(), hint.as_deref(), !truncated)
    })
    .await;
    let Ok(decoded) = decoded else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut out = HeaderMap::new();
    out.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(v) = HeaderValue::from_str(&decoded.encoding) {
        out.insert("x-ewe-encoding", v);
    }
    out.insert(
        "x-ewe-encoding-confident",
        HeaderValue::from_static(if decoded.confident { "1" } else { "0" }),
    );
    out.insert(
        "x-ewe-truncated",
        HeaderValue::from_static(if truncated { "1" } else { "0" }),
    );
    (StatusCode::OK, out, decoded.text).into_response()
}

/// A JPEG of a picture WebKitGTK cannot decode (HEIC/HEIF), made once and cached.
async fn picture(
    State(shared): State<Arc<Shared>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let path = match check(&shared, &q) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    if !crate::picture::needs_conversion(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let meta = match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_file() => m,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let etag = format!("\"p-{}\"", etag_for(&meta).trim_matches('"'));
    if not_modified(&headers, &etag) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let Ok(_permit) = shared.convert.acquire().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let root = shared.pictures.clone();
    let made = tokio::task::spawn_blocking(move || crate::picture::converted(&root, &path)).await;
    match made {
        Ok(Some(file)) => match tokio::fs::read(&file).await {
            Ok(bytes) => image_response(bytes, "image/jpeg", Some(etag)),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        },
        // no decoder here, or not a picture: the page says so in words
        _ => StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response(),
    }
}

/// The icon an eep card (`<Name>.eep`, or an app's folder with its `card.toml`)
/// carries, as it is: a PNG or an SVG. Read and decoded per request (a card is at most
/// 256 KB); the ETag (the card's size + mtime) turns every later request for an
/// unchanged card into a 304 without opening it.
async fn app_icon(
    State(shared): State<Arc<Shared>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let path = match check(&shared, &q) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    let Some(card) = crate::eep::card_file(&path, crate::eep::BUNDLE_OWNER) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let meta = match tokio::fs::metadata(&card).await {
        Ok(m) if m.is_file() => m,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let etag = format!("\"a-{}\"", etag_for(&meta).trim_matches('"'));
    if not_modified(&headers, &etag) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    match tokio::task::spawn_blocking(move || crate::eep::read_icon(&path)).await {
        Ok(Some(icon)) => {
            let mut res = image_response(icon.bytes, icon.mime, Some(etag));
            let h = res.headers_mut();
            h.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            // an SVG from a downloaded card: shown by <img> (no scripts there anyway);
            // opened on its own it still runs nothing
            h.insert(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; sandbox"),
            );
            res
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A running server. Dropping it does not stop the task; it lives for the process.
pub struct MediaServer {
    pub info: MediaServerInfo,
}

/// Bind `127.0.0.1:0`, spawn the server on Tauri's runtime and return port + token.
pub fn start(thumbs: Thumbs) -> std::io::Result<MediaServer> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let token = random_token();
    let shared = Arc::new(Shared::new(token.clone(), thumbs));
    tauri::async_runtime::spawn(async move {
        let app = router(shared);
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("ewe-app-core: media server: {e}");
                return;
            }
        };
        if let Err(e) = axum::serve(listener, app).await {
            eprintln!("ewe-app-core: media server stopped: {e}");
        }
    });
    Ok(MediaServer {
        info: MediaServerInfo { port, token },
    })
}

/// The webview's origin may `fetch()` from here (text, PDFs with Range requests, books,
/// spreadsheets): CORS for the app's own origins only — `tauri://localhost` and the Vite
/// dev servers. The per-run token still guards every byte; this only lets the page read
/// what it already may ask for. Other origins get no header and the browser refuses.
fn cors_origin_ok(origin: &str) -> bool {
    origin == "tauri://localhost"
        || origin == "http://tauri.localhost"
        || origin.starts_with("http://localhost:")
        || origin.starts_with("http://127.0.0.1:")
}

async fn cors(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .filter(|o| cors_origin_ok(o))
        .map(str::to_string);
    let preflight = req.method() == axum::http::Method::OPTIONS;
    let mut res = if preflight {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(req).await
    };
    if let Some(origin) = origin
        && let Ok(v) = HeaderValue::from_str(&origin)
    {
        let h = res.headers_mut();
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
        h.insert(header::VARY, HeaderValue::from_static("Origin"));
        h.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static(
                "Accept-Ranges, Content-Range, Content-Length, ETag, Content-Type, \
                 X-Ewe-Encoding, X-Ewe-Encoding-Confident, X-Ewe-Truncated",
            ),
        );
        if preflight {
            h.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, HEAD, OPTIONS"),
            );
            h.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Range, If-None-Match, If-Range, Content-Type"),
            );
            h.insert(
                header::ACCESS_CONTROL_MAX_AGE,
                HeaderValue::from_static("86400"),
            );
        }
    }
    res
}

fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/raw/{name}", get(raw))
        .route("/thumb", get(thumb))
        .route("/cover", get(cover))
        .route("/text/{name}", get(text))
        .route("/picture/{name}", get(picture))
        .route("/app-icon", get(app_icon))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(axum::middleware::from_fn(cors))
        .with_state(shared)
}

/// For tests and tools: serve on an existing tokio runtime, returning the address.
pub async fn serve_on(
    thumbs: Thumbs,
    token: String,
) -> std::io::Result<(SocketAddr, tokio::task::JoinHandle<()>)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let shared = Arc::new(Shared::new(token, thumbs));
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router(shared)).await;
    });
    Ok((addr, handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 100), Range::Full);
        assert_eq!(
            parse_range(Some("bytes=0-9"), 100),
            Range::Partial { start: 0, end: 9 }
        );
        assert_eq!(
            parse_range(Some("bytes=90-"), 100),
            Range::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            parse_range(Some("bytes=50-500"), 100),
            Range::Partial { start: 50, end: 99 }
        );
        assert_eq!(
            parse_range(Some("bytes=-10"), 100),
            Range::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            parse_range(Some("bytes=-1000"), 100),
            Range::Partial { start: 0, end: 99 }
        );
        assert_eq!(parse_range(Some("bytes=100-"), 100), Range::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=-0"), 100), Range::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=0-"), 0), Range::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=0-1,5-6"), 100), Range::Full);
        assert_eq!(parse_range(Some("items=0-1"), 100), Range::Full);
        assert_eq!(parse_range(Some("bytes=9-5"), 100), Range::Full);
        assert_eq!(parse_range(Some("bytes=x-5"), 100), Range::Full);
    }

    #[test]
    fn tokens() {
        let t = random_token();
        assert_eq!(t.len(), 64);
        assert_ne!(t, random_token());
        assert!(token_ok(&t, Some(&t)));
        assert!(!token_ok(&t, Some(&t[..63])));
        assert!(!token_ok(&t, None));
        let mut wrong = t.clone();
        wrong.replace_range(0..1, if t.starts_with('a') { "b" } else { "a" });
        assert!(!token_ok(&t, Some(&wrong)));
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type("a.mkv"), "video/x-matroska");
        assert_eq!(content_type("a.MP4"), "video/mp4");
        assert_eq!(content_type("a.opus"), "audio/ogg");
        assert_eq!(content_type("a.flac"), "audio/flac");
        assert_eq!(content_type("a.png"), "image/png");
        assert_eq!(content_type("a.txt"), "text/plain; charset=utf-8");
        assert_eq!(content_type("a.pdf"), "application/pdf");
        assert_eq!(content_type("noext"), "application/octet-stream");
    }

    #[tokio::test]
    async fn serves_ranges_and_refuses_without_token() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.bin");
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &data).unwrap();
        let token = "secret".to_string();
        let (addr, _h) = serve_on(Thumbs::new(dir.path().join("cache")), token.clone())
            .await
            .unwrap();
        let path = file.to_string_lossy().into_owned();

        let get = |range: Option<&str>, t: &str| {
            let range = range.map(str::to_string);
            let url = format!(
                "http://{addr}/raw/clip.bin?path={}&t={t}",
                percent_encoding::utf8_percent_encode(&path, percent_encoding::NON_ALPHANUMERIC)
            );
            async move {
                let mut req = format!(
                    "GET /raw/clip.bin?{} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n",
                    url.split_once('?').unwrap().1
                );
                if let Some(r) = range {
                    req.push_str(&format!("Range: {r}\r\n"));
                }
                req.push_str("\r\n");
                let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
                tokio::io::AsyncWriteExt::write_all(&mut s, req.as_bytes())
                    .await
                    .unwrap();
                let mut buf = Vec::new();
                s.read_to_end(&mut buf).await.unwrap();
                let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
                let head = String::from_utf8_lossy(&buf[..split]).into_owned();
                (head, buf[split + 4..].to_vec())
            }
        };

        let (head, body) = get(None, "wrong").await;
        assert!(head.starts_with("HTTP/1.1 403"), "{head}");
        assert!(body.is_empty());

        let (head, body) = get(None, &token).await;
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("accept-ranges: bytes"));
        assert!(
            !head.contains("access-control-allow-origin"),
            "no Origin, no CORS: {head}"
        );
        assert!(head.contains("content-length: 1000"));
        assert_eq!(body, data);

        let (head, body) = get(Some("bytes=100-199"), &token).await;
        assert!(head.starts_with("HTTP/1.1 206"), "{head}");
        assert!(head.contains("content-range: bytes 100-199/1000"), "{head}");
        assert!(head.contains("content-length: 100"));
        assert_eq!(body, &data[100..200]);

        let (head, body) = get(Some("bytes=-5"), &token).await;
        assert!(head.contains("content-range: bytes 995-999/1000"), "{head}");
        assert_eq!(body, &data[995..]);

        let (head, _) = get(Some("bytes=5000-"), &token).await;
        assert!(head.starts_with("HTTP/1.1 416"), "{head}");
        assert!(head.contains("content-range: bytes */1000"));
    }

    async fn http(addr: SocketAddr, req: String) -> (String, Vec<u8>) {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        tokio::io::AsyncWriteExt::write_all(&mut s, req.as_bytes())
            .await
            .unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&buf[..split]).to_ascii_lowercase();
        (head, buf[split + 4..].to_vec())
    }

    fn enc(path: &Path) -> String {
        percent_encoding::utf8_percent_encode(
            &path.to_string_lossy(),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string()
    }

    #[tokio::test]
    async fn text_comes_back_as_utf8_with_its_encoding_named() {
        let dir = tempfile::tempdir().unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text");
        let file = dir.path().join("Фильм.ru.srt");
        std::fs::copy(fixtures.join("ru.cp1251.srt"), &file).unwrap();
        let want = std::fs::read_to_string(fixtures.join("ru.utf8.srt")).unwrap();
        let (addr, _h) = serve_on(Thumbs::new(dir.path().join("cache")), "t".into())
            .await
            .unwrap();
        let get = |query: String| {
            format!(
                "GET /text/x.srt?path={}&t=t{query} HTTP/1.1\r\nHost: x\r\nOrigin: tauri://localhost\r\nConnection: close\r\n\r\n",
                enc(&file)
            )
        };
        let (head, body) = http(addr, get(String::new())).await;
        assert!(head.starts_with("http/1.1 200"), "{head}");
        assert!(
            head.contains("content-type: text/plain; charset=utf-8"),
            "{head}"
        );
        assert!(head.contains("x-ewe-encoding: windows-1251"), "{head}");
        assert!(head.contains("x-ewe-encoding-confident: 1"), "{head}");
        assert!(head.contains("x-ewe-truncated: 0"), "{head}");
        assert!(
            head.lines()
                .any(|l| l.starts_with("access-control-expose-headers")
                    && l.contains("x-ewe-encoding-confident")),
            "the page may read them: {head}"
        );
        assert_eq!(String::from_utf8(body).unwrap(), want);
        // the person picked another encoding
        let (head, body) = http(addr, get("&enc=koi8-r".into())).await;
        assert!(head.contains("x-ewe-encoding: koi8-r"), "{head}");
        assert_ne!(String::from_utf8(body).unwrap(), want);
        // the first 100 bytes only
        let (head, body) = http(addr, get("&max=100".into())).await;
        assert!(head.contains("x-ewe-truncated: 1"), "{head}");
        let body = String::from_utf8(body).unwrap();
        assert!(want.starts_with(&body) && !body.is_empty(), "{body}");
        // no token, no text
        let (head, _) = http(addr, get(String::new()).replace("&t=t", "&t=x")).await;
        assert!(head.starts_with("http/1.1 403"), "{head}");
    }

    #[tokio::test]
    async fn heic_is_served_as_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("IMG_0001.HEIC");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pictures/rotated.heic"),
            &src,
        )
        .unwrap();
        let png = dir.path().join("a.png");
        std::fs::write(&png, b"x").unwrap();
        let thumbs = dir.path().join("cache").join("thumbnails");
        let (addr, _h) = serve_on(Thumbs::new(thumbs), "t".into()).await.unwrap();
        let get = |p: &Path| {
            format!(
                "GET /picture/x.jpg?path={}&t=t HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                enc(p)
            )
        };
        let (head, _) = http(addr, get(&png)).await;
        assert!(
            head.starts_with("http/1.1 404"),
            "only HEIF is converted: {head}"
        );
        if crate::picture::on_path("heif-dec").is_none() {
            return;
        }
        let (head, body) = http(addr, get(&src)).await;
        assert!(head.starts_with("http/1.1 200"), "{head}");
        assert!(head.contains("content-type: image/jpeg"), "{head}");
        let img = image::load_from_memory(&body).unwrap();
        assert_eq!((img.width(), img.height()), (720, 960));
        // cached beside the thumbnails
        assert_eq!(
            std::fs::read_dir(dir.path().join("cache/ewe-apps/pictures"))
                .unwrap()
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn app_icons_come_out_of_eep_cards() {
        let dir = tempfile::tempdir().unwrap();
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let card = dir.path().join("Firefox.eep");
        std::fs::write(
            &card,
            format!("id = \"firefox\"\nname = \"Firefox\"\nicon_type = \"image/png\"\nicon_data = \"{png}\"\n"),
        )
        .unwrap();
        let bare = dir.path().join("ripgrep.eep");
        std::fs::write(&bare, "id = \"ripgrep\"\nname = \"ripgrep\"\n").unwrap();
        let other = dir.path().join("Firefox.txt");
        std::fs::copy(&card, &other).unwrap();
        // a folder named like an app that is not root's is no app: nothing comes out of it
        let foreign = dir.path().join("Foreign.eep");
        std::fs::create_dir(&foreign).unwrap();
        std::fs::copy(&card, foreign.join(crate::eep::BUNDLE_CARD)).unwrap();
        let foreign_is_roots =
            std::os::unix::fs::MetadataExt::uid(&std::fs::metadata(&foreign).unwrap()) == 0;
        let (addr, _h) = serve_on(Thumbs::new(dir.path().join("cache")), "t".into())
            .await
            .unwrap();
        let get = |p: &Path, extra: &str| {
            format!(
                "GET /app-icon?path={}&t=t HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{extra}\r\n",
                enc(p)
            )
        };
        let (head, body) = http(addr, get(&card, "")).await;
        assert!(head.starts_with("http/1.1 200"), "{head}");
        assert!(head.contains("content-type: image/png"), "{head}");
        assert!(head.contains("x-content-type-options: nosniff"), "{head}");
        assert!(body.starts_with(b"\x89PNG"));
        let etag = head
            .lines()
            .find_map(|l| l.strip_prefix("etag: "))
            .unwrap()
            .to_string();
        let (head, _) = http(addr, get(&card, &format!("If-None-Match: {etag}\r\n"))).await;
        assert!(head.starts_with("http/1.1 304"), "{head}");
        for p in [&bare, &other, &foreign] {
            if p == &foreign && foreign_is_roots {
                continue;
            }
            let (head, _) = http(addr, get(p, "")).await;
            assert!(head.starts_with("http/1.1 404"), "{}: {head}", p.display());
        }
        let (head, _) = http(
            addr,
            format!(
                "GET /app-icon?path={}&t=x HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                enc(&card)
            ),
        )
        .await;
        assert!(head.starts_with("http/1.1 403"), "{head}");
    }

    #[test]
    fn cors_only_for_the_apps_origins() {
        assert!(cors_origin_ok("tauri://localhost"));
        assert!(cors_origin_ok("http://localhost:5183"));
        assert!(cors_origin_ok("http://127.0.0.1:5181"));
        assert!(!cors_origin_ok("https://example.com"));
        assert!(!cors_origin_ok("http://localhost.evil.com:80"));
        assert!(!cors_origin_ok("null"));
    }

    #[tokio::test]
    async fn answers_preflight_and_reflects_the_origin() {
        let dir = tempfile::tempdir().unwrap();
        let (addr, _h) = serve_on(Thumbs::new(dir.path().join("cache")), "t".into())
            .await
            .unwrap();
        let ask = |req: String| async move {
            let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
            tokio::io::AsyncWriteExt::write_all(&mut s, req.as_bytes())
                .await
                .unwrap();
            let mut buf = Vec::new();
            s.read_to_end(&mut buf).await.unwrap();
            String::from_utf8_lossy(&buf).to_ascii_lowercase()
        };
        let pre = ask("OPTIONS /raw/a.pdf?path=/x&t=t HTTP/1.1\r\nHost: x\r\nOrigin: tauri://localhost\r\nAccess-Control-Request-Method: GET\r\nAccess-Control-Request-Headers: range\r\nConnection: close\r\n\r\n".into()).await;
        assert!(pre.starts_with("http/1.1 204"), "{pre}");
        assert!(
            pre.contains("access-control-allow-origin: tauri://localhost"),
            "{pre}"
        );
        assert!(pre.contains("access-control-allow-headers: range"), "{pre}");
        let other = ask("GET /raw/a.pdf?path=/x&t=t HTTP/1.1\r\nHost: x\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n".into()).await;
        assert!(!other.contains("access-control-allow-origin"), "{other}");
    }
}
