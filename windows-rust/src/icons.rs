//! Read-only custom artwork. Only paths found directly in the data folder's
//! icons directory are opened. Query strings never become filesystem paths.
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io::Read,
    path::{Path, PathBuf},
};

#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

const MAX_SIZE: u64 = 512 * 1024;
const HEADER_SIZE: u64 = 12;

// Declaration order is the preference when several files have the same stem.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Format {
    Png,
    Webp,
    Jpg,
    Jpeg,
}

impl Format {
    fn parse(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            "jpg" => Some(Self::Jpg),
            "jpeg" => Some(Self::Jpeg),
            _ => None,
        }
    }

    fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Jpg | Self::Jpeg => "image/jpeg",
        }
    }

    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Webp => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
            Self::Jpg | Self::Jpeg => bytes.starts_with(b"\xff\xd8\xff"),
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.ends_with('.')
        && !name.contains("..")
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

fn plain(meta: &Metadata) -> bool {
    #[cfg(windows)]
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    !meta.is_symlink()
}

fn is_dir(dir: &Path) -> bool {
    dir.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && plain(&m))
}

struct Candidate {
    name: String,
    path: PathBuf,
    format: Format,
}

fn candidates(dir: &Path, exact: Option<&str>) -> Vec<Candidate> {
    if exact.is_some_and(|s| !valid_name(s)) || !is_dir(dir) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name();
            let (name, ext) = file.to_str()?.rsplit_once('.')?;
            if exact.is_some_and(|s| s != name) || !valid_name(name) {
                return None;
            }
            let format = Format::parse(ext)?;
            Some(Candidate {
                name: name.to_owned(),
                path: entry.path(),
                format,
            })
        })
        .collect()
}

impl Candidate {
    fn read(&self, limit: u64) -> Option<Vec<u8>> {
        let before = self.path.symlink_metadata().ok()?;
        if !plain(&before) || !before.is_file() || before.len() > MAX_SIZE {
            return None;
        }
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        let file = options.open(&self.path).ok()?;
        let opened = file.metadata().ok()?;
        if !plain(&opened)
            || !opened.is_file()
            || opened.len() > MAX_SIZE
            || !is_dir(self.path.parent()?)
        {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (before.dev(), before.ino()) != (opened.dev(), opened.ino()) {
                return None;
            }
        }
        // Bound the read even if the image is being replaced or growing.
        let mut bytes = Vec::with_capacity(opened.len().min(limit) as usize);
        file.take(limit).read_to_end(&mut bytes).ok()?;
        (bytes.len() as u64 == opened.len().min(limit) && self.format.matches(&bytes))
            .then_some(bytes)
    }
}

pub(crate) fn list(dir: &Path) -> BTreeSet<String> {
    candidates(dir, None)
        .into_iter()
        .filter(|c| c.read(HEADER_SIZE).is_some())
        .map(|c| c.name)
        .collect()
}

pub(crate) fn get(dir: &Path, name: &str) -> Option<(&'static str, Vec<u8>)> {
    let mut files = candidates(dir, Some(name));
    files.sort_unstable_by(|a, b| (a.format, &a.path).cmp(&(b.format, &b.path)));
    files.into_iter().find_map(|c| {
        let bytes = c.read(MAX_SIZE + 1)?;
        Some((c.format.mime(), bytes))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    #[test]
    fn rejects_invalid_names_and_incomplete_headers() {
        for name in [
            "", " ", ".", "a.", "..", "a..b", "../x", "a/b", "a\\b", "a:b", "\0", "a\n", "a\u{7f}",
        ] {
            assert!(!valid_name(name), "{name:?}");
        }
        assert!(valid_name("고급 철광석 Lv.1"));
        assert!(!Format::Png.matches(b"\x89PNG"));
        assert!(!Format::Webp.matches(b"RIFF\x00\x00\x00\x00WAVE"));
        assert!(!Format::Webp.matches(b"abcd\x00\x00\x00\x00WEBP"));
        assert!(!Format::Jpg.matches(b"\xff\xd8"));
    }

    #[test]
    fn exact_stem_and_size_limit_are_rechecked_on_each_read() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let file = dir.join("Ore Lv.1.PNG");
        let mut bytes = PNG.to_vec();
        bytes.resize(MAX_SIZE as usize, 0);
        fs::write(&file, &bytes).unwrap();
        assert_eq!(list(dir), BTreeSet::from(["Ore Lv.1".to_owned()]));
        assert_eq!(get(dir, "Ore Lv.1").unwrap().1, bytes);
        assert!(get(dir, "ore Lv.1").is_none());
        assert!(get(dir, "Ore").is_none());
        bytes.push(0);
        fs::write(&file, bytes).unwrap();
        assert!(get(dir, "Ore Lv.1").is_none());
        assert!(list(dir).is_empty());
    }

    #[test]
    fn ignores_invalid_higher_priority_file_and_non_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir(dir.join("망치.webp")).unwrap();
        fs::write(dir.join("망치.png"), b"\xff\xd8\xff").unwrap();
        fs::write(dir.join("망치.jpeg"), b"\xff\xd8\xff\xe1").unwrap();
        assert_eq!(
            get(dir, "망치"),
            Some(("image/jpeg", vec![255, 216, 255, 225]))
        );
        fs::write(dir.join("망치.jpeg"), b"not an image").unwrap();
        assert!(get(dir, "망치").is_none());
        assert!(list(dir).is_empty());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn refuses_linked_icon_directory() {
        #[cfg(unix)]
        use std::os::unix::fs::symlink as symlink_dir;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("icons");
        let other = tmp.path().join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("광석.png"), PNG).unwrap();
        let linked = symlink_dir(other, &dir);
        #[cfg(windows)]
        if linked
            .as_ref()
            .is_err_and(|e| e.raw_os_error() == Some(1314))
        {
            return;
        }
        linked.unwrap();
        assert!(list(&dir).is_empty());
        assert!(get(&dir, "광석").is_none());
    }
}
