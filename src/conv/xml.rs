//! `roxmltree`-backed `#![no_std]` XML reader and escaping writer for BPMN 2.0, DMN 1.3, and CMMN 1.1.

use crate::model::ExertError;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Parsed XML element with namespace-stripped local tag name.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct XmlNode {
    /// Local element name (e.g. `bpmn:sequenceFlow` -> `sequenceFlow`).
    pub tag: String,
    /// Attribute map (local attribute names -> unescaped values).
    pub attrs: BTreeMap<String, String>,
    /// Trimmed inner text content.
    pub text: String,
    /// Ordered child elements.
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    /// Returns attribute value by key.
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }

    /// Recursively collects all descendant elements matching `local_tag`.
    pub fn find_all<'a>(&'a self, local_tag: &str, out: &mut Vec<&'a XmlNode>) {
        if self.tag == local_tag {
            out.push(self);
        }
        for c in &self.children {
            c.find_all(local_tag, out);
        }
    }

    /// Returns the first direct child matching `local_tag`.
    pub fn child(&self, local_tag: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.tag == local_tag)
    }
}

/// Escapes special XML characters for safe attribute or text emission.
#[doc(hidden)]
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn convert_node(node: roxmltree::Node<'_, '_>) -> XmlNode {
    let mut attrs = BTreeMap::new();
    for attr in node.attributes() {
        attrs.insert(attr.name().to_string(), attr.value().to_string());
    }

    let mut text = String::new();
    let mut children = Vec::new();
    for child in node.children() {
        if child.is_element() {
            children.push(convert_node(child));
        } else if child.is_text()
            && let Some(chunk) = child.text().map(str::trim)
            && !chunk.is_empty()
        {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(chunk);
        }
    }

    XmlNode {
        tag: node.tag_name().name().to_string(),
        attrs,
        text,
        children,
    }
}

/// Parses an XML document into its root [`XmlNode`] using `roxmltree`.
#[doc(hidden)]
pub fn parse_xml(input: &str) -> Result<XmlNode, ExertError> {
    let doc = roxmltree::Document::parse(input)
        .map_err(|e| ExertError::new("E_CONV_XML", None, format!("{e}")))?;
    Ok(convert_node(doc.root_element()))
}
