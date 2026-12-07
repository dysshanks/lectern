//! Published document delivery.
//!
//! The byte path is deliberately independent of catalogue work: no database transaction is
//! open while bytes stream, no file is read into memory whole, and the transfer permit is
//! held by the body so a slow reader keeps consuming its slot (`P6-T4`).

use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_NONE_MATCH,
    RANGE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use lectern_core::ids::{BookId, StorageKey};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::error::ApiError;
use crate::range::parse_range;
use crate::state::AppState;

/// Bounded read size. One allocation per transfer, never proportional to the document.
const CHUNK: usize = 64 * 1024;

pub async fn file(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let permit = state
        .limits
        .try_transfer()
        .ok_or(ApiError::Overloaded { class: "transfer" })?;

    let id = BookId::new(id).map_err(|_| ApiError::NotFound)?;
    let info = state
        .db
        .published_file(id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let key = StorageKey::new(info.storage_key.clone()).map_err(|_| ApiError::NotFound)?;
    let path = state
        .storage
        .published_path(&info.volume, &key)
        .map_err(|_| ApiError::NotFound)?;
    let size = match tokio::fs::metadata(&path).await {
        Ok(meta) => meta.len(),
        Err(_) => return Err(ApiError::NotFound),
    };

    let etag = format!("\"{}\"", info.sha256);
    if let Some(candidate) = headers
        .get(IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
    {
        if candidate == etag {
            return Ok(StatusCode::NOT_MODIFIED.into_response());
        }
    }

    let requested = match parse_range(
        headers.get(RANGE).and_then(|value| value.to_str().ok()),
        size,
    ) {
        Ok(range) => range,
        // Unsatisfiable and unsupported (multi-range) requests are reported explicitly.
        Err(_) => {
            let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            response.headers_mut().insert(
                CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{size}"))
                    .map_err(|_| ApiError::Internal)?,
            );
            return Ok(response);
        }
    };

    let (start, len, status) = match requested {
        Some(range) => (range.start, range.byte_len(), StatusCode::PARTIAL_CONTENT),
        None => (0, size, StatusCode::OK),
    };

    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| ApiError::NotFound)?;
    if start > 0 {
        file.seek(std::io::SeekFrom::Start(start))
            .await
            .map_err(|_| ApiError::Internal)?;
    }

    // The generator owns the permit, so the limit is tied to the life of the body rather
    // than to the handler's return.
    let stream = async_stream::stream! {
        let _permit = permit;
        let mut file = file;
        let mut remaining = len;
        let mut buffer = vec![0u8; CHUNK];
        while remaining > 0 {
            let want = remaining.min(buffer.len() as u64) as usize;
            match file.read(&mut buffer[..want]).await {
                Ok(0) => break,
                Ok(read) => {
                    remaining -= read as u64;
                    yield Ok::<Bytes, std::io::Error>(Bytes::copy_from_slice(&buffer[..read]));
                }
                Err(error) => {
                    yield Err(error);
                    break;
                }
            }
        }
    };

    let mut response = (status, Body::from_stream(stream)).into_response();
    let out = response.headers_mut();
    out.insert(CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    out.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    out.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    out.insert(CONTENT_LENGTH, HeaderValue::from(len));
    out.insert(
        ETAG,
        HeaderValue::from_str(&etag).map_err(|_| ApiError::Internal)?,
    );
    if let Some(range) = requested {
        out.insert(
            CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes {}-{}/{size}", range.start, range.end))
                .map_err(|_| ApiError::Internal)?,
        );
    }
    Ok(response)
}
