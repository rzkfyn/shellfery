use std::sync::Arc;

use crate::models::TransferProgress;

/// What the backend reports on its own threads.
pub enum Event {
    /// Terminal output of one session.
    SshData { session_id: String, data: String },
    /// The connection ended without the app asking for it.
    SshClosed { session_id: String },
    TransferProgress(TransferProgress),
}

/// Given by the host app. Called on backend threads, so it must not block.
pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;
