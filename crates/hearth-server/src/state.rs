//! Shared application state.

use std::ops::Deref;
use std::sync::{Arc, RwLock};

use hearth_core::Classifier;
use sqlx::SqlitePool;
use tokio::task::JoinHandle;

use crate::api::SyncRunId;
use crate::teller::HttpTeller;

/// The sync that is running, or last ran. A finished task means the slot is free.
pub(crate) struct SyncSlot {
    pub run: SyncRunId,
    pub task: JoinHandle<()>,
}

/// Cheap to clone. Holds the pool, the Teller client, the classifier, and the sync slot.
#[derive(Clone)]
pub struct AppState(Arc<Inner>);

pub struct Inner {
    pub(crate) db: SqlitePool,
    pub(crate) teller: HttpTeller,
    model: RwLock<Arc<Classifier>>,
    /// Serializes classifier rebuilds so a stale model never overwrites a newer one.
    pub(crate) recategorize: tokio::sync::Mutex<()>,
    pub(crate) sync_slot: tokio::sync::Mutex<Option<SyncSlot>>,
}

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub(crate) fn new(db: SqlitePool, teller: HttpTeller) -> AppState {
        AppState(Arc::new(Inner {
            db,
            teller,
            model: RwLock::new(Arc::new(Classifier::default())),
            recategorize: tokio::sync::Mutex::new(()),
            sync_slot: tokio::sync::Mutex::new(None),
        }))
    }

    pub(crate) fn model(&self) -> Arc<Classifier> {
        Arc::clone(
            &self
                .model
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    pub(crate) fn set_model(&self, model: Classifier) {
        *self
            .model
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(model);
    }
}
