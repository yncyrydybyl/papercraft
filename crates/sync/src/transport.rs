//! Backend-agnostic transport seam for the sync cycle.
//!
//! [`run_sync_cycle`](crate::run_sync_cycle) and its variants only need three operations from a
//! backend: a compatibility probe, an incremental pull, and a push. [`SyncTransport`] names that
//! contract so alternative backends (for example an in-memory store for tests, or a different
//! storage service) can drive the same pull → 3-way merge → push engine without touching it.
//! [`SyncHttpClient`] remains the default implementation.

use papercraft_sync_protocol::{
    ServerInfoResponse, SyncPullResponse, SyncPushRequest, SyncPushResponse,
};

use crate::client::SyncHttpClient;
use crate::types::{ActiveAccountSession, SyncError};

/// Blocking operations a sync backend must provide to run a full sync cycle.
///
/// The `bool` in each `*_with_refresh` result reports whether `session` was replaced with
/// refreshed credentials during the call, so callers can persist the new session.
pub trait SyncTransport {
    /// Describes the backend so the cycle can verify protocol and version compatibility.
    fn health(&self, server_url: &str) -> Result<ServerInfoResponse, SyncError>;

    /// Returns every notebook, folder, and preference change after `since_cursor`.
    fn pull_with_refresh(
        &self,
        session: &mut ActiveAccountSession,
        since_cursor: u64,
    ) -> Result<(SyncPullResponse, bool), SyncError>;

    /// Submits local changes; stale `base_version`s must come back as conflicts, not be applied.
    fn push_with_refresh(
        &self,
        session: &mut ActiveAccountSession,
        req: &SyncPushRequest,
    ) -> Result<(SyncPushResponse, bool), SyncError>;
}

impl SyncTransport for SyncHttpClient {
    fn health(&self, server_url: &str) -> Result<ServerInfoResponse, SyncError> {
        SyncHttpClient::health(self, server_url)
    }

    fn pull_with_refresh(
        &self,
        session: &mut ActiveAccountSession,
        since_cursor: u64,
    ) -> Result<(SyncPullResponse, bool), SyncError> {
        SyncHttpClient::pull_with_refresh(self, session, since_cursor)
    }

    fn push_with_refresh(
        &self,
        session: &mut ActiveAccountSession,
        req: &SyncPushRequest,
    ) -> Result<(SyncPushResponse, bool), SyncError> {
        SyncHttpClient::push_with_refresh(self, session, req)
    }
}
