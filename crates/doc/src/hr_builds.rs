//! fork(smart-objects-io): which Imagine build created and last saved a document (Magnus 2026-12-17;
//! UPSTREAM.md › Imagine files (.imagine) with build stamp). Saved in the native file, shown in File
//! Info, and compared on open so a file from a newer build is flagged.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// One Imagine build: the commit it was built from, its commit time (`YYYY-MM-DD HH:MM` UTC, so
/// two stamps compare as text) and the update channel it ran on (Stable or Experimental).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildStamp {
    pub commit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub channel: String,
}

impl BuildStamp {
    /// `abc123456 · 2026-12-17 16:40 · Experimental`, leaving out what is unknown.
    pub fn display(&self) -> String {
        let commit = &self.commit[..self.commit.len().min(9)];
        [commit, self.date.as_str(), self.channel.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// Whether `self` was built after `other`: by commit time, when both have one and the commits differ.
    pub fn newer_than(&self, other: &BuildStamp) -> bool {
        self.commit != other.commit && !self.date.is_empty() && !other.date.is_empty() && self.date > other.date
    }
}

/// The builds that created and last saved a document. Empty for documents from other apps and
/// from files saved before stamps existed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HrBuilds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<BuildStamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<BuildStamp>,
}

impl HrBuilds {
    pub fn is_empty(&self) -> bool {
        self.created.is_none() && self.saved.is_none()
    }

    /// The stamps a save by the running build writes: `created` stays (or becomes this build on a
    /// first save), `saved` becomes this build. Unchanged when no build is set (a dev run).
    pub fn stamped(&self) -> HrBuilds {
        let Some(now) = current() else { return self.clone() };
        HrBuilds { created: Some(self.created.clone().unwrap_or_else(|| now.clone())), saved: Some(now.clone()) }
    }
}

static CURRENT: OnceLock<BuildStamp> = OnceLock::new();

/// Sets the running build once at start (the updater knows its commit and channel). Later calls are ignored.
pub fn set_current(stamp: BuildStamp) {
    let _ = CURRENT.set(stamp);
}

/// The running build, when the app was started by the updater.
pub fn current() -> Option<&'static BuildStamp> {
    CURRENT.get()
}
