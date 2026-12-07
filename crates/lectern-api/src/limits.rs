//! Concurrency limits as backpressure, not as a promise.
//!
//! A request that cannot get a permit is rejected immediately with `503` and `Retry-After`
//! rather than queued (`S-8`). Queueing would convert overload into unbounded latency and
//! memory growth, which is the failure this project explicitly wants to avoid.
//!
//! Known limitation, deliberate: the permit is released when the handler returns. For
//! JSON responses that is the whole response; for streamed PDF bodies Phase 6 must attach
//! the permit to the body so a slow reader keeps consuming its slot (`P6-T4`).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::error::ApiError;

#[derive(Debug)]
pub struct Limits {
    catalogue: Arc<Semaphore>,
    transfers: Arc<Semaphore>,
}

impl Limits {
    pub fn new(max_catalogue: usize, max_transfers: usize) -> Arc<Self> {
        Arc::new(Self {
            catalogue: Arc::new(Semaphore::new(max_catalogue)),
            transfers: Arc::new(Semaphore::new(max_transfers)),
        })
    }

    pub fn try_catalogue(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.catalogue).try_acquire_owned().ok()
    }

    pub fn try_transfer(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.transfers).try_acquire_owned().ok()
    }

    pub fn catalogue_utilised(&self) -> usize {
        self.catalogue.available_permits()
    }
}

/// Middleware for the catalogue route group.
pub async fn catalogue(
    State(limits): State<Arc<Limits>>,
    request: Request,
    next: Next,
) -> Response {
    match limits.try_catalogue() {
        Some(permit) => {
            let response = next.run(request).await;
            drop(permit);
            response
        }
        None => ApiError::Overloaded { class: "catalogue" }.into_response(),
    }
}
