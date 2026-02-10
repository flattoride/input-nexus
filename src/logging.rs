use std::fs::create_dir_all;
use std::path::Path;

use tracing_subscriber::prelude::*;

pub fn init_tracing(log_dir: impl AsRef<Path>) {
    let dir = log_dir.as_ref();
    if let Some(parent) = dir.parent() {
        if let Err(err) = create_dir_all(parent) {
            eprintln!("failed to create log directory: {err}");
        }
    }
    let file_appender = tracing_appender::rolling::never(
        dir.parent().unwrap_or(dir),
        dir.file_name()
            .unwrap_or_else(|| "input-nexus.log".as_ref()),
    );
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(true)
        .with_thread_names(true)
        .with_target(false);
    let subscriber = tracing_subscriber::registry().with(fmt_layer);
    tracing::subscriber::set_global_default(subscriber).expect("set global tracing");
    std::mem::forget(guard);
}
