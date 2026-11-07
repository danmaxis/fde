//! Read-only on-demand local tile maps (data wave 3, D5a).
//!
//! `GET /api/v1/lab/regions/{id}/local` derives one region's `LocalMap` from the
//! validated laboratory world map. The grid is presentation-only: it is never
//! inlined into the snapshot, never enters canonical state, the state hash, an
//! event or a replay document, and reading it applies no control.
//!
//! Unknown is not zero: an unknown region is `404 REGION_NOT_FOUND`, a backend
//! with no local geometry is `501 LOCAL_MAP_UNAVAILABLE`, and a malformed id is
//! `400 INVALID_REGION_ID`. Nothing is invented for any of them.

use crate::{BackendError, LabHandle, backend_error, error};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Protocol-wide safe-integer ceiling; a larger id is not representable in the
/// browser and is refused rather than truncated.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// A well-formed region identity: a positive safe integer. Zero has no region,
/// and a non-numeric, negative, fractional or oversized path is malformed.
fn region_parameter(raw: &str) -> Option<u64> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>()
        .ok()
        .filter(|region| (1..=MAX_SAFE_INTEGER).contains(region))
}

fn unavailable() -> BackendError {
    BackendError::new(
        "LOCAL_MAP_UNAVAILABLE",
        "This backend exposes no local tile geometry for the laboratory map",
    )
}

/// A capability answer (501) and a missing region (404) are distinct from a
/// rejected request; every other backend error keeps its transport class.
fn backend_response(error: BackendError) -> Response {
    match error.code.as_str() {
        "LOCAL_MAP_UNAVAILABLE" => {
            crate::error(StatusCode::NOT_IMPLEMENTED, &error.code, &error.message)
        }
        "REGION_NOT_FOUND" => crate::error(StatusCode::NOT_FOUND, &error.code, &error.message),
        _ => backend_error(error),
    }
}

/// `GET /api/v1/lab/regions/{id}/local` — one region's derived local grid.
pub(crate) async fn local(State(handle): State<LabHandle>, Path(id): Path<String>) -> Response {
    let Some(region) = region_parameter(&id) else {
        return error(
            StatusCode::BAD_REQUEST,
            "INVALID_REGION_ID",
            "Region id must be a positive safe integer",
        );
    };
    match handle
        .blocking(move |owner| {
            owner.check()?;
            let export = owner.backend.local_map(region)?.ok_or_else(unavailable)?;
            Ok(json!({
                "schema_version": 1,
                "instance_id": owner.instance_id.clone(),
                "epoch": export.epoch,
                "region": region,
                "local_map": export.local_map,
            }))
        })
        .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => backend_response(error),
    }
}
