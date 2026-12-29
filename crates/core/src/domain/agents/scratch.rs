//! Which recorded scratch directory may be deleted.

use std::path::{Component, Path};

/// Whether `path` may be deleted: absolute, without `..`, and below `temp` but not `temp` itself.
#[must_use]
pub fn deletable(path: &Path, temp: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        && path.starts_with(temp)
        && path.components().count() > temp.components().count()
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;

    use super::deletable;

    #[test]
    fn only_a_directory_strictly_inside_the_temp_directory_is_deletable() {
        let temp = Path::new("/tmp");
        assert!(deletable(Path::new("/tmp/run/7"), temp));
        for path in [
            "/tmp",
            "/tmp/",
            "/tmp/a/../..",
            "/tmpx/a",
            "/home/a",
            "tmp/a",
            "/",
        ] {
            assert!(!deletable(Path::new(path), temp), "{path}");
        }
    }
}
