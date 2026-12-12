//! `[release.image]`: the container image tags of a release.
//!
//! A final release `X.Y.Z` is published as `X.Y.Z`, and, while [`Image::floating`] is on, as the
//! floating tags `X.Y` and `latest`. A release candidate `X.Y.Z-rc.N` is published only as itself,
//! so a candidate never moves a floating tag.

use super::ReleaseVersion;

/// The floating tag that follows the latest final release.
pub const LATEST: &str = "latest";

/// How the image tags of a release are derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Image {
    floating: bool,
}

impl Default for Image {
    fn default() -> Self {
        Self { floating: true }
    }
}

impl Image {
    /// These settings with the floating tags (`X.Y` and `latest`) on or off.
    #[must_use]
    pub const fn with_floating(self, floating: bool) -> Self {
        Self { floating }
    }

    /// Whether a final release also gets `X.Y` and `latest` (on by default).
    #[must_use]
    pub const fn floating(&self) -> bool {
        self.floating
    }

    /// The image tags of `version`, the exact one first.
    #[must_use]
    pub fn tags(&self, version: &ReleaseVersion) -> Vec<String> {
        let exact = version.to_string();
        if version.is_prerelease() || !self.floating {
            return vec![exact];
        }
        vec![
            exact,
            format!("{}.{}", version.major, version.minor),
            LATEST.to_owned(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::release::Version;

    fn tags(image: Image, version: &str) -> Vec<String> {
        image.tags(&Version::new(version).release().unwrap())
    }

    #[test]
    fn a_final_release_gets_the_exact_minor_and_latest_tags() {
        assert_eq!(tags(Image::default(), "1.2.3"), ["1.2.3", "1.2", "latest"]);
    }

    #[test]
    fn a_release_candidate_gets_only_its_own_tag() {
        assert_eq!(tags(Image::default(), "1.2.3-rc.4"), ["1.2.3-rc.4"]);
    }

    #[test]
    fn without_floating_a_final_release_gets_only_the_exact_tag() {
        assert_eq!(
            tags(Image::default().with_floating(false), "1.2.3"),
            ["1.2.3"]
        );
    }

    #[test]
    fn multi_digit_numbers_are_kept() {
        assert_eq!(
            tags(Image::default(), "10.20.30"),
            ["10.20.30", "10.20", "latest"]
        );
    }
}
