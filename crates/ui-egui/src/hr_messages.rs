//! fork(shell): what an error or a warning says to Magnus. The engine's messages name commands, file
//! parts and log files, and word one thing several ways; every place that shows one (status text,
//! notices, error boxes) shows [`plain`] of it instead. The messages themselves are unchanged, for
//! automation and logs (UPSTREAM.md › Fixes from the full app test).

/// `s` in plain words.
pub(crate) fn plain(s: &str) -> String {
    let s = crate::hr_app_name::display(s);
    if let Some(locked) = locked(&s) {
        return locked;
    }
    // "x.imagine: corrupt .pcraft bundle: zip end-of-central-directory not found"
    for (from, to) in [
        ("corrupt .pcraft bundle", "the file is damaged and can't be opened"),
        ("bundle written by a newer version", "the file was saved by a newer version of the app"),
    ] {
        if let Some((before, _)) = s.split_once(from) {
            return sentence(&format!("{before}{to}"));
        }
    }
    // "invalid parameters for `vector.smoothAlong`: nothing to smooth there"
    let mut out = s.into_owned();
    if let Some((before, rest)) = out.split_once("invalid parameters for `")
        && let Some((_, why)) = rest.split_once("`: ")
    {
        out = format!("{before}{why}");
    }
    // "… (log: C:\…\generative-fill.log)": the log stays where it is, the reader doesn't need it.
    if let Some(at) = out.find(" (log: ")
        && let Some(end) = out[at..].rfind(')')
    {
        out.replace_range(at..=at + end, "");
    }
    sentence(&out)
}

/// The one wording for a locked layer (`photocraft_engine::hr_lock_guard::locked_message`).
fn locked(s: &str) -> Option<String> {
    let head = s.trim_end_matches('.');
    let head = head.strip_suffix(" is locked").or_else(|| head.strip_suffix(" is position-locked"))?;
    let name = head.strip_suffix('"')?;
    let at = name.rfind("ayer \"")?;
    // "the transparency of layer …" is about that lock alone.
    if name[..at].contains("transparency") {
        return None;
    }
    Some(photocraft_engine::hr_lock_guard::locked_message(&name[at + "ayer \"".len()..]))
}

/// `s` starting with a capital, unless it starts with a file name or other text of its own.
fn sentence(s: &str) -> String {
    let word = s.split([' ', ':']).next().unwrap_or("");
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if word.chars().all(|c| c.is_ascii_lowercase()) => c.to_uppercase().chain(chars).collect(),
        _ => s.to_string(),
    }
}

/// Whether a warning about a saved file is worth a notice: that a flat format (PNG, JPEG) keeps no
/// layers is what the format is, not news on every save.
pub(crate) fn worth_saying(warning: &str) -> bool {
    !warning.contains("layer(s) flattened;")
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn a_locked_layer_has_one_wording() {
        for s in [
            "Could not complete your request because the layer \"L2\" is locked",
            "layer \"L2\" is position-locked",
            "layer \"L2\" is locked",
            "Free Transform: the layer \"L2\" is locked.",
            "Layer \"L2\" is locked",
        ] {
            assert_eq!(plain(s), "Layer \"L2\" is locked");
        }
    }

    #[test]
    fn technical_parts_are_left_out() {
        assert_eq!(plain("invalid parameters for `vector.smoothAlong`: nothing to smooth there"), "Nothing to smooth there");
        assert_eq!(plain("a.imagine: corrupt .pcraft bundle: zip end-of-central-directory not found"), "a.imagine: the file is damaged and can't be opened");
        assert_eq!(plain("Generative Fill failed: no key (log: C:\\x\\generative-fill.log)"), "Generative Fill failed: no key");
        assert_eq!(plain("Saved 1.png"), "Saved 1.png");
    }
}
