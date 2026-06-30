//! Host-side meta-stream consumer (slice F4) — "running belongs to running."
//!
//! The floor appends length-prefixed [`MetaEvent`] records to a file in the F3
//! bind-mount (`/work/meta.stream` inside the container); this module reads the
//! host side of that same file and decodes the records as they appear. It uses
//! the shared [`ck_rt::wire`] codec — one source of truth with the floor writer
//! — and **dependency-free std polling** (re-read the file, decode any newly
//! completed records) rather than an inotify crate: simpler, portable, no new
//! dependency, and enough for the bootstrap's tiny streams.

use std::path::{Path, PathBuf};

use ck_rt::MetaEvent;
use ck_rt::wire;

/// The meta-stream file name inside the bind-mount. The floor appends to
/// `/work/<META_STREAM_FILE>` in the container; the host reads the same file at
/// `<work_dir>/<META_STREAM_FILE>` through the mount.
pub const META_STREAM_FILE: &str = "meta.stream";

/// A `tail -f`-style reader over the host side of the meta-stream file. Each
/// [`poll`](StreamReader::poll) re-reads the file and decodes every record that
/// has become complete since the previous poll; a record still mid-write stays
/// buffered until its trailing bytes arrive.
#[derive(Debug)]
pub struct StreamReader {
    path: PathBuf,
    buffer: Vec<u8>,
    cursor: usize,
}

impl StreamReader {
    /// Open a reader over `path`. The file need not exist yet — the floor
    /// creates it on the first emit, and [`poll`](StreamReader::poll) simply
    /// returns nothing until then.
    #[must_use]
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            buffer: Vec::new(),
            cursor: 0,
        }
    }

    /// Re-read the file, then decode and return every record completed since the
    /// last poll. An absent or not-yet-grown file yields an empty `Vec`.
    pub fn poll(&mut self) -> Vec<MetaEvent> {
        if let Ok(bytes) = std::fs::read(&self.path)
            && bytes.len() > self.buffer.len()
        {
            self.buffer = bytes;
        }
        let mut events = Vec::new();
        while let Some((event, next)) = wire::read_record(&self.buffer, self.cursor) {
            self.cursor = next;
            events.push(event);
        }
        events
    }
}
