//! The files of a workspace, read and parsed once for every check.

use std::path::{Path, PathBuf};

use syn::visit::Visit;
use syn::{ItemMod, ItemStruct};

use super::CheckError;
use crate::domain::architecture::Architecture;

/// A Rust source file with its text and its syntax tree.
#[derive(Debug)]
pub struct SourceFile {
    path: String,
    text: String,
    syntax: syn::File,
}

impl SourceFile {
    /// Parses `text`, the contents of the file at `path` relative to the root (`/`-separated).
    ///
    /// # Errors
    ///
    /// [`CheckError::Syntax`] when `text` is not valid Rust.
    pub fn parse(path: &str, text: String) -> Result<Self, CheckError> {
        let syntax = syn::parse_file(&text).map_err(|source| CheckError::Syntax {
            path: PathBuf::from(path),
            source,
        })?;
        Ok(Self {
            path: path.to_owned(),
            text,
            syntax,
        })
    }

    /// The path relative to the root.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The file contents.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The syntax tree.
    #[must_use]
    pub const fn syntax(&self) -> &syn::File {
        &self.syntax
    }

    /// Every struct outside `#[cfg(test)]` modules, nested ones included.
    #[must_use]
    pub fn structs(&self) -> Vec<&ItemStruct> {
        let mut collector = StructCollector::default();
        collector.visit_file(&self.syntax);
        collector.structs
    }
}

/// Whether `item` is a module compiled only for tests.
#[must_use]
pub fn is_test_module(item: &ItemMod) -> bool {
    item.attrs.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == "test")
    })
}

#[derive(Default)]
struct StructCollector<'ast> {
    structs: Vec<&'ast ItemStruct>,
}

impl<'ast> Visit<'ast> for StructCollector<'ast> {
    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_test_module(item) {
            syn::visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_struct(&mut self, item: &'ast ItemStruct) {
        self.structs.push(item);
        syn::visit::visit_item_struct(self, item);
    }
}

/// A parsed `Cargo.toml`.
#[derive(Debug)]
pub struct Manifest {
    path: String,
    table: toml::Table,
}

impl Manifest {
    /// Parses `text`, the contents of the manifest at `path` relative to the root.
    ///
    /// # Errors
    ///
    /// [`CheckError::Manifest`] when `text` is not valid TOML.
    pub fn parse(path: &str, text: &str) -> Result<Self, CheckError> {
        let table = text.parse().map_err(|source| CheckError::Manifest {
            path: PathBuf::from(path),
            source,
        })?;
        Ok(Self {
            path: path.to_owned(),
            table,
        })
    }

    /// The path relative to the root.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The parsed document.
    #[must_use]
    pub const fn table(&self) -> &toml::Table {
        &self.table
    }

    /// Whether this is the workspace root manifest.
    #[must_use]
    pub fn is_root(&self) -> bool {
        self.path == "Cargo.toml"
    }
}

/// Every Rust file and manifest under a root.
#[derive(Debug, Default)]
pub struct Workspace {
    sources: Vec<SourceFile>,
    manifests: Vec<Manifest>,
}

impl Workspace {
    /// A workspace made of already parsed files.
    #[must_use]
    pub const fn new(sources: Vec<SourceFile>, manifests: Vec<Manifest>) -> Self {
        Self { sources, manifests }
    }

    /// Reads every `.rs` file and `Cargo.toml` under the configured roots, and the root
    /// `Cargo.toml`. Directories named in `skip_dirs` and hidden ones are skipped.
    ///
    /// # Errors
    ///
    /// [`CheckError`] when a file cannot be read or parsed.
    pub fn open(root: &Path, settings: &Architecture) -> Result<Self, CheckError> {
        let mut files = vec!["Cargo.toml".to_owned()];
        for top in settings.roots() {
            if root.join(top).is_dir() {
                walk(root, top, settings, &mut files)?;
            }
        }
        let mut workspace = Self::default();
        for relative in &files {
            workspace.add(root, relative)?;
        }
        Ok(workspace)
    }

    fn add(&mut self, root: &Path, relative: &str) -> Result<(), CheckError> {
        let path = root.join(relative);
        let text = std::fs::read_to_string(&path).map_err(|source| CheckError::Read {
            path: PathBuf::from(relative),
            source,
        })?;
        if Path::new(relative)
            .extension()
            .is_some_and(|extension| extension == "rs")
        {
            self.sources.push(SourceFile::parse(relative, text)?);
        } else {
            self.manifests.push(Manifest::parse(relative, &text)?);
        }
        Ok(())
    }

    /// The Rust sources.
    #[must_use]
    pub fn sources(&self) -> &[SourceFile] {
        &self.sources
    }

    /// The manifests.
    #[must_use]
    pub fn manifests(&self) -> &[Manifest] {
        &self.manifests
    }
}

/// Collects the wanted files under `relative`, as `/`-separated paths relative to `root`.
fn walk(
    root: &Path,
    relative: &str,
    settings: &Architecture,
    files: &mut Vec<String>,
) -> Result<(), CheckError> {
    let read = |source| CheckError::Read {
        path: PathBuf::from(relative),
        source,
    };
    let mut names = Vec::new();
    for entry in std::fs::read_dir(root.join(relative)).map_err(read)? {
        let entry = entry.map_err(read)?;
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_owned());
        }
    }
    names.sort();
    for name in names {
        let path = format!("{relative}/{name}");
        if root.join(&path).is_dir() {
            if !name.starts_with('.') && !settings.skip_dirs().contains(&name) {
                walk(root, &path, settings, files)?;
            }
        } else if name == "Cargo.toml" || name.ends_with(".rs") {
            files.push(path);
        }
    }
    Ok(())
}
