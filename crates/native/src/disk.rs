// SPDX-License-Identifier: MIT OR Apache-2.0
//! How much room an installed app takes. Only copies that are a thing of their own are measured:
//! an `AppImage` file or a macOS `.app` bundle. A package manager's files are spread over the
//! system and shared, so nothing is claimed for them.
//!
//! Invariants: the walk never follows a symbolic link, never reads past [`MAX_ENTRIES`] entries
//! and returns `None` rather than a partial number when it gives up.

use std::path::Path;

use nodalia_launcher_core::status::InstallSource;

/// The most files and folders one measurement looks at, so a damaged or hostile tree cannot make
/// it run for long.
const MAX_ENTRIES: usize = 200_000;

/// The size in bytes of what `source` installed at `location`, or `None` when it is not measured
/// here or cannot be read.
pub fn installed_size(source: InstallSource, location: &Path) -> Option<u64> {
    match source {
        InstallSource::AppImage | InstallSource::MacApp => tree_size(location),
        _ => None,
    }
}

/// The total size of the files under `root` (or of `root` itself, when it is one file).
fn tree_size(root: &Path) -> Option<u64> {
    let meta = std::fs::symlink_metadata(root).ok()?;
    if meta.is_file() {
        return Some(meta.len());
    }
    if !meta.is_dir() {
        return None;
    }
    let (mut total, mut seen) = (0u64, 0usize);
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).ok()?.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return None;
            }
            let meta = std::fs::symlink_metadata(entry.path()).ok()?;
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() {
                total = total.checked_add(meta.len())?;
            }
        }
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_its_own_length() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("App.AppImage");
        std::fs::write(&file, vec![0u8; 1234]).unwrap();
        assert_eq!(installed_size(InstallSource::AppImage, &file), Some(1234));
    }

    #[test]
    fn a_bundle_adds_up_every_file_inside() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Torno.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), vec![0u8; 100]).unwrap();
        std::fs::write(app.join("Contents/MacOS/Torno"), vec![0u8; 900]).unwrap();
        assert_eq!(installed_size(InstallSource::MacApp, &app), Some(1000));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_bundle_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("elsewhere");
        std::fs::write(&big, vec![0u8; 50_000]).unwrap();
        let app = dir.path().join("Luz.app");
        std::fs::create_dir_all(&app).unwrap();
        std::os::unix::fs::symlink(&big, app.join("link")).unwrap();
        std::fs::write(app.join("real"), vec![0u8; 10]).unwrap();
        assert_eq!(installed_size(InstallSource::MacApp, &app), Some(10));
    }

    #[test]
    fn package_installs_and_missing_paths_are_not_measured() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a"), b"x").unwrap();
        assert_eq!(installed_size(InstallSource::Deb, dir.path()), None);
        assert_eq!(installed_size(InstallSource::AppImage, &dir.path().join("missing")), None);
    }
}
