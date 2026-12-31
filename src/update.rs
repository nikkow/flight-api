//! Tells whether a newer version of the program is published. Nothing is downloaded nor installed.

use std::fmt;

use serde_json::Value;

/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where a person finds the new versions.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// What is known about newer versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// Not looked for, as the settings ask.
    Unasked,
    Checking,
    Current,
    Available(String),
    /// GitHub did not answer, or not as expected.
    Unknown,
}

// The order of the fields is the order of comparison: `1.2.0-beta.1` comes before `1.2.0`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    numbers: [u64; 3],
    is_stable: bool,
    stage: Vec<Part>,
}

// Numbers come before words, as semantic versioning asks.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

impl Version {
    /// Reads `v1.2.3` or `1.2.3-beta.1`.
    fn parse(tag: &str) -> Option<Self> {
        let text = tag.strip_prefix('v').unwrap_or(tag);
        let (numbers, stage) = text.split_once('-').map_or((text, None), |(numbers, stage)| (numbers, Some(stage)));
        let numbers: Vec<u64> = numbers.split('.').map(|number| number.parse().ok()).collect::<Option<_>>()?;
        let stage = stage.map_or(Some(Vec::new()), |stage| stage.split('.').map(part).collect())?;
        Some(Self {
            numbers: numbers.try_into().ok()?,
            is_stable: stage.is_empty(),
            stage,
        })
    }
}

fn part(text: &str) -> Option<Part> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    Some(text.parse().map_or_else(|_| Part::Word(text.to_owned()), Part::Number))
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.numbers;
        write!(formatter, "{major}.{minor}.{patch}")?;
        for (index, part) in self.stage.iter().enumerate() {
            formatter.write_str(if index == 0 { "-" } else { "." })?;
            match part {
                Part::Number(number) => write!(formatter, "{number}")?,
                Part::Word(word) => formatter.write_str(word)?,
            }
        }
        Ok(())
    }
}

/// Compares `current` with the `releases` GitHub lists, pre-releases included when `prereleases` is set.
pub fn compare(current: &str, releases: &str, prereleases: bool) -> Update {
    let (Some(current), Ok(Value::Array(releases))) = (Version::parse(current), serde_json::from_str(releases)) else {
        return Update::Unknown;
    };
    let newest = releases
        .iter()
        .filter(|release| release["draft"] == false)
        .filter_map(|release| Some((release["prerelease"].as_bool()?, Version::parse(release["tag_name"].as_str()?)?)))
        // A version is stable only when both its mark and its number say so.
        .filter(|(marked, version)| prereleases || (!marked && version.is_stable))
        .map(|(_, version)| version)
        .max();
    match newest {
        Some(newest) if newest > current => Update::Available(newest.to_string()),
        _ => Update::Current,
    }
}

/// Asks GitHub. Takes up to a few seconds.
#[cfg(windows)]
pub fn check(prereleases: bool) -> Update {
    releases().map_or(Update::Unknown, |releases| compare(VERSION, &releases, prereleases))
}

#[cfg(windows)]
fn releases() -> Result<String, crate::https::Failure> {
    let path = env!("CARGO_PKG_REPOSITORY").replace("https://github.com", "/repos");
    crate::https::get("api.github.com", &format!("{path}/releases?per_page=30"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &str = r#"[
        {"tag_name": "v9.0.0", "draft": true, "prerelease": false},
        {"tag_name": "nightly", "draft": false, "prerelease": true},
        {"tag_name": "v0.3.0-beta.2", "draft": false, "prerelease": true},
        {"tag_name": "v0.3.0-beta.10", "draft": false, "prerelease": true},
        {"tag_name": "v0.2.0", "draft": false, "prerelease": false},
        {"tag_name": "v0.1.0", "draft": false, "prerelease": false}
    ]"#;

    fn available(version: &str) -> Update {
        Update::Available(version.to_owned())
    }

    #[test]
    fn follows_the_channel() {
        assert_eq!(compare("0.1.0", RELEASES, false), available("0.2.0"));
        assert_eq!(compare("0.1.0", RELEASES, true), available("0.3.0-beta.10"));
        assert_eq!(compare("0.2.0", RELEASES, false), Update::Current);
        assert_eq!(compare("0.3.0-beta.10", RELEASES, true), Update::Current);
    }

    #[test]
    fn offers_the_final_version_after_its_betas() {
        let releases = r#"[{"tag_name": "v0.3.0", "draft": false, "prerelease": false}]"#;
        assert_eq!(compare("0.3.0-beta.10", releases, true), available("0.3.0"));
        assert_eq!(compare("0.3.0-beta.10", releases, false), available("0.3.0"));
    }

    #[test]
    fn never_offers_a_beta_marked_as_stable() {
        let releases = r#"[{"tag_name": "v0.3.0-rc.1", "draft": false, "prerelease": false}]"#;
        assert_eq!(compare("0.1.0", releases, false), Update::Current);
    }

    #[test]
    fn tells_no_release_from_no_answer() {
        assert_eq!(compare("0.1.0", "[]", false), Update::Current);
        assert_eq!(compare("0.1.0", r#"{"message": "rate limit"}"#, false), Update::Unknown);
        assert_eq!(compare("0.1.0", "<html>", false), Update::Unknown);
    }

    #[test]
    fn knows_its_own_version() {
        assert!(Version::parse(VERSION).is_some());
        assert!(PAGE.starts_with("https://github.com/"));
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "asks GitHub"]
    fn reaches_github() {
        match releases() {
            Ok(releases) => assert_ne!(compare(VERSION, &releases, true), Update::Unknown, "{releases}"),
            // Too many requests from the address that the machines of the check share.
            Err(crate::https::Failure::Status(403 | 429)) => {}
            Err(failure) => panic!("{failure:?}"),
        }
    }
}
