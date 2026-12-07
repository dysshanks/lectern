//! Route table and handlers.
//!
//! Handlers validate the request, call one database method and serialise. Anything more
//! complex belongs in the database crate where it can be tested without HTTP.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post, put};
use axum::{middleware, Json, Router};
use lectern_core::cursor::Cursor;
use lectern_core::{BookId, Config};
use lectern_database::{BookSummary, Page};
use serde::{Deserialize, Serialize};

use crate::admin;
use crate::error::ApiError;
use crate::files;
use crate::limits;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct Health {
    pub status: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

pub fn api_router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/catalogue", get(catalogue))
        .route("/api/search", get(search))
        .route("/api/books/{id}", get(book_detail))
        .route("/api/authors/{id}/books", get(author_books))
        .route("/api/categories/{slug}/books", get(category_books))
        .layer(middleware::from_fn_with_state(
            state.limits,
            limits::catalogue,
        ))
        // Delivery has its own limit, held by the response body, not by this middleware.
        .route("/api/files/{id}", get(files::file))
}

/// Admin routes. The middleware fails closed when no token is configured.
pub fn admin_router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/admin/uploads", post(admin::create_upload))
        .route(
            "/api/admin/uploads/{id}/content",
            put(admin::upload_content),
        )
        .route("/api/admin/books", get(admin::list_books))
        .route(
            "/api/admin/books/{id}",
            get(admin::get_book).patch(admin::patch_book),
        )
        .route("/api/admin/books/{id}/publish", post(admin::publish_book))
        .route(
            "/api/admin/books/{id}/unpublish",
            post(admin::unpublish_book),
        )
        .layer(middleware::from_fn_with_state(state, admin::require_admin))
}

pub async fn healthz() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

pub async fn readyz(State(state): State<AppState>) -> Result<Json<Health>, ApiError> {
    state.db.health().await?;
    Ok(Json(Health {
        status: "ready",
        version: env!("CARGO_PKG_VERSION"),
    }))
}

async fn catalogue(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<BookSummary>>, ApiError> {
    let (limit, cursor) = page_params(&state.config, query)?;
    Ok(Json(state.db.catalogue(cursor, limit).await?))
}

async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Page<BookSummary>>, ApiError> {
    let term = query.q.unwrap_or_default();
    let term = term.trim();
    if term.is_empty() || term.chars().count() > 128 {
        return Err(ApiError::bad_request(
            "invalid_query",
            "q must be 1..=128 characters",
        ));
    }
    let (limit, cursor) = page_params(
        &state.config,
        PageQuery {
            limit: query.limit,
            cursor: query.cursor,
        },
    )?;
    Ok(Json(state.db.search(term, cursor, limit).await?))
}

async fn book_detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<lectern_database::BookDetail>, ApiError> {
    let id = BookId::new(id).map_err(|_| ApiError::NotFound)?;
    let detail = state.db.book(id).await?.ok_or(ApiError::NotFound)?;
    // BookDetail is small metadata; cloning avoids leaking the Arc's lifetime into serde.
    Ok(Json(detail.as_ref().clone()))
}

async fn author_books(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<BookSummary>>, ApiError> {
    if id <= 0 {
        return Err(ApiError::NotFound);
    }
    let (limit, cursor) = page_params(&state.config, query)?;
    Ok(Json(state.db.author_books(id, cursor, limit).await?))
}

async fn category_books(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<BookSummary>>, ApiError> {
    if slug.is_empty()
        || slug.len() > 64
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ApiError::NotFound);
    }
    let (limit, cursor) = page_params(&state.config, query)?;
    Ok(Json(state.db.category_books(&slug, cursor, limit).await?))
}

pub(crate) fn page_params(
    config: &Config,
    query: PageQuery,
) -> Result<(u32, Option<Cursor>), ApiError> {
    let limit = query.limit.unwrap_or(config.page_size);
    if limit == 0 || limit > config.page_size_max {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1..={}", config.page_size_max),
        ));
    }
    let cursor = match query.cursor.as_deref() {
        None | Some("") => None,
        Some(raw) => Some(
            Cursor::decode(raw)
                .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is malformed"))?,
        ),
    };
    Ok((limit, cursor))
}
