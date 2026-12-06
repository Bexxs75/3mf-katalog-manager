//! Small, strict XML reader and writer.
//!
//! Written for untrusted input: there is no DTD support at all (a `<!DOCTYPE` is an error),
//! only the five predefined entities and numeric character references are expanded, nesting
//! depth and node count are limited, and nothing is ever fetched from outside the document.

use crate::error::{Error, Result};
use std::borrow::Cow;

/// One attribute: qualified name (prefix included) and unescaped value, in document order.
pub type Attr = (String, String);

/// An element kept as a tree. Qualified names are stored verbatim (`p:UUID`, `slic3rpe:Version3mf`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlElement {
    pub name: String,
    pub attrs: Vec<Attr>,
    pub children: Vec<XmlNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
    CData(String),
    Comment(String),
    /// Processing instruction, raw content between `<?` and `?>`.
    Pi(String),
}

/// A whole XML part kept as a tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlDocument {
    /// Raw content of the XML declaration (`version="1.0" encoding="UTF-8"`), if present.
    pub decl: Option<String>,
    /// Comments and processing instructions before the root element.
    pub before: Vec<XmlNode>,
    pub root: XmlElement,
    /// Comments and processing instructions after the root element.
    pub after: Vec<XmlNode>,
}

impl XmlElement {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Builder: adds an attribute.
    pub fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.attrs.push((name.to_owned(), value.into()));
        self
    }

    /// Builder: adds a child element.
    pub fn child(mut self, el: XmlElement) -> Self {
        self.children.push(XmlNode::Element(el));
        self
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        attr(&self.attrs, name)
    }

    /// Sets or adds an attribute, keeping the position of an existing one.
    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        set_attr(&mut self.attrs, name, value);
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.retain(|(n, _)| n != name);
    }

    /// Child elements in order.
    pub fn elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.children.iter().filter_map(|c| match c {
            XmlNode::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut XmlElement> {
        self.children.iter_mut().filter_map(|c| match c {
            XmlNode::Element(e) => Some(e),
            _ => None,
        })
    }

    /// Child elements with the given qualified name.
    pub fn elements_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlElement> {
        self.elements().filter(move |e| e.name == name)
    }

    pub fn first(&self, name: &str) -> Option<&XmlElement> {
        self.elements().find(|e| e.name == name)
    }

    /// Concatenated text and CDATA content of the direct children.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for c in &self.children {
            match c {
                XmlNode::Text(t) | XmlNode::CData(t) => s.push_str(t),
                _ => {}
            }
        }
        s
    }

    pub fn push(&mut self, el: XmlElement) {
        self.children.push(XmlNode::Element(el));
    }
}

/// Attribute lookup in an attribute list.
pub fn attr<'a>(attrs: &'a [Attr], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// Attribute lookup by local name: matches `name` and any `prefix:name`.
pub fn attr_local<'a>(attrs: &'a [Attr], local: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| local_name(n) == local)
        .map(|(_, v)| v.as_str())
}

pub fn set_attr(attrs: &mut Vec<Attr>, name: &str, value: impl Into<String>) {
    let value = value.into();
    match attrs.iter_mut().find(|(n, _)| n == name) {
        Some(a) => a.1 = value,
        None => attrs.push((name.to_owned(), value)),
    }
}

/// Part of a qualified name after the prefix.
pub fn local_name(qname: &str) -> &str {
    match qname.rfind(':') {
        Some(i) => &qname[i + 1..],
        None => qname,
    }
}

// ---------------------------------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------------------------------

