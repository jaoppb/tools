//! The one check `spawn` and `cleanup` apply to a scratch directory.

use std::path::{Path, PathBuf};

use crate::domain::agents::scratch::{SHARED_ROOT, deletable};

/// Why `path` may not be a scratch directory: it, and where its links lead, must be strictly
/// inside [`SHARED_ROOT`] or one of `temps`. The path need not exist yet.
pub(super) fn check(path: &Path, temps: &[&Path]) -> Result<(), String> {
    let mut roots = vec![Path::new(SHARED_ROOT)];
    for temp in temps {
        if temp.is_absolute() && !roots.contains(temp) {
            roots.push(temp);
        }
    }
    let resolved_roots: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    if deletable(path, &roots) && resolve(path).is_some_and(|to| deletable(&to, &resolved_roots)) {
        return Ok(());
    }
    let shown: Vec<String> = roots
        .iter()
        .map(|root| root.display().to_string())
        .collect();
    Err(format!(
        "it is not a directory inside {}",
        shown.join(" or ")
    ))
}

/// `path` with the links of its existing part followed; `None` when one of them leads nowhere.
fn resolve(path: &Path) -> Option<PathBuf> {
    let existing = path
        .ancestors()
        .find(|part| part.symlink_metadata().is_ok())?;
    let rest = path.strip_prefix(existing).ok()?;
    Some(existing.canonicalize().ok()?.join(rest))
}
