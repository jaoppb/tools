//! The adapters of the sync port: `gh` for real, and a fake for tests; `git` and the manifest
//! editor for the release flow.

pub mod git;
pub mod github;
pub mod manifest;
pub mod memory;
