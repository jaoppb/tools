//! Downloading a file for the release flow (`curl`) and hashing it: the checksums of the Arch
//! PKGBUILDs.

use std::io::ErrorKind;
use std::process::Command;

use sha2::{Digest, Sha256};

/// Something that can download a URL; tests replace it.
pub trait Download {
    /// The body at `url`.
    ///
    /// # Errors
    ///
    /// Returns a message when the download fails.
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// Downloads with `curl -fsSL`, following redirects and failing on an HTTP error.
#[derive(Debug, Clone, Copy, Default)]
pub struct Curl;

impl Download for Curl {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let output = Command::new("curl")
            .args(["-fsSL", "--", url])
            .output()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => "curl is not on the PATH".to_owned(),
                _ => format!("cannot run curl: {error}"),
            })?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(format!(
                "cannot download {url} ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

/// The SHA-256 of `bytes` as 64 lowercase hex digits.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_known_input() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
