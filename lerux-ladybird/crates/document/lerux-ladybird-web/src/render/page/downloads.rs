//! Downloads kept in memory for this boot.
//!
//! This image has no disk. A finished download is a name and a size, not a file.

use alloc::{string::String, vec::Vec};

const CAP: usize = 8;

/// One in-memory download.
pub struct Download {
    pub name: String,
    pub url: String,
    /// POST fields kept for a retry. [`None`] is a GET.
    pub body: Option<String>,
    pub size: usize,
    pub failed: bool,
}

pub struct Downloads {
    items: Vec<Download>,
}

impl Downloads {
    #[expect(
        clippy::new_without_default,
        reason = "Default would be a second constructor for the same list"
    )]
    #[must_use]
    pub const fn new() -> Self {
        Self { items: Vec::new() }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Download> {
        self.items.get(index)
    }

    /// Record a finished or failed download. The oldest drops at eight.
    pub fn record(&mut self, name: &str, url: &str, body: Option<&str>, size: usize, failed: bool) {
        if self.items.len() >= CAP {
            self.items.remove(0);
        }
        self.items.push(Download {
            name: String::from(name),
            url: String::from(url),
            body: body.map(String::from),
            size,
            failed,
        });
    }

    /// Mark `index` failed so a later retry can replace it.
    pub fn fail(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.failed = true;
        }
    }

    /// Clear the failed flag and store the new size.
    pub fn retry(&mut self, index: usize, size: usize, failed: bool) {
        if let Some(item) = self.items.get_mut(index) {
            item.size = size;
            item.failed = failed;
        }
    }
}

/// A path that names a download rather than a document.
#[must_use]
pub fn is_download(path: &str) -> bool {
    has_ext(path, "bin") || has_ext(path, "zip") || has_ext(path, "pdf")
}

fn has_ext(path: &str, ext: &str) -> bool {
    let Some(dot) = path.rfind('.') else {
        return false;
    };
    path[dot + 1..].eq_ignore_ascii_case(ext) && !path[dot + 1..].contains('/')
}
