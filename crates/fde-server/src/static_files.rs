use crate::error;
use axum::{
    extract::Request,
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use std::{io::Read, path::PathBuf};

const MAX_STATIC_BYTES: u64 = 8 * 1024 * 1024;
#[cfg(target_os = "linux")]
fn opened_within(file: &std::fs::File, root: &std::path::Path) -> bool {
    use std::os::fd::AsRawFd;
    // Verify the actual opened descriptor, not merely a path checked before
    // open. A symlink replacement between path validation and open cannot leak
    // a file outside the explicitly configured root.
    std::fs::canonicalize(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .is_ok_and(|path| path.starts_with(root))
}
#[cfg(not(target_os = "linux"))]
fn opened_within(_: &std::fs::File, _: &std::path::Path) -> bool {
    false
}
fn decode(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let a = char::from(*bytes.get(i + 1)?).to_digit(16)?;
            let b = char::from(*bytes.get(i + 2)?).to_digit(16)?;
            decoded.push((a * 16 + b) as u8);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).ok()
}
pub(crate) async fn serve(root: Option<PathBuf>, request: Request) -> Response {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return error(
            StatusCode::METHOD_NOT_ALLOWED,
            "READ_ONLY_ASSETS",
            "Static assets are read-only",
        );
    }
    let Some(root) = root else {
        return error(
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "Static assets are not configured",
        );
    };
    let Some(path) = decode(request.uri().path()) else {
        return error(
            StatusCode::BAD_REQUEST,
            "INVALID_PATH",
            "Invalid UTF-8 or percent encoding",
        );
    };
    let relative = if path == "/" {
        "index.html"
    } else {
        path.strip_prefix('/').unwrap_or("")
    };
    if relative == "api" || relative.starts_with("api/") {
        return error(StatusCode::NOT_FOUND, "NOT_FOUND", "Unknown API route");
    }
    if relative.is_empty()
        || relative.split('/').any(|p| {
            p.is_empty()
                || p.starts_with('.')
                || p.contains(['\\', '%', ':'])
                || p.chars().any(char::is_control)
        })
    {
        return error(
            StatusCode::FORBIDDEN,
            "INVALID_PATH",
            "Hidden, absolute or traversal paths are forbidden",
        );
    }
    let extension = relative.rsplit('.').next().unwrap_or("");
    let content_type = match extension {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ico" => "image/x-icon",
        _ => return error(StatusCode::NOT_FOUND, "NOT_FOUND", "Unsupported asset type"),
    };
    let relative = relative.to_owned();
    let head = request.method() == Method::HEAD;
    match tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
        // Reject ALL symlinks, including in-root ones, then verify confinement.
        let mut current = root.clone();
        for part in relative.split('/') {
            current.push(part);
            if std::fs::symlink_metadata(&current)
                .ok()?
                .file_type()
                .is_symlink()
            {
                return None;
            }
        }
        let canonical = current.canonicalize().ok()?;
        if !canonical.starts_with(&root) {
            return None;
        }
        let file = std::fs::File::open(canonical).ok()?;
        if !opened_within(&file, &root) {
            return None;
        }
        if !file.metadata().ok()?.is_file() || file.metadata().ok()?.len() > MAX_STATIC_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_STATIC_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_STATIC_BYTES {
            return None;
        }
        Some(bytes)
    })
    .await
    {
        Ok(Some(bytes)) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "no-store"),
            ],
            if head { Vec::new() } else { bytes },
        )
            .into_response(),
        _ => error(StatusCode::NOT_FOUND, "NOT_FOUND", "Asset unavailable"),
    }
}
