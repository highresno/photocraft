//! fork(updater): no PhotoCraft branding in Magnus's Photo (UPSTREAM.md › No PhotoCraft branding). Text
//! shown to him says [`crate::APP_NAME`] where upstream says "PhotoCraft": every translated UI
//! string, the status bar and notices. Ids, files, settings folders and logs are unchanged.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

const UPSTREAM: &str = "PhotoCraft";

/// `s` with "PhotoCraft" replaced by the app's own name.
pub(crate) fn display(s: &str) -> Cow<'_, str> {
    if s.contains(UPSTREAM) { Cow::Owned(s.replace(UPSTREAM, crate::APP_NAME)) } else { Cow::Borrowed(s) }
}

/// [`display`] for a translation lookup, which hands out `&str`: each renamed string is made once
/// and kept. Bounded, since the renamed strings are the app's own fixed texts.
pub(crate) fn interned(s: &str) -> Option<&'static str> {
    if !s.contains(UPSTREAM) {
        return None;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(v) = map.get(s) {
        return Some(v);
    }
    if map.len() >= 4096 {
        return None;
    }
    let v: &'static str = Box::leak(display(s).into_owned().into_boxed_str());
    map.insert(s.to_owned(), v);
    Some(v)
}

#[cfg(test)]
mod tests {
    #[test]
    fn upstream_name_is_replaced_and_other_text_stays() {
        assert!(!super::display("About PhotoCraft").contains("PhotoCraft"));
        assert_eq!(super::display("Open a file"), "Open a file");
        assert_eq!(super::interned("Open a file"), None);
        assert_eq!(super::interned("PhotoCraft Defaults"), super::interned("PhotoCraft Defaults"));
    }
}
