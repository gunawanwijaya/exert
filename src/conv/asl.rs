//! AWS Step Functions (Amazon States Language JSON) <-> `.exert.jsonl` transducer.

use crate::model::{ExertError, OnDisabled, Record};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::{Map, Value, json};

/// Imports an Amazon States Language (ASL) JSON state machine into canonical Exert records.
pub fn from_asl(input: &str) -> Result<Vec<Record>, ExertError> {
    let val: Value = serde_json::from_str(input)
        .map_err(|e| ExertError::new("E_CONV_ASL", None, format!("invalid ASL JSON: {e}")))?;
    let start_at = val
        .get("StartAt")
        .and_then(Value::as_str)
        .ok_or_else(|| ExertError::new("E_CONV_ASL", None, "ASL requires string 'StartAt'"))?
        .to_string();
    let states = val
        .get("States")
        .and_then(Value::as_object)
        .ok_or_else(|| ExertError::new("E_CONV_ASL", None, "ASL requires object 'States'"))?;

    let mut records = Vec::new();
    records.push(Record::Meta {
        schema: None,
        root: None,
        initial: Some(start_at),
        session_env: None,
        tag_limits: Default::default(),
    });

    for (name, st) in states {
        let st_type = st.get("Type").and_then(Value::as_str).unwrap_or("Pass");
        match st_type {
            "Task" => {
                let res = st
                    .get("Resource")
                    .and_then(Value::as_str)
                    .unwrap_or(name.as_str())
                    .to_string();
                let tid = format!("asl_{name}");
                records.push(Record::Tool {
                    id: tid.clone(),
                    enabled: true,
                    on_disabled: OnDisabled::Reject,
                    r#override: false,
                    cmd: None,
                    op: Some(res),
                    args: None,
                    stdin: None,
                    env: BTreeMap::new(),
                    needs: Vec::new(),
                    timeout_ms: None,
                    tags: BTreeMap::new(),
                    desc: None,
                });
                let fault_to = st
                    .get("Catch")
                    .and_then(Value::as_array)
                    .and_then(|c| c.first())
                    .and_then(|entry| entry.get("Next"))
                    .and_then(Value::as_str)
                    .map(String::from);
                let next = st
                    .get("Next")
                    .and_then(Value::as_str)
                    .unwrap_or("END")
                    .to_string();
                records.push(Record::Edge {
                    id: format!("e_{name}"),
                    enabled: true,
                    r#override: false,
                    from: name.clone(),
                    on: String::from("next"),
                    to: next,
                    priority: 0,
                    gates: Vec::new(),
                    effects: alloc::vec![tid],
                    fault_to,
                    tags: BTreeMap::new(),
                    desc: None,
                });
            }
            "Choice" => {
                if let Some(choices) = st.get("Choices").and_then(Value::as_array) {
                    let total = choices.len() as i32;
                    for (idx, ch) in choices.iter().enumerate() {
                        let Some(next) = ch.get("Next").and_then(Value::as_str) else {
                            continue;
                        };
                        let gid = format!("choice_{name}_{idx}");
                        records.push(Record::Gate {
                            id: gid.clone(),
                            enabled: true,
                            on_disabled: OnDisabled::Reject,
                            r#override: false,
                            cmd: None,
                            op: Some(String::from("asl.choice")),
                            args: Some(alloc::vec![ch.clone()]),
                            stdin: None,
                            env: BTreeMap::new(),
                            needs: Vec::new(),
                            timeout_ms: None,
                            tags: BTreeMap::new(),
                            desc: None,
                        });
                        records.push(Record::Edge {
                            id: format!("e_{name}_{idx}"),
                            enabled: true,
                            r#override: false,
                            from: name.clone(),
                            on: String::from("choose"),
                            to: next.to_string(),
                            priority: total - idx as i32,
                            gates: alloc::vec![gid],
                            effects: Vec::new(),
                            fault_to: None,
                            tags: BTreeMap::new(),
                            desc: None,
                        });
                    }
                }
                if let Some(def) = st.get("Default").and_then(Value::as_str) {
                    records.push(Record::Edge {
                        id: format!("e_{name}_default"),
                        enabled: true,
                        r#override: false,
                        from: name.clone(),
                        on: String::from("choose"),
                        to: def.to_string(),
                        priority: -1,
                        gates: Vec::new(),
                        effects: Vec::new(),
                        fault_to: None,
                        tags: BTreeMap::new(),
                        desc: None,
                    });
                }
            }
            "Pass" | "Wait" => {
                if let Some(next) = st.get("Next").and_then(Value::as_str) {
                    records.push(Record::Edge {
                        id: format!("e_{name}"),
                        enabled: true,
                        r#override: false,
                        from: name.clone(),
                        on: String::from("next"),
                        to: next.to_string(),
                        priority: 0,
                        gates: Vec::new(),
                        effects: Vec::new(),
                        fault_to: None,
                        tags: BTreeMap::new(),
                        desc: None,
                    });
                }
            }
            _ => {}
        }
    }

    Ok(records)
}

