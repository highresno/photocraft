//! fork(smart-objects-io): a PSD or PSB written by Imagine names the build in its XMP
//! `xmp:CreatorTool` (Magnus 2026-12-17; UPSTREAM.md › Imagine files (.imagine) with build stamp).
//! The native file keeps its stamp in the manifest instead (`photocraft_doc::hr_builds`).

use std::borrow::Cow;

use photocraft_doc::Document;

use super::info::{find_attr, find_element};

/// `doc` with `xmp:CreatorTool` set to the running build, when it is known (an updater build);
/// otherwise `doc` unchanged.
pub(super) fn stamped(doc: &Document) -> Cow<'_, Document> {
    let Some(now) = photocraft_doc::hr_builds::current() else { return Cow::Borrowed(doc) };
    let mut owned = doc.clone();
    owned.metadata.xmp = Some(with_creator_tool(doc.metadata.xmp.as_deref(), &format!("Imagine {}", now.display())).into());
    Cow::Owned(owned)
}

/// `xmp` with every `xmp:CreatorTool` replaced by `tool` (a packet is made when there is none).
fn with_creator_tool(xmp: Option<&str>, tool: &str) -> String {
    const PROP: &str = "xmp:CreatorTool";
    let mut x = xmp.filter(|s| s.contains("</rdf:RDF>")).map(str::to_string).unwrap_or_else(|| {
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>".to_string()
    });
    while let Some((a, b, _)) = find_element(&x, PROP) {
        x.replace_range(a..b, "");
    }
    while let Some((a, b, _)) = find_attr(&x, PROP) {
        x.replace_range(a..b, "");
    }
    let escaped = tool.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let desc = format!("  <rdf:Description rdf:about=\"\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">\n   <{PROP}>{escaped}</{PROP}>\n  </rdf:Description>\n ");
    let at = x.rfind("</rdf:RDF>").unwrap_or(x.len());
    x.insert_str(at, &desc);
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creator_tool_is_replaced_not_added_twice() {
        let first = with_creator_tool(None, "Imagine a");
        let photoshop = first.replace("<rdf:Description rdf:about=\"\"", "<rdf:Description rdf:about=\"\" xmp:CreatorTool=\"Adobe Photoshop\"");
        let again = with_creator_tool(Some(&photoshop), "Imagine b");
        assert_eq!(again.matches("CreatorTool").count(), 2, "one element, open and close: {again}");
        assert!(again.contains("Imagine b") && !again.contains("Imagine a") && !again.contains("Adobe Photoshop"));
    }
}
