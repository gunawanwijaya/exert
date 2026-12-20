//! BPMN 2.0 XML <-> `.exert.jsonl` record transducer.

use crate::conv::xml::{parse_xml, xml_escape};
use crate::model::{ExertError, OnDisabled, Record};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::Value;

/// Imports a BPMN 2.0 XML process into canonical Exert records.
pub fn from_bpmn(input: &str) -> Result<Vec<Record>, ExertError> {
    let root = parse_xml(input)?;
    let mut starts = Vec::new();
    root.find_all("startEvent", &mut starts);
    let initial = starts.first().and_then(|n| n.attr("id")).map(String::from);

    let mut records = Vec::new();
    records.push(Record::Meta {
        schema: None,
        root: None,
        initial,
        session_env: None,
        tag_limits: Default::default(),
    });

    let mut task_ids = BTreeSet::new();
    for tag in ["serviceTask", "scriptTask", "userTask", "task"] {
        let mut nodes = Vec::new();
        root.find_all(tag, &mut nodes);
        for n in nodes {
            if let Some(id) = n.attr("id") {
                task_ids.insert(id.to_string());
                records.push(Record::Tool {
                    id: format!("task_{id}"),
                    enabled: true,
                    on_disabled: OnDisabled::Reject,
                    r#override: false,
                    cmd: None,
                    op: Some(format!("bpmn.{tag}")),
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

    let mut boundary_host: BTreeMap<String, String> = BTreeMap::new();
    let mut boundaries = Vec::new();
    root.find_all("boundaryEvent", &mut boundaries);
    for b in boundaries {
        if let (Some(bid), Some(host)) = (b.attr("id"), b.attr("attachedToRef")) {
            boundary_host.insert(bid.to_string(), host.to_string());
        }
    }

    let mut flows = Vec::new();
    root.find_all("sequenceFlow", &mut flows);

    let mut host_fault_to: BTreeMap<String, String> = BTreeMap::new();
    for f in &flows {
        if let (Some(src), Some(tgt)) = (f.attr("sourceRef"), f.attr("targetRef"))
            && let Some(host) = boundary_host.get(src)
        {
            host_fault_to.insert(host.clone(), tgt.to_string());
        }
    }

    let mut flow_idx = 0i32;
    for f in flows {
        let (Some(src), Some(tgt)) = (f.attr("sourceRef"), f.attr("targetRef")) else {
            continue;
        };
        if boundary_host.contains_key(src) {
            continue;
        }
        let id = f
            .attr("id")
            .map(String::from)
            .unwrap_or_else(|| format!("flow_{flow_idx}"));
        let on = f
            .attr("name")
            .filter(|s| !s.is_empty())
            .unwrap_or(id.as_str())
            .to_string();

        let mut gates = Vec::new();
        if let Some(cond) = f.child("conditionExpression")
            && !cond.text.is_empty()
        {
            let gid = format!("cond_{id}");
            records.push(Record::Gate {
                id: gid.clone(),
                enabled: true,
                on_disabled: OnDisabled::Reject,
                r#override: false,
                cmd: None,
                op: Some(String::from("bpmn.cond")),
                args: Some(alloc::vec![Value::String(cond.text.clone())]),
                stdin: None,
                env: BTreeMap::new(),
                needs: Vec::new(),
                timeout_ms: None,
                tags: BTreeMap::new(),
                desc: Some(format!("BPMN condition for {id}")),
            });
            gates.push(gid);
        }

        let effects = if task_ids.contains(tgt) {
            alloc::vec![format!("task_{tgt}")]
        } else {
            Vec::new()
        };

        records.push(Record::Edge {
            id,
            enabled: true,
            r#override: false,
            from: src.to_string(),
            on,
            to: tgt.to_string(),
            priority: 100 - flow_idx,
            gates,
            effects,
            fault_to: host_fault_to.get(tgt).cloned(),
            tags: BTreeMap::new(),
            desc: None,
        });
        flow_idx += 1;
    }

    Ok(records)
}

/// Exports canonical Exert records to OMG BPMN 2.0 XML.
pub fn to_bpmn(records: &[Record]) -> Result<String, ExertError> {
    let mut initial: Option<String> = None;
    let mut states = BTreeSet::new();
    let mut edges = Vec::new();
    let mut gate_exprs: BTreeMap<String, String> = BTreeMap::new();

    for rec in records {
        match rec {
            Record::Meta { initial: init, .. } => {
                if init.is_some() {
                    initial = init.clone();
                }
            }
            Record::Gate { id, args, .. } => {
                if let Some(list) = args
                    && let Some(Value::String(expr)) = list.first()
                {
                    gate_exprs.insert(id.clone(), expr.clone());
                }
            }
            Record::Edge {
                id,
                enabled: true,
                from,
                on,
                to,
                gates,
                fault_to,
                ..
            } => {
                states.insert(from.clone());
                states.insert(to.clone());
                if let Some(ft) = fault_to {
                    states.insert(ft.clone());
                }
                edges.push((
                    id.as_str(),
                    from.as_str(),
                    on.as_str(),
                    to.as_str(),
                    gates,
                    fault_to,
                ));
            }
            _ => {}
        }
    }

    if initial.is_none() {
        initial = edges
            .first()
            .map(|(_, from, _, _, _, _)| (*from).to_string());
    }
    if let Some(ref init) = initial {
        states.insert(init.clone());
    }

    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <definitions xmlns=\"http://www.omg.org/spec/BPMN/20100524/MODEL\" id=\"exert_defs\">\n\
           <process id=\"exert_process\" isExecutable=\"true\">\n",
    );

    for st in &states {
        let esc = xml_escape(st);
        if initial.as_deref() == Some(st.as_str()) {
            xml.push_str(&format!("    <startEvent id=\"{esc}\" name=\"{esc}\"/>\n"));
        } else {
            xml.push_str(&format!("    <task id=\"{esc}\" name=\"{esc}\"/>\n"));
        }
    }

    for (id, from, on, to, gates, fault_to) in &edges {
        let eid = xml_escape(id);
        let src = xml_escape(from);
        let tgt = xml_escape(to);
        let name = xml_escape(on);
        if gates.is_empty() {
            xml.push_str(&format!(
                "    <sequenceFlow id=\"{eid}\" name=\"{name}\" sourceRef=\"{src}\" targetRef=\"{tgt}\"/>\n"
            ));
        } else {
            let cond_text = gates
                .iter()
                .map(|g| gate_exprs.get(g).cloned().unwrap_or_else(|| g.clone()))
                .collect::<Vec<_>>()
                .join(" && ");
            xml.push_str(&format!(
                "    <sequenceFlow id=\"{eid}\" name=\"{name}\" sourceRef=\"{src}\" targetRef=\"{tgt}\">\n\
                   <conditionExpression>{}</conditionExpression>\n\
                 </sequenceFlow>\n",
                xml_escape(&cond_text)
            ));
        }
        if let Some(ft) = fault_to {
            let bid = xml_escape(&format!("err_{id}"));
            let f_tgt = xml_escape(ft);
            xml.push_str(&format!(
                "    <boundaryEvent id=\"{bid}\" attachedToRef=\"{tgt}\"/>\n\
                 <sequenceFlow id=\"fault_{eid}\" sourceRef=\"{bid}\" targetRef=\"{f_tgt}\"/>\n"
            ));
        }
    }

    xml.push_str("  </process>\n</definitions>\n");
    Ok(xml)
}