/// Turns the bytes of an XML part into text. UTF-8 (with or without BOM) and UTF-16 with BOM are accepted.
pub fn decode<'a>(bytes: &'a [u8], part: &str) -> Result<Cow<'a, str>> {
    let bad = |msg: &str| Error::Xml {
        part: part.to_owned(),
        pos: 0,
        msg: msg.to_owned(),
    };
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(rest)
            .map(Cow::Borrowed)
            .map_err(|e| Error::Xml {
                part: part.to_owned(),
                pos: e.valid_up_to() + 3,
                msg: "invalid UTF-8".into(),
            });
    }
    let utf16 = |rest: &[u8], le: bool| -> Result<Cow<'a, str>> {
        let (pairs, odd) = rest.as_chunks::<2>();
        if !odd.is_empty() {
            return Err(bad("odd length of UTF-16 text"));
        }
        let units = pairs.iter().map(|c| {
            if le {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
            }
        });
        let s: std::result::Result<String, _> = char::decode_utf16(units).collect();
        s.map(Cow::Owned).map_err(|_| bad("invalid UTF-16"))
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, false);
    }
    std::str::from_utf8(bytes)
        .map(Cow::Borrowed)
        .map_err(|e| Error::Xml {
            part: part.to_owned(),
            pos: e.valid_up_to(),
            msg: "invalid UTF-8".into(),
        })
}

// ---------------------------------------------------------------------------------------------
// Tokenizer
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Token<'a> {
    Decl(&'a str),
    Pi(&'a str),
    Comment(&'a str),
    CData(&'a str),
    /// `attrs` is the raw text between the element name and the closing `>` or `/>`.
    Start {
        name: &'a str,
        attrs: &'a str,
        empty: bool,
    },
    End(&'a str),
    /// Raw (still escaped) character data.
    Text(&'a str),
    Eof,
}

pub(crate) struct Tokenizer<'a> {
    src: &'a str,
    pos: usize,
    part: &'a str,
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.bytes().any(|b| {
            is_ws(b)
                || matches!(
                    b,
                    b'<' | b'>' | b'&' | b'"' | b'\'' | b'=' | b'/' | b'!' | b'?'
                )
        })
        && !name.as_bytes()[0].is_ascii_digit()
        && name.as_bytes()[0] != b'-'
        && name.as_bytes()[0] != b'.'
}

impl<'a> Tokenizer<'a> {
    pub(crate) fn new(src: &'a str, part: &'a str) -> Self {
        Self { src, pos: 0, part }
    }

    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn err<T>(&self, msg: impl Into<String>) -> Result<T> {
        Err(self.error_at(self.pos, msg))
    }

    pub(crate) fn error_at(&self, pos: usize, msg: impl Into<String>) -> Error {
        Error::Xml {
            part: self.part.to_owned(),
            pos,
            msg: msg.into(),
        }
    }

    fn find(&self, from: usize, needle: &str) -> Option<usize> {
        self.src[from..].find(needle).map(|i| i + from)
    }

    pub(crate) fn next(&mut self) -> Result<Token<'a>> {
        let b = self.src.as_bytes();
        if self.pos >= b.len() {
            return Ok(Token::Eof);
        }
        if b[self.pos] != b'<' {
            let end = b[self.pos..]
                .iter()
                .position(|&c| c == b'<')
                .map_or(b.len(), |i| i + self.pos);
            let t = &self.src[self.pos..end];
            self.pos = end;
            return Ok(Token::Text(t));
        }
        let rest = &self.src[self.pos..];
        if let Some(body) = rest.strip_prefix("<!--") {
            let Some(end) = body.find("-->") else {
                return self.err("unterminated comment");
            };
            self.pos += 4 + end + 3;
            return Ok(Token::Comment(&body[..end]));
        }
        if let Some(body) = rest.strip_prefix("<![CDATA[") {
            let Some(end) = body.find("]]>") else {
                return self.err("unterminated CDATA section");
            };
            self.pos += 9 + end + 3;
            return Ok(Token::CData(&body[..end]));
        }
        if rest.starts_with("<!") {
            return Err(Error::XmlDoctype {
                part: self.part.to_owned(),
            });
        }
        if let Some(body) = rest.strip_prefix("<?") {
            let Some(end) = body.find("?>") else {
                return self.err("unterminated processing instruction");
            };
            self.pos += 2 + end + 2;
            let content = &body[..end];
            let is_decl = content
                .get(..3)
                .is_some_and(|x| x.eq_ignore_ascii_case("xml"))
                && content.as_bytes().get(3).is_none_or(|&c| is_ws(c));
            return Ok(if is_decl {
                Token::Decl(content[3..].trim())
            } else {
                Token::Pi(content)
            });
        }
        if rest.starts_with("</") {
            let Some(end) = self.find(self.pos, ">") else {
                return self.err("unterminated end tag");
            };
            let name =
                self.src[self.pos + 2..end].trim_end_matches(|c: char| c.is_ascii_whitespace());
            if !valid_name(name) {
                return self.err("invalid end tag");
            }
            self.pos = end + 1;
            return Ok(Token::End(name));
        }
        // Start tag: find the closing '>' outside of quoted attribute values.
        let start = self.pos + 1;
        let mut i = start;
        while i < b.len() && !is_ws(b[i]) && b[i] != b'>' && b[i] != b'/' {
            i += 1;
        }
        let name = &self.src[start..i];
        if !valid_name(name) {
            return self.err("invalid element name");
        }
        let attrs_start = i;
        let mut quote = 0u8;
        while i < b.len() {
            let c = b[i];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                } else if c == b'<' {
                    return self.err("'<' inside an attribute value");
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                break;
            } else if c == b'<' {
                return self.err("'<' inside a tag");
            }
            i += 1;
        }
        if i >= b.len() {
            return self.err("unterminated start tag");
        }
        let empty = i > attrs_start && b[i - 1] == b'/';
        let attrs = &self.src[attrs_start..if empty { i - 1 } else { i }];
        self.pos = i + 1;
        Ok(Token::Start { name, attrs, empty })
    }
}

/// Iterator over the raw attributes of a start tag: `(qualified name, raw value)`.
pub(crate) struct RawAttrs<'a> {
    rest: &'a str,
}

impl<'a> RawAttrs<'a> {
    pub(crate) fn new(raw: &'a str) -> Self {
        Self { rest: raw }
    }
}

impl<'a> Iterator for RawAttrs<'a> {
    type Item = std::result::Result<(&'a str, &'a str), &'static str>;

    fn next(&mut self) -> Option<Self::Item> {
        let b = self.rest.as_bytes();
        let mut i = 0;
        while i < b.len() && is_ws(b[i]) {
            i += 1;
        }
        if i >= b.len() {
            self.rest = "";
            return None;
        }
        let fail = |s: &mut Self, m: &'static str| {
            s.rest = "";
            Some(Err(m))
        };
        let name_start = i;
        while i < b.len() && b[i] != b'=' && !is_ws(b[i]) {
            i += 1;
        }
        let name = &self.rest[name_start..i];
        if !valid_name(name) {
            return fail(self, "invalid attribute name");
        }
        while i < b.len() && is_ws(b[i]) {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            return fail(self, "attribute without value");
        }
        i += 1;
        while i < b.len() && is_ws(b[i]) {
            i += 1;
        }
        if i >= b.len() || (b[i] != b'"' && b[i] != b'\'') {
            return fail(self, "attribute value is not quoted");
        }
        let q = b[i];
        let v_start = i + 1;
        let Some(len) = b[v_start..].iter().position(|&c| c == q) else {
            return fail(self, "unterminated attribute value");
        };
        let value = &self.rest[v_start..v_start + len];
        self.rest = &self.rest[v_start + len + 1..];
        Some(Ok((name, value)))
    }
}

fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// Expands the predefined entities and numeric character references. Any other entity is an error.
/// Raw characters XML 1.0 does not allow (e.g. U+000E) are dropped, the same as the writer drops
/// them, so that a parsed tree always survives write and parse unchanged.
pub(crate) fn unescape(raw: &str) -> std::result::Result<Cow<'_, str>, &'static str> {
    if !raw.as_bytes().contains(&b'&') {
        if raw.chars().all(xml_char) {
            return Ok(Cow::Borrowed(raw));
        }
        return Ok(Cow::Owned(raw.chars().filter(|c| xml_char(*c)).collect()));
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.extend(rest[..i].chars().filter(|c| xml_char(*c)));
        rest = &rest[i + 1..];
        let Some(end) = rest.find(';') else {
            return Err("unterminated entity reference");
        };
        let ent = &rest[..end];
        rest = &rest[end + 1..];
        match ent {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let code = if let Some(h) = ent.strip_prefix("#x") {
                    u32::from_str_radix(h, 16).ok()
                } else if let Some(d) = ent.strip_prefix('#') {
                    d.parse::<u32>().ok()
                } else {
                    return Err("undefined entity (only the predefined XML entities are accepted)");
                };
                match code.and_then(char::from_u32).filter(|c| xml_char(*c)) {
                    Some(c) => out.push(c),
                    None => return Err("invalid character reference"),
                }
            }
        }
    }
    out.extend(rest.chars().filter(|c| xml_char(*c)));
    Ok(Cow::Owned(out))
}

