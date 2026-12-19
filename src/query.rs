//! Detached `#![no_std]` tag/kind/keyword canon search and 1-hop DAG/FSA neighborhood queries (`feature = "query"`).

use crate::bitset::{FilterExpr, SmallBitSet, TagAxisKind};
use crate::canon::Canon;
use crate::dag::extract_refs;
use crate::model::Record;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One directed 1-hop neighbor link returned by [`neighbors_of`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeighborLink {
    /// Neighbor record or FSA state identifier.
    pub id: String,
    /// Neighbor entity kind (`fact`, `tool`, `gate`, `edge`, `state`, `acl`, `actor`).
    pub kind: String,
    /// Directed relationship label (`reads`, `needs`, `from`, `to`, `fault_to`, `gate`, `effect`, `role`).
    pub rel: String,
}

/// Bidirectional 1-hop DAG/FSA adjacency snapshot for one node or state ID.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeighborGraph {
    /// Upstream / incoming links pointing into this ID.
    pub incoming: Vec<NeighborLink>,
    /// Downstream / outgoing links pointing out of this ID.
    pub outgoing: Vec<NeighborLink>,
}

/// Structured query options for [`query_canon`].
#[derive(Debug, Clone, Default)]
pub struct QueryOpts<'a> {
    /// Space-separated keyword terms matched case-insensitively across serialized records.
    pub text: &'a str,
    /// Optional kind allowlist (`fact`, `tool`, `gate`, `edge`, `state`, `acl`, `actor`, `decision`, `upstream`).
    pub kinds: &'a [String],
    /// Optional `-F` tag/meta filters evaluated against `Canon::tag_interner` bitsets.
    pub filters: &'a [FilterExpr],
    /// Maximum number of matched rows returned (`1..=100`).
    pub limit: usize,
    /// When `true`, attaches 1-hop bidirectional [`NeighborGraph`] to each matched record.
    pub include_neighbors: bool,
}

fn record_info(rec: &Record) -> (&'static str, Option<&str>, bool) {
    match rec {
        Record::Meta { .. } => ("meta", None, true),
        Record::State { id, enabled, .. } => ("state", Some(id.as_str()), *enabled),
        Record::Fact { id, enabled, .. } => ("fact", Some(id.as_str()), *enabled),
        Record::Tool { id, enabled, .. } => ("tool", Some(id.as_str()), *enabled),
        Record::Gate { id, enabled, .. } => ("gate", Some(id.as_str()), *enabled),
        Record::Edge { id, enabled, .. } => ("edge", Some(id.as_str()), *enabled),
        Record::Upstream { id, enabled, .. } => ("upstream", Some(id.as_str()), *enabled),
        Record::Decision { id, enabled, .. } => ("decision", Some(id.as_str()), *enabled),
        Record::Acl { id, enabled, .. } => ("acl", Some(id.as_str()), *enabled),
        Record::Actor { id, enabled, .. } => ("actor", Some(id.as_str()), *enabled),
    }
}

fn push_link(list: &mut Vec<NeighborLink>, id: &str, kind: &str, rel: &str) {
    if !list
        .iter()
        .any(|l| l.id == id && l.kind == kind && l.rel == rel)
    {
        list.push(NeighborLink {
            id: id.to_string(),
            kind: kind.to_string(),
            rel: rel.to_string(),
        });
    }
}

