//! Document state for one open Markdown tab.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::markdown::{self, Document};

pub struct TabDocument {
    pub id: u64,
    pub path: PathBuf,
    pub title: String,
    pub source: String,
    pub parsed: Document,
    pub modified: Option<SystemTime>,
    pub file_len: u64,
    pub error: Option<String>,
    pub show_source: bool,
    pub scroll_to_block: Option<usize>,
}

impl TabDocument {
    pub fn open(id: u64, path: PathBuf) -> Self {
        let title = path
            .file_name()
            .map_or_else(|| path.display().to_string(), |s| s.to_string_lossy().into_owned());
        let mut doc = Self {
            id,
            path,
            title,
            source: String::new(),
            parsed: Document::default(),
            modified: None,
            file_len: 0,
            error: None,
            show_source: false,
            scroll_to_block: None,
        };
        doc.reload();
        doc
    }

    pub fn reload(&mut self) {
        let meta = std::fs::metadata(&self.path).ok();
        self.modified = meta.as_ref().and_then(|m| m.modified().ok());
        self.file_len = meta.as_ref().map_or(0, std::fs::Metadata::len);

        match std::fs::read_to_string(&self.path) {
            Ok(text) => {
                self.parsed = markdown::parse(&text);
                self.source = text;
                self.error = None;
            }
            Err(err) => {
                self.error = Some(format!("ファイルを読み込めません: {err}"));
            }
        }
    }

    /// Cheap metadata check (`stat`) used for auto-reload. Returns true if reloaded.
    pub fn reload_if_changed(&mut self) -> bool {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return false;
        };
        let modified = meta.modified().ok();
        let len = meta.len();
        if modified != self.modified || len != self.file_len {
            self.reload();
            true
        } else {
            false
        }
    }

    pub fn resolve_relative(&self, target: &str) -> Option<PathBuf> {
        let clean = target.split('#').next().unwrap_or(target);
        if clean.is_empty() {
            return None;
        }
        let path = Path::new(clean);
        let candidate = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.path.parent()?.join(path)
        };
        if candidate.is_file() {
            Some(crate::launch::strip_verbatim(
                candidate.canonicalize().unwrap_or(candidate),
            ))
        } else {
            None
        }
    }
}

/// Lists sibling Markdown files in the same directory as `path`, sorted by name.
pub fn sibling_markdown_files(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_markdown_path(p))
        .take(200)
        .collect();
    files.sort_by(|a, b| {
        let an = a.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let bn = b.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        an.cmp(&bn)
    });
    files
}

pub fn is_markdown_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("md")
                || ext.eq_ignore_ascii_case("markdown")
                || ext.eq_ignore_ascii_case("mkd")
                || ext.eq_ignore_ascii_case("mdown")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_extension_detection() {
        assert!(is_markdown_path(Path::new("README.md")));
        assert!(is_markdown_path(Path::new("guide.MARKDOWN")));
        assert!(!is_markdown_path(Path::new("main.rs")));
        assert!(!is_markdown_path(Path::new("LICENSE")));
    }
}