// ---------------------------------------------------------------------------------------------
// Tree building
// ---------------------------------------------------------------------------------------------

/// Counts tree nodes against the limit.
pub(crate) struct Budget {
    pub nodes: usize,
    pub max_nodes: usize,
    pub max_depth: usize,
}

impl Budget {
    pub(crate) fn new(limits: &crate::Limits) -> Self {
        Self {
            nodes: 0,
            max_nodes: limits.max_xml_nodes,
            max_depth: limits.max_xml_depth,
        }
    }

    pub(crate) fn node(&mut self) -> Result<()> {
        self.nodes += 1;
        if self.nodes > self.max_nodes {
            return Err(Error::LimitExceeded {
                what: "XML nodes per part",
                limit: self.max_nodes as u64,
            });
        }
        Ok(())
    }
}

pub(crate) fn parse_attrs(tok: &Tokenizer<'_>, raw: &str) -> Result<Vec<Attr>> {
    let mut out: Vec<Attr> = Vec::new();
    for a in RawAttrs::new(raw) {
        let (n, v) = a.map_err(|m| tok.error_at(tok.pos(), m))?;
        if out.iter().any(|(k, _)| k == n) {
            return tok.err(format!("duplicate attribute {n}"));
        }
        let v = unescape(v).map_err(|m| tok.error_at(tok.pos(), m))?;
        out.push((n.to_owned(), v.into_owned()));
    }
    Ok(out)
}

fn is_blank(s: &str) -> bool {
    s.bytes().all(is_ws)
}

/// Drops whitespace-only text between child elements ("element content").
fn tidy(el: &mut XmlElement) {
    if el.children.iter().any(|c| matches!(c, XmlNode::Element(_))) {
        el.children
            .retain(|c| !matches!(c, XmlNode::Text(t) if is_blank(t)));
    }
}

/// Reads the rest of an element whose start tag was just consumed. `depth` is the nesting level of that element.
pub(crate) fn read_element(
    tok: &mut Tokenizer<'_>,
    name: &str,
    attrs: &str,
    empty: bool,
    depth: usize,
    budget: &mut Budget,
) -> Result<XmlElement> {
    budget.node()?;
    let root = XmlElement {
        name: name.to_owned(),
        attrs: parse_attrs(tok, attrs)?,
        children: Vec::new(),
    };
    if empty {
        return Ok(root);
    }
    let mut stack: Vec<XmlElement> = vec![root];
    loop {
        if depth + stack.len() > budget.max_depth {
            return Err(Error::LimitExceeded {
                what: "XML nesting depth",
                limit: budget.max_depth as u64,
            });
        }
        let t = tok.next()?;
        match t {
            Token::Start { name, attrs, empty } => {
                budget.node()?;
                let el = XmlElement {
                    name: name.to_owned(),
                    attrs: parse_attrs(tok, attrs)?,
                    children: Vec::new(),
                };
                if empty {
                    stack
                        .last_mut()
                        .expect("stack is never empty here")
                        .children
                        .push(XmlNode::Element(el));
                } else {
                    stack.push(el);
                }
            }
            Token::End(n) => {
                let mut el = stack.pop().expect("stack is never empty here");
                if el.name != n {
                    return tok.err(format!("end tag </{n}> does not match <{}>", el.name));
                }
                tidy(&mut el);
                match stack.last_mut() {
                    Some(parent) => parent.children.push(XmlNode::Element(el)),
                    None => return Ok(el),
                }
            }
            Token::Text(raw) => {
                budget.node()?;
                let s = unescape(raw).map_err(|m| tok.error_at(tok.pos(), m))?;
                stack
                    .last_mut()
                    .expect("stack is never empty here")
                    .children
                    .push(XmlNode::Text(s.into_owned()));
            }
            Token::CData(s) => {
                budget.node()?;
                stack
                    .last_mut()
                    .expect("stack is never empty here")
                    .children
                    .push(XmlNode::CData(s.to_owned()));
            }
            Token::Comment(s) => {
                budget.node()?;
                stack
                    .last_mut()
                    .expect("stack is never empty here")
                    .children
                    .push(XmlNode::Comment(s.to_owned()));
            }
            Token::Pi(s) => {
                budget.node()?;
                stack
                    .last_mut()
                    .expect("stack is never empty here")
                    .children
                    .push(XmlNode::Pi(s.to_owned()));
            }
            Token::Decl(_) => return tok.err("XML declaration inside the document"),
            Token::Eof => return tok.err("unexpected end of document"),
        }
    }
}

