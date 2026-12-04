//! Hot reload: watches the folder of `tasks.json` and signals changes.

use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Keeps the watcher alive; drop it to stop watching.
pub struct FileWatch {
    _debouncer: Debouncer<RecommendedWatcher>,
    pub changes: Receiver<()>,
}

/// Watches `file` (through its parent folder, since writes replace it by rename).
pub fn watch(file: &Path, ctx: egui::Context) -> notify::Result<FileWatch> {
    let (tx, rx): (Sender<()>, Receiver<()>) = channel();
    let name = file.file_name().map(|n| n.to_os_string());
    let mut debouncer = new_debouncer(DEBOUNCE, move |res: DebounceEventResult| {
        let relevant = match res {
            Ok(DebouncedEventBatch::Events(events)) => events
                .iter()
                .any(|e| e.path.file_name().map(|n| n.to_os_string()) == name),
            Ok(_) => true,
            Err(_) => false,
        };
        if relevant {
            let _ = tx.send(());
            ctx.request_repaint();
        }
    })?;
    let dir = file
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    debouncer
        .watcher()
        .watch(dir, RecursiveMode::NonRecursive)?;
    Ok(FileWatch {
        _debouncer: debouncer,
        changes: rx,
    })
}
