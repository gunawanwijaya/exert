//! Kahn topological sort, cycle detection, and `$id` / `$id.path` / `...$id` binding resolution.

use crate::canon::{Canon, ExecNode};
use crate::model::{CallReq, ExertError, Handler};
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::Value;

/// Extracts root `$id` references (excluding built-in `$root`) from an executable node.
pub fn extract_refs(node: &ExecNode) -> BTreeSet<String> {
    let mut refs = BTreeSet::new();
    if let Some(cmd) = &node.cmd {
        for tok in cmd {
            if let Some(root) = parse_ref_root(tok) {
                refs.insert(root);
            }
        }
    }
    if let Some(args) = &node.args {
        for v in args {
            collect_value_refs(v, &mut refs);
        }
    }
    if let Some(s) = &node.stdin
        && let Some(root) = parse_ref_root(s)
    {
        refs.insert(root);
    }
    refs
}

fn collect_value_refs(val: &Value, out: &mut BTreeSet<String>) {
    match val {
        Value::String(s) => {
            if let Some(root) = parse_ref_root(s) {
                out.insert(root);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_value_refs(item, out);
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                collect_value_refs(v, out);
            }
        }
        _ => {}
    }
}

fn parse_ref_root(tok: &str) -> Option<String> {
    let body = tok.strip_prefix("...$").or_else(|| tok.strip_prefix('$'))?;
    let root = body.split('.').next().unwrap_or("");
    if root.is_empty() || root == "root" {
        None
    } else {
        Some(root.to_string())
    }
}