/// Reads prolog tokens up to the root start tag. Returns `(decl, misc, name, attrs, empty)`.
pub(crate) type RootStart<'a> = (Option<String>, Vec<XmlNode>, &'a str, &'a str, bool);

pub(crate) fn read_prolog<'a>(tok: &mut Tokenizer<'a>) -> Result<RootStart<'a>> {
    let mut decl = None;
    let mut before = Vec::new();
    loop {
        match tok.next()? {
            Token::Decl(d) => {
                if decl.is_some() || !before.is_empty() {
                    return tok.err("misplaced XML declaration");
                }
                // Quotes and spacing of the declaration carry no information.
                decl = Some(normalize_decl(d));
            }
            Token::Comment(c) => before.push(XmlNode::Comment(c.to_owned())),
            Token::Pi(p) => before.push(XmlNode::Pi(p.to_owned())),
            Token::Text(t) if is_blank(t) => {}
            Token::Text(_) | Token::CData(_) => return tok.err("text before the root element"),
            Token::End(_) => return tok.err("end tag before the root element"),
            Token::Eof => return tok.err("no root element"),
            Token::Start { name, attrs, empty } => return Ok((decl, before, name, attrs, empty)),
        }
    }
}

/// Reads what may follow the root element.
pub(crate) fn read_epilog(tok: &mut Tokenizer<'_>) -> Result<Vec<XmlNode>> {
    let mut after = Vec::new();
    loop {
        match tok.next()? {
            Token::Comment(c) => after.push(XmlNode::Comment(c.to_owned())),
            Token::Pi(p) => after.push(XmlNode::Pi(p.to_owned())),
            Token::Text(t) if is_blank(t) || t.bytes().all(|b| b == 0 || is_ws(b)) => {}
            Token::Eof => return Ok(after),
            _ => return tok.err("content after the root element"),
        }
    }
}

/// Parses a whole XML part into a tree.
pub fn parse(bytes: &[u8], part: &str, limits: &crate::Limits) -> Result<XmlDocument> {
    let text = decode(bytes, part)?;
    let mut tok = Tokenizer::new(&text, part);
    let mut budget = Budget::new(limits);
    let (decl, before, name, attrs, empty) = read_prolog(&mut tok)?;
    let root = read_element(&mut tok, name, attrs, empty, 0, &mut budget)?;
    let after = read_epilog(&mut tok)?;
    Ok(XmlDocument {
        decl,
        before,
        root,
        after,
    })
}

// ---------------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------------

pub(crate) fn push_text(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            c if xml_char(c) => out.push(c),
            _ => {}
        }
    }
}

pub(crate) fn push_attr_value(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c if xml_char(c) => out.push(c),
            _ => {}
        }
    }
}

pub(crate) fn push_attrs(out: &mut String, attrs: &[Attr]) {
    for (n, v) in attrs {
        out.push(' ');
        out.push_str(n);
        out.push_str("=\"");
        push_attr_value(out, v);
        out.push('"');
    }
}

pub(crate) fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push(' ');
    }
}

