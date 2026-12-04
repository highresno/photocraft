//! fork: Magnus's own update channels (see FORK.md).
//!
//! Releases come only from `highresno/photocraft` on GitHub, never from storytold or the ArtCraft
//! catalog. Two channels:
//!
//! - **main**: published releases only.
//! - **experimental**: published releases and prereleases, whichever is newest.
//!
//! A build knows its channel from `PHOTOCRAFT_FORK_CHANNEL` at compile time (the publish script
//! sets it); the `PHOTOCRAFT_UPDATE_CHANNEL` environment variable overrides it at run time.
//! Version numbers are plain `X.Y.Z` with one counter for both channels
//! (`scripts/fork/publish.ps1`), so the newest build always has the highest number.

use std::sync::{Mutex, PoisonError};

/// The only repository releases are read from.
pub const REPO: &str = "highresno/photocraft";

/// An update channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Main,
    Experimental,
}

impl Channel {
    /// Reads a channel name; anything but `experimental` is main.
    pub fn parse(text: &str) -> Self {
        if text.trim().eq_ignore_ascii_case("experimental") { Self::Experimental } else { Self::Main }
    }

    /// The channel this copy follows.
    pub fn current() -> Self {
        match std::env::var("PHOTOCRAFT_UPDATE_CHANNEL") {
            Ok(v) if !v.trim().is_empty() => Self::parse(&v),
            _ => Self::parse(option_env!("PHOTOCRAFT_FORK_CHANNEL").unwrap_or("main")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Experimental => "experimental",
        }
    }
}

/// The last release a check found, with its assets and notes: the engine only keeps the version
/// and the page, and the installer and the notes window need the rest.
static LAST_FOUND: Mutex<Option<craft_update::Release>> = Mutex::new(None);

/// The release in GitHub's release list `json` that a copy running `running` on `channel` should
/// be offered, if any.
pub fn pick(json: &str, running: &str, channel: Channel) -> Result<Option<craft_update::Release>, String> {
    let newest = craft_update::release::parse_github_release_list(json, REPO, channel == Channel::Experimental)?;
    let running = craft_update::parse_version(running).ok_or("the running version is not a version number")?;
    Ok(newest.filter(|release| release.version.as_ref().is_some_and(|v| craft_update::is_newer(v, &running))))
}

/// Asks GitHub for the newest release on this copy's channel (blocking). Remembers what it found.
pub fn check(running: &str) -> Result<Option<craft_update::Release>, String> {
    let http = craft_update::Http::new("PhotoCraft-highres/Update")?;
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=30");
    let found = match http.get_api(&url, None)? {
        craft_update::http::Fetched::Body { text, .. } => pick(&text, running, Channel::current())?,
        craft_update::http::Fetched::RateLimited { .. } => return Err("GitHub's request limit was reached".into()),
        craft_update::http::Fetched::NotModified | craft_update::http::Fetched::NotFound => None,
    };
    *LAST_FOUND.lock().unwrap_or_else(PoisonError::into_inner) = found.clone();
    Ok(found)
}

/// The full release the last check found for `version` (`0.23.1004`), if it was that one.
pub fn found(version: &str) -> Option<craft_update::Release> {
    let last = LAST_FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    last.as_ref().filter(|r| r.version.as_ref().is_some_and(|v| v.to_string() == version)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> String {
        let release = |tag: &str, pre: bool| {
            format!(
                r#"{{"tag_name":"{tag}","name":"PhotoCraft {tag}","prerelease":{pre},"draft":false,"body":"notes for {tag}","html_url":"https://github.com/{REPO}/releases/tag/{tag}","assets":[]}}"#
            )
        };
        format!("[{},{},{}]", release("v0.23.1003", true), release("v0.23.1002", false), release("v0.23.1001", false))
    }

    #[test]
    fn main_skips_prereleases_and_experimental_takes_the_newest() {
        let main = pick(&list(), "0.23.1001", Channel::Main).unwrap().unwrap();
        assert_eq!(main.tag, "v0.23.1002");
        assert!(main.notes.contains("v0.23.1002"));
        let experimental = pick(&list(), "0.23.1001", Channel::Experimental).unwrap().unwrap();
        assert_eq!(experimental.tag, "v0.23.1003");
    }

    #[test]
    fn nothing_newer_is_no_offer() {
        assert!(pick(&list(), "0.23.1002", Channel::Main).unwrap().is_none());
        assert!(pick(&list(), "0.23.1003", Channel::Experimental).unwrap().is_none());
    }

    #[test]
    fn unknown_channel_names_are_main() {
        assert_eq!(Channel::parse("Experimental"), Channel::Experimental);
        assert_eq!(Channel::parse("beta"), Channel::Main);
    }
}
