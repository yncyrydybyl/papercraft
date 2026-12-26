//! Proves the sync cycle runs against a non-HTTP [`SyncTransport`] backend.

use std::cell::RefCell;

use papercraft_doc::Document;
use papercraft_sync::{
    ActiveAccountSession, PROTOCOL_VERSION, SyncBatch, SyncError, SyncTransport, run_sync_cycle,
};
use papercraft_sync_protocol::{
    LocalDiscoverySummary, RemoteNotebookRecord, ServerInfoResponse, SyncPullResponse,
    SyncPushRequest, SyncPushResponse, UserProfile, canonical_document_body_hash,
    canonical_document_hash, canonical_document_meta_hash,
};

/// Minimal in-memory backend: serves a fixed notebook list and records every call.
struct MemoryTransport {
    notebooks: Vec<RemoteNotebookRecord>,
    protocol_version: u32,
    calls: RefCell<Vec<String>>,
}

impl MemoryTransport {
    fn user() -> UserProfile {
        UserProfile {
            user_id: "u-mem".to_string(),
            email: None,
            username: "mem".to_string(),
            display_name: "Memory".to_string(),
            created_at_ms: 1,
            must_change_password: false,
        }
    }
}

impl SyncTransport for MemoryTransport {
    fn health(&self, _server_url: &str) -> Result<ServerInfoResponse, SyncError> {
        self.calls.borrow_mut().push("health".to_string());
        Ok(ServerInfoResponse {
            status: "ok".to_string(),
            service: "memory".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: self.protocol_version,
            registration_open: false,
            storage_engine: "memory".to_string(),
            max_notebook_bytes: 1_048_576,
            local_discovery: LocalDiscoverySummary::default(),
            server_id: None,
        })
    }

    fn pull_with_refresh(
        &self,
        _session: &mut ActiveAccountSession,
        since_cursor: u64,
    ) -> Result<(SyncPullResponse, bool), SyncError> {
        self.calls.borrow_mut().push(format!("pull:{since_cursor}"));
        let notebooks: Vec<RemoteNotebookRecord> = self
            .notebooks
            .iter()
            .filter(|record| record.cursor > since_cursor)
            .cloned()
            .collect();
        let server_cursor = self.notebooks.iter().map(|r| r.cursor).max().unwrap_or(0);
        Ok((
            SyncPullResponse {
                server_cursor,
                user: Self::user(),
                notebooks,
                folders: Vec::new(),
                studio_prefs: None,
            },
            false,
        ))
    }

    fn push_with_refresh(
        &self,
        _session: &mut ActiveAccountSession,
        req: &SyncPushRequest,
    ) -> Result<(SyncPushResponse, bool), SyncError> {
        self.calls
            .borrow_mut()
            .push(format!("push:{}", req.changes.len()));
        Err(SyncError::Network(
            "push is not expected in these tests".to_string(),
        ))
    }
}

fn session() -> ActiveAccountSession {
    ActiveAccountSession {
        server_url: "memory://local".to_string(),
        user: MemoryTransport::user(),
        access_token: "acc".to_string(),
        refresh_token: "ref".to_string(),
        access_expires_at_ms: 99_999,
        refresh_expires_at_ms: 99_999,
        device_name: "TestPC".to_string(),
        last_auth_ms: 1,
        server_id: None,
    }
}

fn empty_batch(client_cursor: u64) -> SyncBatch {
    SyncBatch {
        client_cursor,
        device_name: "TestPC".to_string(),
        local_docs: Vec::new(),
        tombstones: Vec::new(),
        folder_changes: Vec::new(),
        prefs_push: None,
        force_overwrite: false,
    }
}

fn remote_notebook(id: &str, cursor: u64) -> RemoteNotebookRecord {
    let doc = Document::default();
    RemoteNotebookRecord {
        notebook_id: id.to_string(),
        version: 1,
        cursor,
        deleted: false,
        updated_at_ms: 10,
        deleted_at_ms: None,
        title: "Remote".to_string(),
        content_hash: canonical_document_hash(&doc),
        body_hash: canonical_document_body_hash(&doc),
        meta_hash: canonical_document_meta_hash(&doc),
        meta_updated_at_ms: 10,
        document: Some(doc),
    }
}

#[test]
fn sync_cycle_downloads_from_a_custom_transport() {
    let transport = MemoryTransport {
        notebooks: vec![remote_notebook("nb-1", 3), remote_notebook("nb-2", 7)],
        protocol_version: PROTOCOL_VERSION,
        calls: RefCell::new(Vec::new()),
    };
    let mut session = session();

    let outcome = run_sync_cycle(&transport, &mut session, &empty_batch(3))
        .expect("cycle must succeed against the in-memory transport");

    assert_eq!(outcome.new_cursor, 7);
    assert_eq!(outcome.pushed_count, 0);
    let ids: Vec<&str> = outcome
        .downloaded_updates
        .iter()
        .map(|update| update.notebook_id.as_str())
        .collect();
    assert_eq!(ids, ["nb-2"], "only records after the client cursor");
    assert_eq!(*transport.calls.borrow(), ["health", "pull:3"]);
}

#[test]
fn incompatible_custom_transport_is_blocked_before_any_pull() {
    let transport = MemoryTransport {
        notebooks: vec![remote_notebook("nb-1", 3)],
        protocol_version: PROTOCOL_VERSION + 1,
        calls: RefCell::new(Vec::new()),
    };
    let mut session = session();

    let err = run_sync_cycle(&transport, &mut session, &empty_batch(0))
        .expect_err("a newer protocol must block the cycle");

    assert!(matches!(err, SyncError::IncompatibleServer(_)), "{err:?}");
    assert_eq!(*transport.calls.borrow(), ["health"]);
}
