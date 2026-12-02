//! OPML, the subscription list podcast apps exchange.
use crate::xml;

/// The feed URLs of an OPML document, in order, each once.
pub fn feeds(body: &str) -> Result<Vec<String>, String> {
    let root = xml::parse(body)?;
    if root.name != "opml" {
        return Err("not an OPML document".into());
    }
    let mut out: Vec<String> = vec![];
    let mut stack = vec![&root];
    while let Some(n) = stack.pop() {
        stack.extend(n.kids.iter().rev());
        if n.name != "outline" {
            continue;
        }
        let url = n
            .attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("xmlUrl"))
            .map(|(_, v)| v.trim().to_owned());
        if let Some(u) = url.filter(|u| !u.is_empty() && !out.contains(u)) {
            out.push(u);
        }
    }
    Ok(out)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// An OPML 2.0 document listing `(title, feed url)` pairs.
pub fn build(shows: &[(String, String)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>Fliks podcasts</title></head>\n  <body>\n",
    );
    for (title, url) in shows {
        s.push_str(&format!(
            "    <outline type=\"rss\" text=\"{0}\" title=\"{0}\" xmlUrl=\"{1}\"/>\n",
            esc(title),
            esc(url)
        ));
    }
    s.push_str("  </body>\n</opml>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_round_trips() {
        let shows = vec![("A & B".to_owned(), "https://a.test/f?x=1&y=2".to_owned())];
        assert_eq!(feeds(&build(&shows)).unwrap(), ["https://a.test/f?x=1&y=2"]);
    }

    #[test]
    fn nested_outlines_and_duplicates() {
        let doc = r#"<opml><body><outline text="g"><outline xmlUrl="https://a.test/1"/>
            <outline xmlurl="https://a.test/2"/><outline xmlUrl="https://a.test/1"/></outline></body></opml>"#;
        assert_eq!(
            feeds(doc).unwrap(),
            ["https://a.test/1", "https://a.test/2"]
        );
    }

    #[test]
    fn another_document_is_refused() {
        assert!(feeds("<rss/>").is_err());
    }
}