fn push_misc(out: &mut String, node: &XmlNode) {
    match node {
        XmlNode::Comment(c) => {
            out.push_str("<!--");
            // "--" is not allowed inside a comment; such text cannot come from parsing.
            out.push_str(&c.replace("--", "- -"));
            out.push_str("-->");
        }
        XmlNode::Pi(p) => {
            out.push_str("<?");
            out.push_str(&p.replace("?>", "? >"));
            out.push_str("?>");
        }
        XmlNode::Text(t) => push_text(out, t),
        XmlNode::CData(t) => {
            out.push_str("<![CDATA[");
            out.push_str(&t.replace("]]>", "]]]]><![CDATA[>"));
            out.push_str("]]>");
        }
        XmlNode::Element(_) => {}
    }
}

/// Writes a node on its own line(s) at the given indentation.
pub(crate) fn write_node(out: &mut String, node: &XmlNode, level: usize) {
    push_indent(out, level);
    match node {
        XmlNode::Element(e) => write_element_inline_or_block(out, e, level),
        other => push_misc(out, other),
    }
    out.push('\n');
}

fn has_char_data(el: &XmlElement) -> bool {
    el.children
        .iter()
        .any(|c| matches!(c, XmlNode::Text(_) | XmlNode::CData(_)))
}

fn write_inline(out: &mut String, el: &XmlElement) {
    out.push('<');
    out.push_str(&el.name);
    push_attrs(out, &el.attrs);
    if el.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for c in &el.children {
        match c {
            XmlNode::Element(e) => write_inline(out, e),
            other => push_misc(out, other),
        }
    }
    out.push_str("</");
    out.push_str(&el.name);
    out.push('>');
}

/// Writes the element without leading indentation and without trailing newline.
fn write_element_inline_or_block(out: &mut String, el: &XmlElement, level: usize) {
    if el.children.is_empty() || has_char_data(el) {
        // Character data is written verbatim: no whitespace may be added around it.
        write_inline(out, el);
        return;
    }
    out.push('<');
    out.push_str(&el.name);
    push_attrs(out, &el.attrs);
    out.push_str(">\n");
    for c in &el.children {
        write_node(out, c, level + 1);
    }
    push_indent(out, level);
    out.push_str("</");
    out.push_str(&el.name);
    out.push('>');
}

/// Declaration used for newly created parts.
pub const DEFAULT_DECL: &str = "version=\"1.0\" encoding=\"UTF-8\"";

pub(crate) fn push_decl(out: &mut String, decl: Option<&str>) {
    // A part that came without a declaration is written without one.
    let Some(decl) = decl else { return };
    out.push_str("<?xml ");
    out.push_str(if decl.is_empty() { DEFAULT_DECL } else { decl });
    out.push_str("?>\n");
}

fn normalize_decl(decl: &str) -> String {
    let attrs: Vec<String> = RawAttrs::new(decl)
        .filter_map(|a| a.ok())
        .map(|(n, v)| format!("{n}=\"{v}\""))
        .collect();
    attrs.join(" ")
}

/// The declaration to write: the original one, but always announcing UTF-8 (that is what is written).
pub(crate) fn utf8_decl(decl: Option<&str>) -> Option<String> {
    let d = decl?;
    let attrs: Vec<(&str, &str)> = RawAttrs::new(d).filter_map(|a| a.ok()).collect();
    let mut s = String::new();
    for (n, v) in attrs {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(n);
        s.push_str("=\"");
        s.push_str(if n == "encoding" { "UTF-8" } else { v });
        s.push('"');
    }
    Some(s)
}

