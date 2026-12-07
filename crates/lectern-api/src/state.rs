//! Shared application state. Everything in it is already bounded or immutable.

use std::sync::Arc;

use lectern_core::Config;
use lectern_database::Database;
use lectern_storage::Storage;

use crate::limits::Limits;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Database>,
    pub config: Arc<Config>,
    pub storage: Arc<Storage>,
    pub limits: Arc<Limits>,
}

impl AppState {
    pub fn new(db: Arc<Database>, config: Arc<Config>, storage: Arc<Storage>) -> Self {
        let limits = Limits::new(config.max_catalogue_requests, config.max_transfers);
        Self {
            db,
            config,
            storage,
            limits,
        }
    }
}
