//! The items journal: one JSON line per write (all its events and the mail it
//! owes) and one per mail sent. A line cut short by a crash is skipped whole,
//! so half a write never applies. Each line reaches the disk before the call
//! that made it returns.
use super::{Sent, Write};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Record {
    Write(Box<Write>),
    Sent(Sent),
}

pub struct Journal {
    file: File,
    /// A write failed part way: the next one starts on a fresh line.
    torn: bool,
}

impl Journal {
    pub fn open(path: &Path) -> io::Result<(Journal, Vec<Record>)> {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let mut records = Vec::new();
        let mut skipped = 0;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str(line) {
                Ok(r) => records.push(r),
                Err(_) => skipped += 1,
            }
        }
        if skipped > 0 {
            let _ = writeln!(io::stderr(), "core: items journal {}: skipped {skipped} broken line(s)", path.display());
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let torn = !text.is_empty() && !text.ends_with('\n');
        Ok((Journal { file, torn }, records))
    }

    /// One record, one line, one write and sync.
    pub fn append(&mut self, record: &Record) -> io::Result<()> {
        let mut out = Vec::new();
        if self.torn {
            out.push(b'\n');
        }
        serde_json::to_writer(&mut out, record).map_err(io::Error::other)?;
        out.push(b'\n');
        let result = self.file.write_all(&out).and_then(|()| self.file.sync_data());
        self.torn = result.is_err();
        result
    }
}
