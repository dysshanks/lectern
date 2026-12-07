//! Bounded cache for immutable published metadata.
//!
//! Published details never change in place: editing creates a new state, and the writer
//! invalidates the entry afterwards. That makes caching safe without a TTL.
//!
//! Eviction is least-recently-used, implemented by scanning for the smallest use tick.
//! That is O(capacity) per eviction, which is acceptable for a cache in the low thousands
//! and is recorded honestly here rather than hidden behind a linked list nobody needed.
//! The capacity invariant is the property that matters (`V-4`, `N-4`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use lectern_core::ids::BookId;

use crate::error::DbError;
use crate::queries::BookDetail;

#[derive(Debug)]
struct Entry {
    detail: Arc<BookDetail>,
    used: u64,
}

#[derive(Debug, Default)]
struct CacheState {
    entries: HashMap<BookId, Entry>,
    tick: u64,
}

#[derive(Debug)]
pub struct BookCache {
    capacity: usize,
    state: Mutex<CacheState>,
}

impl BookCache {
    pub fn new(capacity: usize) -> Arc<Self> {
        Arc::new(Self {
            capacity: capacity.max(1),
            state: Mutex::new(CacheState::default()),
        })
    }

    pub fn get(&self, id: BookId) -> Result<Option<Arc<BookDetail>>, DbError> {
        let mut state = self.state.lock().map_err(|_| DbError::Poisoned)?;
        state.tick = state.tick.wrapping_add(1);
        let tick = state.tick;
        match state.entries.get_mut(&id) {
            Some(entry) => {
                entry.used = tick;
                Ok(Some(Arc::clone(&entry.detail)))
            }
            None => Ok(None),
        }
    }

    pub fn insert(&self, id: BookId, detail: Arc<BookDetail>) -> Result<(), DbError> {
        let mut state = self.state.lock().map_err(|_| DbError::Poisoned)?;
        state.tick = state.tick.wrapping_add(1);
        let tick = state.tick;

        if !state.entries.contains_key(&id) && state.entries.len() >= self.capacity {
            if let Some(victim) = state
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| *key)
            {
                state.entries.remove(&victim);
            }
        }

        state.entries.insert(id, Entry { detail, used: tick });
        Ok(())
    }

    pub fn remove(&self, id: BookId) -> Result<(), DbError> {
        self.state
            .lock()
            .map_err(|_| DbError::Poisoned)?
            .entries
            .remove(&id);
        Ok(())
    }

    pub fn len(&self) -> Result<usize, DbError> {
        Ok(self
            .state
            .lock()
            .map_err(|_| DbError::Poisoned)?
            .entries
            .len())
    }

    pub fn is_empty(&self) -> Result<bool, DbError> {
        Ok(self.len()? == 0)
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}