/// Serialises a tree. The result parses back to an equal tree.
pub fn write(doc: &XmlDocument) -> Vec<u8> {
    let mut out = String::new();
    push_decl(&mut out, utf8_decl(doc.decl.as_deref()).as_deref());
    for n in &doc.before {
        write_node(&mut out, n, 0);
    }
    write_node(&mut out, &XmlNode::Element(doc.root.clone()), 0);
    for n in &doc.after {
        write_node(&mut out, n, 0);
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;

    fn p(s: &str) -> Result<XmlDocument> {
        parse(s.as_bytes(), "t.xml", &Limits::small())
    }

    #[test]
    fn raw_control_characters_are_dropped_and_roundtrip() {
        // U+000E is not an XML 1.0 character; the writer never emits it, so the parser must not keep it.
        let d = p("<a a=\"\u{e}x\u{1}\">t\u{b}u</a>").unwrap();
        assert_eq!(d.root.attr("a"), Some("x"));
        assert_eq!(d.root.text(), "tu");
        let again = parse(&write(&d), "t.xml", &Limits::small()).unwrap();
        assert_eq!(d.root, again.root);
        let d = p("<a a=\"\u{e}\"/>").unwrap();
        assert_eq!(d.root.attr("a"), Some(""));
    }

    #[test]
    fn parses_and_writes_back_equal() {
        let src = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<a x=\"1 &amp; 2\" p:y='&#x41;\"'>\n <b/>\n <!-- c -->\n <c>t &lt; u</c><d><![CDATA[<raw>]]></d>\n</a>\n";
        let d = p(src).unwrap();
        assert_eq!(d.root.attr("x"), Some("1 & 2"));
        assert_eq!(d.root.attr("p:y"), Some("A\""));
        assert_eq!(d.root.first("c").unwrap().text(), "t < u");
        assert_eq!(d.root.first("d").unwrap().text(), "<raw>");
        let again = parse(&write(&d), "t.xml", &Limits::small()).unwrap();
        assert_eq!(d, again);
    }

    #[test]
    fn refuses_doctype_and_entities() {
        let bomb = "<?xml version=\"1.0\"?><!DOCTYPE lolz [<!ENTITY lol \"lol\">]><a>&lol;</a>";
        assert!(matches!(p(bomb), Err(Error::XmlDoctype { .. })));
        let xxe = "<!DOCTYPE a [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><a>&x;</a>";
        assert!(matches!(p(xxe), Err(Error::XmlDoctype { .. })));
        assert!(matches!(p("<a>&unknown;</a>"), Err(Error::Xml { .. })));
        assert!(matches!(p("<a b=\"&unknown;\"/>"), Err(Error::Xml { .. })));
    }

    #[test]
    fn refuses_malformed() {
        for s in [
            "",
            "<a>",
            "<a></b>",
            "<a><b></a></b>",
            "<a x=1/>",
            "<a x=\"1\" x=\"2\"/>",
            "<a/><b/>",
            "text",
            "<a>&#0;</a>",
            "<a b=\"<\"/>",
            "<1a/>",
        ] {
            assert!(p(s).is_err(), "{s:?} must be refused");
        }
    }

    #[test]
    fn depth_and_node_limits() {
        let deep = "<a>".repeat(100) + &"</a>".repeat(100);
        assert!(matches!(p(&deep), Err(Error::LimitExceeded { .. })));
        let mut l = Limits::small();
        l.max_xml_nodes = 10;
        let wide = format!("<a>{}</a>", "<b/>".repeat(50));
        assert!(matches!(
            parse(wide.as_bytes(), "t", &l),
            Err(Error::LimitExceeded { .. })
        ));
    }

    #[test]
    fn utf16_and_bom() {
        let s = "<a b=\"ä\"/>";
        let mut le = vec![0xFF, 0xFE];
        le.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
        assert_eq!(
            parse(&le, "t", &Limits::small()).unwrap().root.attr("b"),
            Some("ä")
        );
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend(s.as_bytes());
        assert_eq!(
            parse(&bom, "t", &Limits::small()).unwrap().root.attr("b"),
            Some("ä")
        );
        assert!(parse(&[b'<', b'a', 0xFF, b'/', b'>'], "t", &Limits::small()).is_err());
    }

    #[test]
    fn whitespace_only_leaf_text_is_kept() {
        let d = p("<a><b>  </b><c> x </c></a>").unwrap();
        assert_eq!(d.root.first("b").unwrap().text(), "  ");
        let again = parse(&write(&d), "t", &Limits::small()).unwrap();
        assert_eq!(d, again);
    }
}
