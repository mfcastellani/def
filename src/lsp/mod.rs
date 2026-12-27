//! `def lsp` — a diagnostics-only Language Server over stdio.
//!
//! Mirrors `def check` (lex, parse, dry-run interpret), but fed from the
//! editor's in-memory buffer on every edit instead of once from argv. See
//! `diagnostics.rs` for the DefError -> Diagnostic adapter and `uri.rs` for
//! the URI <-> path helper.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};

use lsp_server::{Connection, Message};
use lsp_types::{
    notification::{
        DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument,
        Notification as _,
    },
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    ServerCapabilities, TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
};

mod diagnostics;
mod uri;

const DEBOUNCE: Duration = Duration::from_millis(300);
const CHECK_TIMEOUT: Duration = Duration::from_secs(3);

pub fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (connection, io_threads) = Connection::stdio();

    let server_capabilities = serde_json::to_value(ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        ..Default::default()
    })?;
    connection.initialize(server_capabilities)?;

    // `connection` is moved in and must be fully dropped (releasing the
    // original Sender) before `io_threads.join()` below, or the writer
    // thread never sees the channel close and join() hangs forever.
    main_loop(connection)?;

    io_threads.join()?;
    Ok(())
}

fn main_loop(connection: Connection) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Only ever touched from this single loop thread — no lock needed.
    // Keyed by the URI's text: `Uri` has interior mutability, so it is not a
    // sound map key.
    let mut generations: HashMap<String, Arc<AtomicU64>> = HashMap::new();

    for msg in &connection.receiver {
        match msg {
            Message::Request(req) => {
                if connection.handle_shutdown(&req)? {
                    return Ok(());
                }
                // v1 is diagnostics-only: no hover/completion/etc. Requests
                // for capabilities we don't advertise are simply ignored;
                // clients only send requests matching advertised capabilities.
            }
            Message::Notification(not) => match not.method.as_str() {
                DidOpenTextDocument::METHOD => {
                    let params: DidOpenTextDocumentParams = serde_json::from_value(not.params)?;
                    let uri = params.text_document.uri;
                    let version = params.text_document.version;
                    let text = params.text_document.text;
                    schedule_check(&connection, &mut generations, uri, version, text);
                }
                DidChangeTextDocument::METHOD => {
                    let params: DidChangeTextDocumentParams = serde_json::from_value(not.params)?;
                    let uri = params.text_document.uri;
                    let version = params.text_document.version;
                    // FULL sync: exactly one change event, its .text is the whole document.
                    let Some(change) = params.content_changes.into_iter().next() else {
                        continue;
                    };
                    schedule_check(&connection, &mut generations, uri, version, change.text);
                }
                DidCloseTextDocument::METHOD => {
                    let params: DidCloseTextDocumentParams = serde_json::from_value(not.params)?;
                    let uri = params.text_document.uri;
                    if let Some(generation) = generations.remove(uri.as_str()) {
                        generation.fetch_add(1, Ordering::SeqCst); // invalidate any in-flight check
                    }
                    diagnostics::publish(&connection.sender, uri, None, vec![]);
                }
                "exit" => return Ok(()),
                _ => {}
            },
            Message::Response(_) => {}
        }
    }
    Ok(())
}

/// Bumps this document's generation, then spawns the debounce+timeout
/// coordinator thread. Called uniformly from didOpen and didChange.
fn schedule_check(
    connection: &Connection,
    generations: &mut HashMap<String, Arc<AtomicU64>>,
    uri: Uri,
    version: i32,
    text: String,
) {
    let generation = generations
        .entry(uri.as_str().to_string())
        .or_insert_with(|| Arc::new(AtomicU64::new(0)))
        .clone();
    let my_generation = generation.fetch_add(1, Ordering::SeqCst) + 1;

    let sender = connection.sender.clone();
    let base_dir = uri::to_path(&uri)
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let label = uri.as_str().to_string(); // only used for error-message text

    thread::spawn(move || {
        thread::sleep(DEBOUNCE);
        if generation.load(Ordering::SeqCst) != my_generation {
            return; // superseded by a newer edit before the debounce elapsed
        }

        let (tx, rx) = mpsc::sync_channel(1);
        let worker_text = text.clone();
        let worker_base_dir = base_dir.clone();
        let worker_label = label.clone();
        thread::spawn(move || {
            let result = crate::checker::check_source(
                &worker_text,
                &worker_base_dir,
                &worker_label,
                HashMap::new(), // v1: no --param equivalent, see docs
            );
            // If this send fails, the coordinator already gave up after
            // CHECK_TIMEOUT and dropped `rx` — this thread's result is
            // simply discarded (Rust cannot force-kill a running thread,
            // so it still runs to completion with no one listening).
            let _ = tx.send(result);
        });

        match rx.recv_timeout(CHECK_TIMEOUT) {
            Ok(result) => {
                if generation.load(Ordering::SeqCst) != my_generation {
                    return; // a newer edit landed while the check was running
                }
                let diags = result
                    .diagnostics
                    .iter()
                    .map(|d| diagnostics::from_diagnostic(d, &text, &label))
                    .collect();
                diagnostics::publish(&sender, uri, Some(version), diags);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if generation.load(Ordering::SeqCst) != my_generation {
                    return;
                }
                diagnostics::publish(
                    &sender,
                    uri,
                    Some(version),
                    vec![diagnostics::timeout_warning(CHECK_TIMEOUT.as_millis() as u64)],
                );
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {} // worker panicked; nothing to publish
        }
    });
}