/// Exports canonical Exert records to Amazon States Language (ASL) JSON.
pub fn to_asl(records: &[Record]) -> Result<String, ExertError> {
    let mut start_at: Option<String> = None;
    let mut tool_ops: BTreeMap<String, String> = BTreeMap::new();
    let mut by_from: BTreeMap<String, Vec<&Record>> = BTreeMap::new();
    let mut all_targets = BTreeSet::new();

    for rec in records {
        match rec {
            Record::Meta {
                initial: Some(init),
                ..
            } => start_at = Some(init.clone()),
            Record::Tool { id, op, cmd, .. } => {
                let res = op
                    .clone()
                    .or_else(|| cmd.as_ref().map(|c| c.join(" ")))
                    .unwrap_or_else(|| id.clone());
                tool_ops.insert(id.clone(), res);
            }
            Record::Edge {
                enabled: true,
                from,
                to,
                fault_to,
                ..
            } => {
                if start_at.is_none() {
                    start_at = Some(from.clone());
                }
                all_targets.insert(to.clone());
                if let Some(ft) = fault_to {
                    all_targets.insert(ft.clone());
                }
                by_from.entry(from.clone()).or_default().push(rec);
            }
            _ => {}
        }
    }

    let mut states = Map::new();
    for (from, edges) in &by_from {
        if edges.len() == 1
            && let Record::Edge {
                to,
                effects,
                fault_to,
                ..
            } = edges[0]
        {
            let mut obj = Map::new();
            if let Some(eff) = effects.first() {
                obj.insert("Type".into(), json!("Task"));
                let res = tool_ops.get(eff).cloned().unwrap_or_else(|| eff.clone());
                obj.insert("Resource".into(), json!(res));
            } else {
                obj.insert("Type".into(), json!("Pass"));
            }
            if to == "END" {
                obj.insert("End".into(), json!(true));
            } else {
                obj.insert("Next".into(), json!(to));
            }
            if let Some(ft) = fault_to {
                obj.insert(
                    "Catch".into(),
                    json!([{ "ErrorEquals": ["States.ALL"], "Next": ft }]),
                );
            }
            states.insert(from.clone(), Value::Object(obj));
        } else {
            let mut choices = Vec::new();
            let mut default_next: Option<String> = None;
            for rec in edges {
                if let Record::Edge { to, gates, .. } = rec {
                    if gates.is_empty() {
                        default_next = Some(to.clone());
                    } else {
                        choices.push(json!({
                            "Variable": format!("$.{}", gates[0]),
                            "BooleanEquals": true,
                            "Next": to
                        }));
                    }
                }
            }
            let mut obj = Map::new();
            obj.insert("Type".into(), json!("Choice"));
            obj.insert("Choices".into(), Value::Array(choices));
            if let Some(def) = default_next {
                obj.insert("Default".into(), json!(def));
            }
            states.insert(from.clone(), Value::Object(obj));
        }
    }

    for tgt in all_targets {
        if tgt != "END" && !states.contains_key(&tgt) {
            states.insert(tgt, json!({ "Type": "Succeed" }));
        }
    }

    let doc = json!({
        "Comment": "Generated by exert conv",
        "StartAt": start_at.unwrap_or_else(|| String::from("Start")),
        "States": states
    });
    serde_json::to_string_pretty(&doc)
        .map_err(|e| ExertError::new("E_CONV_ASL", None, format!("serialize ASL: {e}")))
}
