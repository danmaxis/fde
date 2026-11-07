use crate::{LabHandle, error};
use axum::{
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::Response,
};

fn single<'a>(headers: &'a HeaderMap, name: &str) -> Result<Option<&'a str>, ()> {
    let mut values = headers.get_all(name).iter();
    let first = values.next();
    if values.next().is_some() {
        return Err(());
    }
    first.map(|v| v.to_str().map_err(|_| ())).transpose()
}
pub(crate) async fn guard(
    State(handle): State<LabHandle>,
    request: Request,
    next: Next,
) -> Response {
    let reject = || {
        error(
            StatusCode::FORBIDDEN,
            "REQUEST_FORBIDDEN",
            "Host, Origin or local request policy rejected",
        )
    };
    let headers = request.headers();
    let host = match single(headers, "host") {
        Ok(Some(host))
            if handle
                .config
                .authorities
                .iter()
                .any(|allowed| allowed == host) =>
        {
            host
        }
        _ => return reject(),
    };
    if let Some(authority) = request.uri().authority()
        && authority.as_str() != host
    {
        return reject();
    }
    match single(headers, "origin") {
        Ok(None) => {}
        Ok(Some(origin))
            if handle
                .config
                .origins
                .iter()
                .any(|allowed| allowed == origin)
                && origin == format!("http://{host}") => {}
        _ => return reject(),
    }
    match single(headers, "sec-fetch-site") {
        Ok(None | Some("same-origin" | "none")) => {}
        _ => return reject(),
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        if request.method() != Method::POST {
            return error(
                StatusCode::METHOD_NOT_ALLOWED,
                "METHOD_NOT_ALLOWED",
                "Only GET, HEAD and defined POST controls are supported",
            );
        }
        if single(headers, "x-fde-lab") != Ok(Some("1")) {
            return reject();
        }
        match single(headers, header::CONTENT_TYPE.as_str()) {
            Ok(Some(value))
                if value.eq_ignore_ascii_case("application/json")
                    || value.eq_ignore_ascii_case("application/json; charset=utf-8") => {}
            _ => {
                return error(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "JSON_REQUIRED",
                    "A single application/json Content-Type is required",
                );
            }
        }
    }
    let mut response = next.run(request).await;
    if response.status() == StatusCode::METHOD_NOT_ALLOWED {
        response = error(
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
            "Method is not supported for this route",
        );
    }
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        axum::http::HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        axum::http::HeaderValue::from_static("no-referrer"),
    );
    response
}
