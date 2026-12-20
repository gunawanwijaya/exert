//! DMN 1.3 XML Decision Table <-> `.exert.jsonl` record transducer.

use crate::conv::xml::{parse_xml, xml_escape};
use crate::model::{ExertError, OnDisabled, Record};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::Value;

/// Imports a DMN 1.3 XML decision table into canonical Exert records.
pub fn from_dmn(input: &str) -> Result<Vec<Record>, ExertError> {
    let root = parse_xml(input)?;
    let mut decisions = Vec::new();
    root.find_all("decision", &mut decisions);
    let Some(dec) = decisions.first() else {
        return Err(ExertError::new(
            "E_CONV_DMN",
            None,
            "no <decision> element found",
        ));
    };
    let dec_id = dec.attr("id").unwrap_or("decision").to_string();

    let mut records = Vec::new();
    records.push(Record::Meta {
        schema: None,
        root: None,
        initial: Some(dec_id.clone()),
        session_env: None,
        tag_limits: Default::default(),
    });

    let mut inputs = Vec::new();
    dec.find_all("input", &mut inputs);
    for (idx, inp) in inputs.iter().enumerate() {
        let fid = inp
            .attr("label")
            .or_else(|| inp.attr("id"))
            .map(String::from)
            .unwrap_or_else(|| format!("in_{idx}"));
        records.push(Record::Fact {
            id: fid,
            enabled: true,
            r#override: false,
            default: None,
            tags: BTreeMap::new(),
            desc: Some(String::from("DMN input")),
        });
    }

    let mut rules = Vec::new();
    dec.find_all("rule", &mut rules);
    let total = rules.len() as i32;
    for (idx, rule) in rules.iter().enumerate() {
        let rid = rule
            .attr("id")
            .map(String::from)
            .unwrap_or_else(|| format!("rule_{idx}"));
        let mut in_entries = Vec::new();
        for c in &rule.children {
            if c.tag == "inputEntry" {
                let txt = c
                    .child("text")
                    .map(|t| t.text.clone())
                    .unwrap_or_else(|| c.text.clone());
                in_entries.push(Value::String(txt));
            }
        }
        let out_val = rule
            .children
            .iter()
            .find(|c| c.tag == "outputEntry")
            .map(|c| {
                c.child("text")
                    .map(|t| t.text.clone())
                    .unwrap_or_else(|| c.text.clone())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("out_{idx}"));

        let gid = format!("dmn_{rid}");
        records.push(Record::Gate {
            id: gid.clone(),
            enabled: true,
            on_disabled: OnDisabled::Reject,
            r#override: false,
            cmd: None,
            op: Some(String::from("dmn.rule")),
            args: Some(in_entries),
            stdin: None,
            env: BTreeMap::new(),
            needs: Vec::new(),
            timeout_ms: None,
            tags: BTreeMap::new(),
            desc: None,
        });
        records.push(Record::Edge {
            id: rid,
            enabled: true,
            r#override: false,
            from: dec_id.clone(),
            on: String::from("evaluate"),
            to: out_val,
            priority: total - idx as i32,
            gates: alloc::vec![gid],
            effects: Vec::new(),
            fault_to: None,
            tags: BTreeMap::new(),
            desc: None,
        });
    }

    Ok(records)
}

/// Exports canonical Exert records to OMG DMN 1.3 XML.
pub fn to_dmn(records: &[Record]) -> Result<String, ExertError> {
    let mut dec_id = String::from("exert_decision");
    let mut facts = Vec::new();
    let mut gate_args: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut edges = Vec::new();

    for rec in records {
        match rec {
            Record::Meta {
                initial: Some(init),
                ..
            } => dec_id = init.clone(),
            Record::Fact {
                id, enabled: true, ..
            } => facts.push(id.clone()),
            Record::Gate {
                id,
                args: Some(vals),
                ..
            } => {
                let strs = vals
                    .iter()
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .collect();
                gate_args.insert(id.clone(), strs);
            }
            Record::Edge {
                id,
                enabled: true,
                to,
                priority,
                gates,
                ..
            } => edges.push((*priority, id.as_str(), to.as_str(), gates)),
            _ => {}
        }
    }
    edges.sort_by_key(|(prio, _, _, _)| core::cmp::Reverse(*prio));

    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <definitions xmlns=\"https://www.omg.org/spec/DMN/20191111/MODEL/\" id=\"exert_dmn\">\n\
           <decision id=\"{}\">\n\
             <decisionTable id=\"table_1\" hitPolicy=\"FIRST\">\n",
        xml_escape(&dec_id)
    );

    if facts.is_empty() {
        xml.push_str("      <input id=\"in_0\" label=\"guard\"/>\n");
    } else {
        for (i, f) in facts.iter().enumerate() {
            xml.push_str(&format!(
                "      <input id=\"in_{i}\" label=\"{}\"/>\n",
                xml_escape(f)
            ));
        }
    }
    xml.push_str("      <output id=\"out_0\" label=\"outcome\"/>\n");

    let col_count = facts.len().max(1);
    for (_, id, to, gates) in edges {
        xml.push_str(&format!("      <rule id=\"{}\">\n", xml_escape(id)));
        let entries: Vec<String> = gates
            .first()
            .and_then(|g| gate_args.get(g).cloned())
            .unwrap_or_else(|| alloc::vec![gates.join(" && ")]);
        for i in 0..col_count {
            let cell = entries.get(i).map(String::as_str).unwrap_or("-");
            xml.push_str(&format!(
                "        <inputEntry><text>{}</text></inputEntry>\n",
                xml_escape(cell)
            ));
        }
        xml.push_str(&format!(
            "        <outputEntry><text>{}</text></outputEntry>\n",
            xml_escape(to)
        ));
        xml.push_str("      </rule>\n");
    }

    xml.push_str("    </decisionTable>\n  </decision>\n</definitions>\n");
    Ok(xml)
}
