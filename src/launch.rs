//! Command line parsing: `ikmdview [file.md ...]` or `ikmdview --version`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub files: Vec<PathBuf>,
    pub notice: Option<String>,
}

/// Checked before `from_args` so `--version` never triggers single-instance handoff.
pub fn version_requested() -> bool {
    wants_version(&std::env::args().skip(1).collect::<Vec<_>>())
}

fn wants_version(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("--version" | "-V"))
}

pub fn from_args() -> Launch {
    let current = std::env::current_dir().unwrap_or_default();
    parse(std::env::args().skip(1).collect(), &current)
}

fn parse(args: Vec<String>, current: &Path) -> Launch {
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for arg in args {
        if arg.is_empty() {
            continue;
        }
        if arg.starts_with('-') {
            errors.push(format!("不明なオプションです: {arg}"));
            continue;
        }
        let path = Path::new(&arg);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            current.join(path)
        };
        if resolved.is_file() {
            files.push(strip_verbatim(resolved.canonicalize().unwrap_or(resolved)));
        } else if resolved.is_dir() {
            errors.push(format!("{} はファイルではありません", resolved.display()));
        } else {
            errors.push(format!("{} が見つかりません", resolved.display()));
        }
    }
    let notice = if errors.is_empty() {
        None
    } else {
        Some(errors.join(" / "))
    };
    Launch { files, notice }
}

/// `canonicalize` on Windows prefixes `\\?\`, which looks noisy in titles and tooltips.
pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_markdown_file() {
        let dir = std::env::temp_dir().join(format!("ikmdview-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("note.md");
        std::fs::write(&file, "# Hi").unwrap();

        let launch = parse(vec!["note.md".into()], &dir);
        assert!(launch.notice.is_none());
        assert_eq!(
            launch.files,
            vec![strip_verbatim(file.canonicalize().unwrap())]
        );

        let missing = parse(vec!["missing.md".into()], &dir);
        assert!(missing.files.is_empty());
        assert!(missing.notice.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_flag_is_recognized() {
        assert!(wants_version(&["--version".into()]));
        assert!(wants_version(&["-V".into()]));
        assert!(!wants_version(&[]));
        assert!(!wants_version(&["README.md".into()]));
    }
}
