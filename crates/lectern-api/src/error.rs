//! Error mapping. One place decides status codes and what a client is allowed to see.

use axum::http::header::{HeaderValue, RETRY_AFTER};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lectern_core::ConfigError;
use lectern_database::DbError;
use serde::Serialize;

#[derive(Debug)]
pub enum ApiError {
    NotFound,
    Unauthorized,
    /// Admin surface disabled because no token is configured.
    Unavailable,
    Conflict(&'static str),
    PayloadTooLarge {
        limit: u64,
    },
    BadRequest {
        code: &'static str,
        message: String,
    },
    Overloaded {
        class: &'static str,
    },
    Internal,
    Database(DbError),
    Config(ConfigError),
}

impl ApiError {
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::BadRequest {
            code,
            message: message.into(),
        }
    }
}

impl From<DbError> for ApiError {
    fn from(error: DbError) -> Self {
        match error {
            DbError::NotFound(_) => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

impl From<ConfigError> for ApiError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Debug, Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "the requested document does not exist".to_string(),
            ),
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "a valid admin bearer token is required".to_string(),
            ),
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "admin_disabled",
                "the admin surface is disabled on this deployment".to_string(),
            ),
            Self::Conflict(message) => (StatusCode::CONFLICT, "conflict", message.to_string()),
            Self::PayloadTooLarge { limit } => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                format!("the upload exceeds the {limit} byte limit"),
            ),
            Self::BadRequest { code, message } => (StatusCode::BAD_REQUEST, code, message),
            Self::Internal => {
                tracing::error!("internal failure");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal error".to_string(),
                )
            }
            Self::Overloaded { class } => (
                StatusCode::SERVICE_UNAVAILABLE,
                "overloaded",
                format!("{class} capacity reached; retry shortly"),
            ),
            Self::Database(error) => {
                // Detail stays in the log; the client gets a stable, non-revealing body.
                tracing::error!(error = %error, "database failure");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal error".to_string(),
                )
            }
            Self::Config(error) => {
                tracing::error!(error = %error, "configuration failure");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal error".to_string(),
                )
            }
        };

        let mut response = (
            status,
            Json(ErrorBody {
                error: ErrorDetail { code, message },
            }),
        )
            .into_response();

        if status == StatusCode::SERVICE_UNAVAILABLE {
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}