/// Resolves the topological execution order (dependencies first) for `targets` using Kahn's algorithm.
pub fn topo_order(canon: &Canon, targets: &[String]) -> Result<Vec<String>, Vec<ExertError>> {
    let mut errors = Vec::new();
    let mut needed = BTreeSet::new();
    let mut queue = VecDeque::new();

    for t in targets {
        if !canon.execs.contains_key(t) {
            errors.push(ExertError::new(
                "E_UNKNOWN_NODE",
                Some(t.clone()),
                format!("unknown tool or gate '{t}'"),
            ));
            continue;
        }
        if needed.insert(t.clone()) {
            queue.push_back(t.clone());
        }
    }

    while let Some(id) = queue.pop_front() {
        let Some(node) = canon.execs.get(&id) else {
            continue;
        };
        if !node.enabled {
            errors.push(ExertError::new(
                "E_NODE_DISABLED",
                Some(id.clone()),
                format!("referenced node '{id}' is disabled"),
            ));
            continue;
        }
        for dep in extract_refs(node) {
            if let Some(dep_exec) = canon.execs.get(&dep) {
                if !dep_exec.enabled {
                    errors.push(ExertError::new(
                        "E_NODE_DISABLED",
                        Some(dep.clone()),
                        format!("dependency '{dep}' required by '{id}' is disabled"),
                    ));
                } else if needed.insert(dep.clone()) {
                    queue.push_back(dep);
                }
            } else if !canon.facts.contains_key(&dep) {
                errors.push(ExertError::new(
                    "E_UNKNOWN_REF",
                    Some(id.clone()),
                    format!("unresolved reference '${dep}' in '{id}' ({})", node.loc),
                ));
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    // Kahn's topological sort over the subgraph `needed`.
    let mut in_deg: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in &needed {
        in_deg.insert(id.clone(), 0);
    }
    for id in &needed {
        let node = &canon.execs[id];
        for dep in extract_refs(node) {
            if needed.contains(&dep) {
                *in_deg.get_mut(id).expect("indexed") += 1;
                dependents.entry(dep).or_default().push(id.clone());
            }
        }
    }

    let mut ready = VecDeque::new();
    for id in &canon.exec_order {
        if in_deg.get(id) == Some(&0) {
            ready.push_back(id.clone());
        }
    }

    let mut order = Vec::with_capacity(needed.len());
    while let Some(curr) = ready.pop_front() {
        order.push(curr.clone());
        if let Some(nexts) = dependents.get(&curr) {
            for next in nexts {
                let deg = in_deg.get_mut(next).expect("indexed");
                *deg -= 1;
                if *deg == 0 {
                    ready.push_back(next.clone());
                }
            }
        }
    }

    if order.len() != needed.len() {
        let cycle_nodes: Vec<String> = in_deg
            .into_iter()
            .filter_map(|(k, d)| (d > 0).then_some(k))
            .collect();
        return Err(alloc::vec![ExertError::new(
            "E_DAG_CYCLE",
            cycle_nodes.first().cloned(),
            format!("cyclic dependency involving: {}", cycle_nodes.join(", ")),
        )]);
    }

    Ok(order)
}

fn lookup_binding<'a>(
    path: &str,
    node_root: &str,
    canon: &'a Canon,
    facts: &'a BTreeMap<String, Value>,
    memo: &'a BTreeMap<String, Value>,
) -> Result<Value, String> {
    if path == "root" {
        return Ok(Value::String(node_root.to_string()));
    }
    let mut segs = path.split('.');
    let root_id = segs.next().unwrap_or("");
    let base: &Value = if let Some(v) = memo.get(root_id) {
        v
    } else if let Some(v) = facts.get(root_id) {
        v
    } else if let Some(f) = canon.facts.get(root_id)
        && f.enabled
        && let Some(def) = &f.default
    {
        def
    } else {
        return Err(root_id.to_string());
    };

    let mut curr = base;
    for seg in segs {
        curr = match curr {
            Value::Object(map) => map.get(seg).ok_or_else(|| path.to_string())?,
            Value::Array(arr) => {
                let idx = seg.parse::<usize>().map_err(|_| path.to_string())?;
                arr.get(idx).ok_or_else(|| path.to_string())?
            }
            _ => return Err(path.to_string()),
        };
    }
    Ok(curr.clone())
}

fn value_to_arg_string(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn resolve_json_template(
    val: &Value,
    node_root: &str,
    canon: &Canon,
    facts: &BTreeMap<String, Value>,
    memo: &BTreeMap<String, Value>,
    missing: &mut BTreeSet<String>,
) -> Value {
    match val {
        Value::String(s) => {
            if let Some(path) = s.strip_prefix('$') {
                match lookup_binding(path, node_root, canon, facts, memo) {
                    Ok(v) => v,
                    Err(m) => {
                        missing.insert(m);
                        Value::Null
                    }
                }
            } else {
                Value::String(s.clone())
            }
        }
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                if let Value::String(s) = item
                    && let Some(path) = s.strip_prefix("...$")
                {
                    match lookup_binding(path, node_root, canon, facts, memo) {
                        Ok(Value::Array(spread)) => out.extend(spread),
                        Ok(single) => out.push(single),
                        Err(m) => {
                            missing.insert(m);
                        }
                    }
                } else {
                    out.push(resolve_json_template(
                        item, node_root, canon, facts, memo, missing,
                    ));
                }
            }
            Value::Array(out)
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                out.insert(
                    k.clone(),
                    resolve_json_template(v, node_root, canon, facts, memo, missing),
                );
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Resolves all `$id` and `...$id` bindings on `node`, failing closed with `E_FACT_MISSING`.
pub fn build_call(
    node: &ExecNode,
    canon: &Canon,
    facts: &BTreeMap<String, Value>,
    memo: &BTreeMap<String, Value>,
) -> Result<CallReq, ExertError> {
    let mut missing = BTreeSet::new();
    let handler = if let Some(cmd) = &node.cmd {
        let mut argv = Vec::with_capacity(cmd.len());
        for tok in cmd {
            if let Some(path) = tok.strip_prefix("...$") {
                match lookup_binding(path, &node.root, canon, facts, memo) {
                    Ok(Value::Array(items)) => {
                        for it in items {
                            argv.push(value_to_arg_string(&it));
                        }
                    }
                    Ok(single) => argv.push(value_to_arg_string(&single)),
                    Err(m) => {
                        missing.insert(m);
                    }
                }
            } else if let Some(path) = tok.strip_prefix('$') {
                match lookup_binding(path, &node.root, canon, facts, memo) {
                    Ok(v) => argv.push(value_to_arg_string(&v)),
                    Err(m) => {
                        missing.insert(m);
                    }
                }
            } else {
                argv.push(tok.clone());
            }
        }
        Handler::Cmd {
            argv,
            cwd: node.root.clone(),
        }
    } else {
        let op = node.op.clone().unwrap_or_default();
        let resolved_args = match &node.args {
            Some(raw_args) => {
                match resolve_json_template(
                    &Value::Array(raw_args.clone()),
                    &node.root,
                    canon,
                    facts,
                    memo,
                    &mut missing,
                ) {
                    Value::Array(v) => v,
                    _ => Vec::new(),
                }
            }
            None => Vec::new(),
        };
        Handler::Op {
            op,
            args: resolved_args,
        }
    };

    let stdin = if let Some(s) = &node.stdin {
        if let Some(path) = s.strip_prefix('$') {
            match lookup_binding(path, &node.root, canon, facts, memo) {
                Ok(v) => Some(v),
                Err(m) => {
                    missing.insert(m);
                    None
                }
            }
        } else {
            Some(Value::String(s.clone()))
        }
    } else {
        None
    };

    if !missing.is_empty() {
        let list: Vec<String> = missing.into_iter().collect();
        return Err(ExertError {
            code: String::from("E_FACT_MISSING"),
            id: Some(node.id.clone()),
            msg: alloc::vec![format!(
                "missing required binding(s) for '{}': {}",
                node.id,
                list.join(", ")
            )],
            detail: Some(serde_json::json!({ "missing": list })),
        });
    }

    Ok(CallReq {
        id: node.id.clone(),
        handler,
        stdin,
        timeout_ms: node.timeout_ms,
    })
}
