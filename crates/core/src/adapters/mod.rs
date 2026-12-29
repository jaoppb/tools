//! The adapters of the sync port: `gh` for real, and a fake for tests; `git`, the manifest
//! editor and `sh` for the release flow.

#[cfg(feature = "agents")]
pub mod agents;
#[cfg(feature = "architecture")]
pub mod architecture;
pub mod design;
pub mod download;
pub mod git;
pub mod github;
#[cfg(feature = "agents")]
pub mod herdr;
pub mod manifest;
pub mod memory;
#[cfg(feature = "review")]
pub mod review;
pub mod shell;
