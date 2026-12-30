//! Which recorded scratch directory may be deleted.

use std::path::{Component, Path};

/// The temporary directory that is a scratch root whatever `TMPDIR` says.
pub const SHARED_ROOT: &str = "/tmp";

/// Whether `path` may be deleted: absolute, without `..`, and below one of `roots` but not
/// that root itself. A root that is not absolute allows nothing.
#[must_use]
pub fn deletable<P: AsRef<Path>>(path: &Path, roots: &[P]) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        && roots.iter().map(AsRef::as_ref).any(|root| {
            root.is_absolute()
                && path.starts_with(root)
                && path.components().count() > root.components().count()
        })
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;

    use super::deletable;

    #[test]
    fn only_a_directory_strictly_inside_the_temp_directory_is_deletable() {
        let roots = [Path::new("/tmp")];
        assert!(deletable(Path::new("/tmp/run/7"), &roots));
        for path in [
            "/tmp",
            "/tmp/",
            "/tmp/a/../..",
            "/tmpx/a",
            "/home/a",
            "tmp/a",
            "/",
        ] {
            assert!(!deletable(Path::new(path), &roots), "{path}");
        }
    }

    #[test]
    fn any_absolute_root_allows_and_a_relative_or_empty_one_never_does() {
        let path = Path::new("/var/scratch/7");
        assert!(deletable(path, &["/tmp", "/var/scratch"]));
        assert!(!deletable(path, &["", "var", "/tmp"]));
    }
}
