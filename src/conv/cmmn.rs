//! CMMN 1.1 XML Case Plan <-> `.exert.jsonl` record transducer.

use crate::conv::xml::{parse_xml, xml_escape};
use crate::model::{ExertError, OnDisabled, Record};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::Value;

/// Imports a CMMN 1.1 XML case plan into canonical Exert records.
pub fn from_cmmn(input: &str) -> Result<Vec<Record>, ExertError> {
    let root = parse_xml(input)?;
    let mut cases = Vec::new();
    root.find_all("case", &mut cases);
    let case_id = cases
        .first()
        .and_then(|c| c.attr("id"))
        .unwrap_or("case_1")
        .to_string();

    let mut records = Vec::new();
    records.push(Record::Meta {
        schema: None,
        root: None,
        initial: Some(case_id.clone()),
        session_env: None,
        tag_limits: Default::default(),
    });

    let mut sentries = Vec::new();
    root.find_all("sentry", &mut sentries);
    let mut sentry_ids = BTreeMap::new();
    for s in sentries {
        let Some(sid) = s.attr("id") else {
            continue;
        };
        let cond = s
            .child("ifPart")
            .and_then(|ip| ip.child("condition"))
            .map(|c| c.text.clone())
            .unwrap_or_else(|| sid.to_string());
        let gid = format!("sentry_{sid}");
        sentry_ids.insert(sid.to_string(), gid.clone());
        records.push(Record::Gate {
            id: gid,
            enabled: true,
            on_disabled: OnDisabled::Reject,
            r#override: false,
            cmd: None,
            op: Some(String::from("cmmn.sentry")),
            args: Some(alloc::vec![Value::String(cond)]),
            stdin: None,
            env: BTreeMap::new(),
            needs: Vec::new(),
            timeout_ms: None,
            tags: BTreeMap::new(),
            desc: None,
        });
    }

    let mut task_defs = BTreeMap::new();
    for tag in ["processTask", "humanTask", "caseTask"] {
        let mut nodes = Vec::new();
        root.find_all(tag, &mut nodes);
        for n in nodes {
            if let Some(id) = n.attr("id") {
                let tid = format!("cmmn_{id}");
                task_defs.insert(id.to_string(), tid.clone());
                records.push(Record::Tool {
                    id: tid,
                    enabled: true,
                    on_disabled: OnDisabled::Reject,
                    r#override: false,
                    cmd: None,
                    op: Some(format!("cmmn.{tag}")),
                    args: Some(alloc::vec![Value::String(id.to_string())]),
                    stdin: None,
                    env: BTreeMap::new(),
                    needs: Vec::new(),
                    timeout_ms: None,
                    tags: BTreeMap::new(),
                    desc: n.attr("name").map(String::from),
                });
            }
        }
    }

    let mut items = Vec::new();
    root.find_all("planItem", &mut items);
    for (idx, item) in items.iter().enumerate() {
        let pid = item
            .attr("id")
            .map(String::from)
            .unwrap_or_else(|| format!("item_{idx}"));
        let target = item.attr("definitionRef").unwrap_or(&pid).to_string();
        let mut gates = Vec::new();
        for c in &item.children {
            if c.tag == "entryCriterion"
                && let Some(sref) = c.attr("sentryRef")
                && let Some(gid) = sentry_ids.get(sref)
            {
                gates.push(gid.clone());
            }
        }
        let effects = task_defs.get(&target).cloned().into_iter().collect();
        records.push(Record::Edge {
            id: pid.clone(),
            enabled: true,
            r#override: false,
            from: case_id.clone(),
            on: pid,
            to: target,
            priority: 0,
            gates,
            effects,
            fault_to: None,
            tags: BTreeMap::new(),
            desc: None,
        });
    }

    Ok(records)
}

/// Exports canonical Exert records to OMG CMMN 1.1 XML.
pub fn to_cmmn(records: &[Record]) -> Result<String, ExertError> {
    let mut case_id = String::from("exert_case");
    let mut gates = Vec::new();
    let mut tools = Vec::new();
    let mut edges = Vec::new();

    for rec in records {
        match rec {
            Record::Meta {
                initial: Some(init),
                ..
            } => case_id = init.clone(),
            Record::Gate {
                id,
                enabled: true,
                args,
                ..
            } => {
                let cond = args
                    .as_ref()
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                    .unwrap_or(id.as_str())
                    .to_string();
                gates.push((id.clone(), cond));
            }
            Record::Tool {
                id, enabled: true, ..
            } => tools.push(id.clone()),
            Record::Edge {
                id,
                enabled: true,
                to,
                gates: eg,
                ..
            } => edges.push((id.as_str(), to.as_str(), eg)),
            _ => {}
        }
    }

    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <definitions xmlns=\"http://www.omg.org/spec/CMMN/20151109/MODEL\" id=\"exert_cmmn\">\n\
           <case id=\"{}\">\n\
             <casePlanModel id=\"plan_1\">\n",
        xml_escape(&case_id)
    );

    for (id, to, eg) in edges {
        let pid = xml_escape(id);
        let dref = xml_escape(to);
        if eg.is_empty() {
            xml.push_str(&format!(
                "      <planItem id=\"{pid}\" definitionRef=\"{dref}\"/>\n"
            ));
        } else {
            xml.push_str(&format!(
                "      <planItem id=\"{pid}\" definitionRef=\"{dref}\">\n"
            ));
            for g in eg {
                xml.push_str(&format!(
                    "        <entryCriterion sentryRef=\"{}\"/>\n",
                    xml_escape(g)
                ));
            }
            xml.push_str("      </planItem>\n");
        }
    }
    for (gid, cond) in gates {
        xml.push_str(&format!(
            "      <sentry id=\"{}\"><ifPart><condition>{}</condition></ifPart></sentry>\n",
            xml_escape(&gid),
            xml_escape(&cond)
        ));
    }
    for tid in tools {
        let esc = xml_escape(&tid);
        xml.push_str(&format!(
            "      <processTask id=\"{esc}\" name=\"{esc}\"/>\n"
        ));
    }

    xml.push_str("    </casePlanModel>\n  </case>\n</definitions>\n");
    Ok(xml)
}
