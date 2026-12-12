//! The adapters of the sync port: `gh` for real, and a fake for tests; `git`, the manifest
//! editor and `sh` for the release flow.

pub mod design;
pub mod git;
pub mod github;
pub mod manifest;
pub mod memory;
pub mod shell;
