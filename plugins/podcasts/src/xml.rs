//! A feed as a small element tree: RSS and Atom are read by name, never by position.
use quick_xml::{
    Reader,
    escape::resolve_predefined_entity,
    events::{BytesStart, Event},
};

const MAX_DEPTH: usize = 32;

#[derive(Debug, Default)]
pub struct Node {
    /// The qualified name (`itunes:image`).
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub kids: Vec<Node>,
}

impl Node {
    pub fn kid(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }

    pub fn each<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.kids.iter().filter(move |k| k.name == name)
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The trimmed text of the first child `name`, none when empty.
    pub fn text_of(&self, name: &str) -> Option<String> {
        let t = self.kid(name)?.text.trim();
        (!t.is_empty()).then(|| t.to_owned())
    }
}

fn element(e: &BytesStart) -> Result<Node, String> {
    let qname = e.name();
    let name: &str = qname.as_ref();
    let mut attrs = vec![];
    for a in e.attributes() {
        let a = a.map_err(|e| e.to_string())?;
        let key: &str = a.key.as_ref();
        let v = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| e.to_string())?;
        attrs.push((key.to_owned(), v.into_owned()));
    }
    Ok(Node {
        name: name.to_owned(),
        attrs,
        ..Node::default()
    })
}

/// The root element of `body`.
pub fn parse(body: &str) -> Result<Node, String> {
    let mut xml = Reader::from_str(body);
    let mut stack: Vec<Node> = vec![];
    let mut root = None;
    loop {
        match xml.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                if stack.len() >= MAX_DEPTH {
                    return Err("the document is nested too deep".into());
                }
                stack.push(element(&e)?);
            }
            Event::Empty(e) => {
                let n = element(&e)?;
                match stack.last_mut() {
                    Some(p) => p.kids.push(n),
                    None => root = Some(n),
                }
            }
            Event::Text(t) => push_text(&mut stack, t.as_ref()),
            Event::CData(t) => push_text(&mut stack, t.as_ref()),
            Event::GeneralRef(r) => {
                let name = r.as_ref().to_string();
                let mut buf = String::new();
                match r.resolve_char_ref() {
                    Ok(Some(c)) => buf.push(c),
                    _ => buf.push_str(resolve_predefined_entity(&name).unwrap_or_default()),
                }
                push_text(&mut stack, &buf);
            }
            Event::End(_) => {
                let n = stack.pop().ok_or("unbalanced document")?;
                match stack.last_mut() {
                    Some(p) => p.kids.push(n),
                    None => root = Some(n),
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    root.ok_or_else(|| "the document is empty".into())
}

fn push_text(stack: &mut [Node], t: &str) {
    if let Some(n) = stack.last_mut() {
        n.text.push_str(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nesting_entities_and_cdata() {
        let n = parse(r#"<a x="1&amp;2"><b>t &lt; <![CDATA[<u>]]></b><c/></a>"#).unwrap();
        assert_eq!(n.attr("x"), Some("1&2"));
        assert_eq!(n.text_of("b").as_deref(), Some("t < <u>"));
        assert!(n.kid("c").is_some());
    }

    #[test]
    fn rejects_an_empty_document() {
        assert!(parse("  ").is_err());
    }
}
