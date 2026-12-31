use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

use crate::error::{DefError, DefResult};
use crate::session::Session;

use super::http::resolve_path;

/// Where a script's files are, and whether it may read them. Every file named
/// by a script is read through here or `snapshots`, except for `file(...)`
/// variables and modules, which check the session's permissions themselves.
#[derive(Clone, Copy)]
pub(super) struct Files<'a> {
    pub(super) base_dir: &'a Path,
    pub(super) session: &'a Session,
}

impl Files<'_> {
    /// Reads a file, returning its text and the path to show in errors.
    /// `method` names the caller in errors.
    pub(super) fn read(&self, method: &str, path: &str) -> DefResult<(String, String)> {
        let path = resolve_path(self.base_dir, path);
        self.session.permissions.check_read(&path)?;
        let shown = path.display().to_string();
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok((text, shown)),
            Err(error) => Err(DefError::runtime(format!("{method} failed to read '{shown}': {error}"))),
        }
    }
}

#[derive(Debug)]
pub(super) struct ReaderState {
    pub(super) reader: BufReader<File>,
}

#[derive(Debug)]
pub(super) enum FileState {
    Read(ReaderState),
    Write(BufWriter<File>),
    Append(BufWriter<File>),
    /// dry-run WRITE/APPEND: nothing touches disk
    DryRunStub,
}
