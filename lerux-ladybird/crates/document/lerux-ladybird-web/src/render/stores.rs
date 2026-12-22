//! Visits and bookmarks for one boot.
//!
//! Nothing here is written to a disk. The oldest entry drops once the list
//! holds 32.

use alloc::{string::String, vec::Vec};

const CAP: usize = 32;

/// One finished navigation.
pub struct Visit {
    pub url: String,
    pub title: String,
}

/// One saved page. `folder` is empty when the bookmark sits at the top.
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub folder: Option<String>,
}

pub struct Memory {
    visits: Vec<Visit>,
    bookmarks: Vec<Bookmark>,
}

impl Memory {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            visits: Vec::new(),
            bookmarks: Vec::new(),
        }
    }

    pub fn note(&mut self, url: &str, title: &str) {
        if url.is_empty() {
            return;
        }
        if self.visits.len() >= CAP {
            self.visits.remove(0);
        }
        self.visits.push(Visit {
            url: String::from(url),
            title: String::from(title),
        });
    }

    /// Replace the title of the latest visit when it is still `url`.
    pub fn retitle(&mut self, url: &str, title: &str) {
        let Some(last) = self.visits.last_mut() else {
            return;
        };
        if last.url == url {
            last.title = String::from(title);
        }
    }

    /// Save `url`. A second save of the same URL returns false.
    pub fn add(&mut self, url: &str, title: &str, folder: Option<&str>) -> bool {
        if url.is_empty() || self.bookmarks.iter().any(|mark| mark.url == url) {
            return false;
        }
        if self.bookmarks.len() >= CAP {
            return false;
        }
        self.bookmarks.push(Bookmark {
            url: String::from(url),
            title: String::from(title),
            folder: folder.map(String::from),
        });
        true
    }

    #[must_use]
    pub fn visits(&self) -> &[Visit] {
        &self.visits
    }

    #[must_use]
    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    /// Change the title of the bookmark for `url`.
    pub fn rename(&mut self, url: &str, title: &str) -> bool {
        let Some(mark) = self.bookmarks.iter_mut().find(|mark| mark.url == url) else {
            return false;
        };
        mark.title = String::from(title);
        true
    }

    /// Bar row `index` while `open` names the folder whose children are listed.
    ///
    /// The bool is true when the row is a folder. The string is the URL of a
    /// page row, or empty for a folder.
    #[must_use]
    pub fn bar_row(&self, open: Option<&str>, index: usize) -> Option<(bool, &str, &str)> {
        if let Some(folder) = open {
            if index == 0 {
                let name = self
                    .bookmarks
                    .iter()
                    .find_map(|mark| mark.folder.as_deref().filter(|name| *name == folder))?;
                return Some((true, "", name));
            }
            return self
                .bookmarks
                .iter()
                .filter(|mark| mark.folder.as_deref() == Some(folder))
                .nth(index - 1)
                .map(|mark| (false, mark.url.as_str(), mark.title.as_str()));
        }
        let mut folders = [""; 4];
        let mut folder_n = 0usize;
        let mut at = 0usize;
        for mark in &self.bookmarks {
            if let Some(folder) = mark.folder.as_deref() {
                if folders[..folder_n].contains(&folder) {
                    continue;
                }
                if at == index {
                    return Some((true, "", folder));
                }
                if folder_n < folders.len() {
                    folders[folder_n] = folder;
                    folder_n += 1;
                }
                at += 1;
                continue;
            }
            if at == index {
                return Some((false, mark.url.as_str(), mark.title.as_str()));
            }
            at += 1;
            if at == 4 {
                break;
            }
        }
        None
    }
}