/// Computes the 1-hop bidirectional DAG/FSA/RBAC neighborhood of `target_id`.
pub fn neighbors_of(canon: &Canon, target_id: &str) -> NeighborGraph {
    let mut g = NeighborGraph::default();

    for node in canon.execs.values() {
        let src_kind = if node.is_gate() { "gate" } else { "tool" };
        for dep in extract_refs(node) {
            let dst_kind = if let Some(d) = canon.execs.get(&dep) {
                if d.is_gate() { "gate" } else { "tool" }
            } else {
                "fact"
            };
            if node.id == target_id {
                push_link(&mut g.outgoing, &dep, dst_kind, "reads");
            }
            if dep == target_id {
                push_link(&mut g.incoming, &node.id, src_kind, "reads");
            }
        }
        for req in &node.needs {
            let dst_kind = canon
                .execs
                .get(req)
                .map(|d| if d.is_gate() { "gate" } else { "tool" })
                .unwrap_or("tool");
            if node.id == target_id {
                push_link(&mut g.outgoing, req, dst_kind, "needs");
            }
            if req == target_id {
                push_link(&mut g.incoming, &node.id, src_kind, "needs");
            }
        }
    }

    for edge in &canon.edges {
        if edge.id == target_id {
            push_link(&mut g.incoming, &edge.from, "state", "from");
            push_link(&mut g.outgoing, &edge.to, "state", "to");
            if let Some(ft) = &edge.fault_to {
                push_link(&mut g.outgoing, ft, "state", "fault_to");
            }
            for gate_id in &edge.gates {
                push_link(&mut g.outgoing, gate_id, "gate", "gate");
            }
            for eff_id in &edge.effects {
                let k = canon
                    .execs
                    .get(eff_id)
                    .map(|n| if n.is_gate() { "gate" } else { "tool" })
                    .unwrap_or("tool");
                push_link(&mut g.outgoing, eff_id, k, "effect");
            }
        }
        if edge.from == target_id {
            push_link(&mut g.outgoing, &edge.id, "edge", "from");
        }
        if edge.to == target_id {
            push_link(&mut g.incoming, &edge.id, "edge", "to");
        }
        if edge.fault_to.as_deref() == Some(target_id) {
            push_link(&mut g.incoming, &edge.id, "edge", "fault_to");
        }
        if edge.gates.iter().any(|x| x == target_id) {
            push_link(&mut g.incoming, &edge.id, "edge", "gate");
        }
        if edge.effects.iter().any(|x| x == target_id) {
            push_link(&mut g.incoming, &edge.id, "edge", "effect");
        }
    }

    for actor in canon.actors.values() {
        for role in &actor.roles {
            if actor.id == target_id {
                push_link(&mut g.outgoing, role, "acl", "role");
            }
            if role == target_id {
                push_link(&mut g.incoming, &actor.id, "actor", "role");
            }
        }
    }

    g
}

/// Searches `canon` records using keyword terms, kind filters, bitset tag filters, and optional 1-hop neighbors.
pub fn query_canon(canon: &Canon, opts: &QueryOpts<'_>) -> Value {
    let terms: Vec<String> = opts
        .text
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let limit = opts.limit.clamp(1, 100);
    let empty_bits = SmallBitSet::new();

    let mut scored: Vec<(usize, Value)> = Vec::new();
    for (file, line, rec) in &canon.records {
        let (kind, id_opt, enabled) = record_info(rec);
        if !opts.kinds.is_empty() && !opts.kinds.iter().any(|k| k == kind) {
            continue;
        }
        let id_str = id_opt.unwrap_or("");
        let tag_bits = id_opt
            .and_then(|id| canon.record_tag_bits.get(id))
            .unwrap_or(&empty_bits);
        if !opts.filters.is_empty()
            && !canon.matches_filters(id_str, kind, enabled, tag_bits, opts.filters)
        {
            continue;
        }

        let serialized = serde_json::to_string(rec).unwrap_or_default();
        let hay = serialized.to_ascii_lowercase();
        let score: usize = if terms.is_empty() {
            1
        } else {
            terms.iter().filter(|t| hay.contains(t.as_str())).count()
        };
        if score == 0 {
            continue;
        }

        let mut item = json!({
            "loc": format!("{file}:{line}"),
            "score": score,
            "record": rec,
        });
        if opts.include_neighbors
            && let Some(id) = id_opt
            && let Some(obj) = item.as_object_mut()
        {
            obj.insert(String::from("neighbors"), json!(neighbors_of(canon, id)));
        }
        scored.push((score, item));
    }

    scored.sort_by_key(|(s, _)| core::cmp::Reverse(*s));
    let matches: Vec<Value> = scored.into_iter().take(limit).map(|(_, v)| v).collect();

    let mut axes: BTreeMap<String, Value> = BTreeMap::new();
    for (k, meta) in canon.tag_interner.axes() {
        axes.insert(
            k.clone(),
            json!({
                "mode": match meta.kind {
                    TagAxisKind::Mutex => "mutex",
                    TagAxisKind::Set => "set",
                },
                "values": meta.values,
            }),
        );
    }

    json!({
        "matches": matches,
        "total": matches.len(),
        "axes": axes,
    })
}

/// Returns a rich single-node summary (`loc`, `record`, `deps`, `needs`, `neighbors`) for `exert://node/{id}`.
pub fn read_node_resource(canon: &Canon, id: &str) -> Option<Value> {
    let rec = canon.records.iter().rev().find(|(_, _, r)| {
        let (_, rid, _) = record_info(r);
        rid == Some(id)
    })?;
    let deps: Vec<String> = canon
        .execs
        .get(id)
        .map(|n| extract_refs(n).into_iter().collect())
        .unwrap_or_default();
    let needs: Vec<String> = canon
        .execs
        .get(id)
        .map(|n| n.needs.clone())
        .unwrap_or_default();
    Some(json!({
        "loc": format!("{}:{}", rec.0, rec.1),
        "record": rec.2,
        "deps": deps,
        "needs": needs,
        "neighbors": neighbors_of(canon, id),
    }))
}
