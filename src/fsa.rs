//! Static topology validation and pausable Sans-I/O coroutine (single-step & parallel wave) for `check`, `probe`, and `step`.

use crate::bitset::FilterExpr;
use crate::canon::{Canon, EdgeNode};
use crate::dag::{build_call, extract_deps, topo_waves, validate_dag};
use crate::model::{BatchOut, CallReq, Envelope, ExertError, NodeStatus, StepOut};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Static validation summary returned by [`Canon::validate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationReport {
    /// Deterministic FNV-1a fingerprint of the loaded canon.
    pub fingerprint: String,
    /// Number of active explicit `state` circuit-breakers.
    pub states: usize,
    /// Number of active `fact` declarations.
    pub facts: usize,
    /// Number of active `tool` declarations.
    pub tools: usize,
    /// Number of active `gate` declarations.
    pub gates: usize,
    /// Number of active `edge` declarations.
    pub edges: usize,
    /// Number of disabled `state`, `tool`, `gate`, or `edge` declarations.
    pub disabled: usize,
}

impl Canon {
    /// Validates DAG acyclicity, `$id`/`needs` refs, FSA topology, ACL targets, and auth env keys with 0 execution.
    pub fn validate(&self) -> Result<ValidationReport, Vec<ExertError>> {
        let mut errors = Vec::new();

        if let Err(e) = validate_dag(self) {
            errors.extend(e);
        }

        for edge in &self.edges {
            for g in &edge.gates {
                match self.execs.get(g) {
                    Some(n) if n.is_gate() => {}
                    _ => errors.push(ExertError::new(
                        "E_UNKNOWN_GATE",
                        Some(edge.id.clone()),
                        format!("edge '{}' references unknown gate '{g}'", edge.id),
                    )),
                }
            }
            for eff in &edge.effects {
                if !self.execs.contains_key(eff) {
                    errors.push(ExertError::new(
                        "E_UNKNOWN_EFFECT",
                        Some(edge.id.clone()),
                        format!("edge '{}' references unknown effect '{eff}'", edge.id),
                    ));
                }
            }
        }

        errors.extend(self.acl_index.validate_patterns(&self.acls));

        fn is_valid_env_key(k: &str) -> bool {
            let mut chars = k.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            if !(first.is_ascii_uppercase() || first == '_') {
                return false;
            }
            chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        }

        let mut seen_env_keys: BTreeMap<String, String> = BTreeMap::new();
        if let Some(se) = &self.session_env {
            if !is_valid_env_key(se) {
                errors.push(ExertError::new(
                    "E_INVALID_ENV_KEY",
                    Some(String::from("meta.session_env")),
                    format!("meta.session_env '{se}' must match ^[A-Z_][A-Z0-9_]*$"),
                ));
            } else {
                seen_env_keys.insert(se.clone(), String::from("meta.session_env"));
            }
        }

        let mut any_kdf_actor = false;
        for actor in self.actors.values().filter(|a| a.is_enabled()) {
            for role in &actor.roles {
                if !self.acls.contains_key(role) {
                    errors.push(ExertError::new(
                        "E_UNKNOWN_ACL",
                        Some(actor.id.clone()),
                        format!("actor '{}' references unknown acl role '{role}'", actor.id),
                    ));
                }
            }

            let cred_env = match (&actor.kdf_env, &actor.token_env) {
                (Some(k), None) => {
                    any_kdf_actor = true;
                    Some(("kdf_env", k))
                }
                (None, Some(t)) => Some(("token_env", t)),
                (Some(_), Some(_)) => {
                    errors.push(ExertError::new(
                        "E_SCHEMA_ACTOR_CRED",
                        Some(actor.id.clone()),
                        format!(
                            "actor '{}' cannot declare both 'kdf_env' and 'token_env' (strict XOR)",
                            actor.id
                        ),
                    ));
                    None
                }
                (None, None) => {
                    errors.push(ExertError::new(
                        "E_SCHEMA_ACTOR_CRED",
                        Some(actor.id.clone()),
                        format!(
                            "actor '{}' must declare exactly one of 'kdf_env' or 'token_env'",
                            actor.id
                        ),
                    ));
                    None
                }
            };

            if let Some((field, key)) = cred_env {
                if !is_valid_env_key(key) {
                    errors.push(ExertError::new(
                        "E_INVALID_ENV_KEY",
                        Some(actor.id.clone()),
                        format!(
                            "actor '{}' {field} '{key}' must match ^[A-Z_][A-Z0-9_]*$",
                            actor.id
                        ),
                    ));
                } else if let Some(prev_owner) = seen_env_keys.get(key) {
                    errors.push(ExertError::new(
                        "E_DUP_ENV_KEY",
                        Some(actor.id.clone()),
                        format!(
                            "env key '{key}' on actor '{}' is already bound to '{prev_owner}'",
                            actor.id
                        ),
                    ));
                } else {
                    seen_env_keys.insert(key.clone(), actor.id.clone());
                }
            }
        }

        if any_kdf_actor && self.session_env.is_none() {
            errors.push(ExertError::new(
                "E_MISSING_SESSION_ENV",
                Some(String::from("meta")),
                "meta.session_env is required when any enabled actor uses 'kdf_env'",
            ));
        }

        if !errors.is_empty() {
            return Err(errors);
        }

        let disabled = self
            .states
            .values()
            .filter(|s| !s.flags.is_enabled())
            .count()
            + self.execs.values().filter(|e| !e.is_enabled()).count()
            + self.edges.iter().filter(|e| !e.is_enabled()).count();

        Ok(ValidationReport {
            fingerprint: self.fingerprint.clone(),
            states: self
                .states
                .values()
                .filter(|s| s.flags.is_enabled())
                .count(),
            facts: self.facts.values().filter(|f| f.is_enabled()).count(),
            tools: self
                .execs
                .values()
                .filter(|e| e.is_enabled() && !e.is_gate())
                .count(),
            gates: self
                .execs
                .values()
                .filter(|e| e.is_enabled() && e.is_gate())
                .count(),
            edges: self.edges.iter().filter(|e| e.is_enabled()).count(),
            disabled,
        })
    }
}

#[derive(Debug, Clone)]
enum Mode {
    Check {
        targets: Vec<String>,
        waves: Vec<Vec<String>>,
        wave_idx: usize,
        node_idx: usize,
        waived: Vec<String>,
        errors: Vec<ExertError>,
    },
    Probe {
        state: String,
        candidates: Vec<EdgeNode>,
        edge_idx: usize,
        waves: Vec<Vec<String>>,
        wave_idx: usize,
        node_idx: usize,
        edge_waived: Vec<String>,
        passable: Vec<Value>,
        blocked: BTreeMap<String, Vec<ExertError>>,
        edge_errs: Vec<ExertError>,
    },
    Step {
        state: String,
        event: String,
        dry_run: bool,
        candidates: Vec<EdgeNode>,
        edge_idx: usize,
        phase2: bool,
        waves: Vec<Vec<String>>,
        wave_idx: usize,
        node_idx: usize,
        waived: Vec<String>,
        effect_results: BTreeMap<String, Value>,
        edge_errs: Vec<ExertError>,
        all_errs: Vec<ExertError>,
    },
}

/// Pausable Sans-I/O execution session with per-step DP memoization, continuous dispatch, and `stage_total_ms` / `stage_ms` timings.
#[derive(Debug, Clone)]
pub struct Session {
    canon: Canon,
    facts: BTreeMap<String, Value>,
    memo: BTreeMap<String, Value>,
    memo_err: BTreeMap<String, Vec<ExertError>>,
    stage_ms: BTreeMap<String, u64>,
    pending: BTreeSet<String>,
    mode: Mode,
    done: Option<Envelope>,
}

fn select_check_targets(
    canon: &Canon,
    targets: Vec<String>,
    filters: &[FilterExpr],
) -> Result<Vec<String>, Vec<ExertError>> {
    if !targets.is_empty() {
        if filters.is_empty() {
            return Ok(targets);
        }
        let mut errs = Vec::new();
        let mut out = Vec::new();
        for id in targets {
            let Some(node) = canon.execs.get(&id) else {
                errs.push(ExertError::new(
                    "E_UNKNOWN_NODE",
                    Some(id.clone()),
                    format!("unknown tool or gate '{id}'"),
                ));
                continue;
            };
            let kind = if node.is_gate() { "gate" } else { "tool" };
            if canon.matches_filters(&node.id, kind, node.is_enabled(), &node.tag_bits, filters) {
                out.push(id);
            }
        }
        return if errs.is_empty() { Ok(out) } else { Err(errs) };
    }

    let explicit_kind_filter = filters.iter().any(|f| f.key == "@kind");
    let mut out = Vec::new();
    for id in &canon.exec_order {
        let Some(node) = canon.execs.get(id) else {
            continue;
        };
        if !explicit_kind_filter && !node.is_gate() {
            continue;
        }
        let kind = if node.is_gate() { "gate" } else { "tool" };
        if canon.matches_filters(&node.id, kind, node.is_enabled(), &node.tag_bits, filters) {
            out.push(id.clone());
        }
    }
    Ok(out)
}

fn sorted_edges(canon: &Canon, state: &str, event: Option<&str>) -> Vec<EdgeNode> {
    let mut matched: Vec<EdgeNode> = canon
        .edges
        .iter()
        .filter(|e| e.is_enabled() && e.from == state && event.is_none_or(|ev| e.on == ev))
        .cloned()
        .collect();
    matched.sort_by_key(|a| core::cmp::Reverse(a.priority));
    matched
}

fn push_unique(list: &mut Vec<String>, id: &str) {
    if !list.iter().any(|s| s == id) {
        list.push(id.to_string());
    }
}

fn failed_dep<'a>(
    canon: &Canon,
    memo_err: &'a BTreeMap<String, Vec<ExertError>>,
    node_id: &str,
) -> Option<&'a Vec<ExertError>> {
    let node = canon.execs.get(node_id)?;
    for dep in extract_deps(node) {
        if let Some(errs) = memo_err.get(&dep) {
            return Some(errs);
        }
    }
    None
}

fn total_stage_ms(stage_ms: &BTreeMap<String, u64>) -> u64 {
    stage_ms.values().copied().sum()
}

fn build_check_envelope(
    targets: &[String],
    waves: &[Vec<String>],
    waived: &[String],
    memo: &BTreeMap<String, Value>,
    stage_ms: &BTreeMap<String, u64>,
    errors: &[ExertError],
) -> Envelope {
    if errors.is_empty() {
        let mut passed = Vec::new();
        let mut out = serde_json::Map::new();
        for t in targets {
            if waived.contains(t) {
                continue;
            }
            passed.push(t.clone());
            if let Some(v) = memo.get(t) {
                out.insert(t.clone(), v.clone());
            }
        }
        Envelope::ok(json!({
            "passed": passed,
            "waived": waived,
            "results": out,
            "stage_ms": stage_ms,
            "stage_total_ms": total_stage_ms(stage_ms),
        }))
    } else {
        let mut order: BTreeMap<&str, usize> = BTreeMap::new();
        let mut seq = 0usize;
        for w in waves {
            for id in w {
                order.entry(id.as_str()).or_insert_with(|| {
                    let cur = seq;
                    seq += 1;
                    cur
                });
            }
        }
        let mut sorted: Vec<(usize, usize, ExertError)> = errors
            .iter()
            .enumerate()
            .map(|(orig, err)| {
                let pos = err
                    .id
                    .as_deref()
                    .and_then(|id| order.get(id).copied())
                    .unwrap_or(usize::MAX);
                (pos, orig, err.clone())
            })
            .collect();
        sorted.sort_by_key(|(pos, orig, _)| (*pos, *orig));
        Envelope::err(sorted.into_iter().map(|(_, _, e)| e).collect())
    }
}

impl Session {
    /// Starts a stateless CI/DAG evaluation over explicit `targets` (or all declared `gate` nodes if empty).
    pub fn check(canon: Canon, targets: Vec<String>, facts: BTreeMap<String, Value>) -> Self {
        Self::check_filtered(canon, targets, &[], facts)
    }

    /// Starts a stateless CI/DAG evaluation filtered by `-F` [`FilterExpr`] predicates.
    pub fn check_filtered(
        canon: Canon,
        targets: Vec<String>,
        filters: &[FilterExpr],
        facts: BTreeMap<String, Value>,
    ) -> Self {
        let (resolved_targets, waves, done) = match select_check_targets(&canon, targets, filters) {
            Ok(sel) => match topo_waves(&canon, &sel) {
                Ok(w) => (sel, w, None),
                Err(errs) => (sel, Vec::new(), Some(Envelope::err(errs))),
            },
            Err(errs) => (Vec::new(), Vec::new(), Some(Envelope::err(errs))),
        };
        Self {
            canon,
            facts,
            memo: BTreeMap::new(),
            memo_err: BTreeMap::new(),
            stage_ms: BTreeMap::new(),
            pending: BTreeSet::new(),
            mode: Mode::Check {
                targets: resolved_targets,
                waves,
                wave_idx: 0,
                node_idx: 0,
                waived: Vec::new(),
                errors: Vec::new(),
            },
            done,
        }
    }

    /// Starts a Phase-1 read-only FSA probe from `state` (optionally filtered by `event`).
    pub fn probe(
        canon: Canon,
        state: String,
        event: Option<String>,
        facts: BTreeMap<String, Value>,
    ) -> Self {
        let candidates = sorted_edges(&canon, &state, event.as_deref());
        Self {
            canon,
            facts,
            memo: BTreeMap::new(),
            memo_err: BTreeMap::new(),
            stage_ms: BTreeMap::new(),
            pending: BTreeSet::new(),
            mode: Mode::Probe {
                state,
                candidates,
                edge_idx: 0,
                waves: Vec::new(),
                wave_idx: 0,
                node_idx: 0,
                edge_waived: Vec::new(),
                passable: Vec::new(),
                blocked: BTreeMap::new(),
                edge_errs: Vec::new(),
            },
            done: None,
        }
    }

    /// Starts a two-phase FSA transition from `(state, event)` (`dry_run = true` skips Phase-2 effects).
    pub fn step(
        canon: Canon,
        state: String,
        event: String,
        facts: BTreeMap<String, Value>,
        dry_run: bool,
    ) -> Self {
        let candidates = sorted_edges(&canon, &state, Some(&event));
        let done = if canon.is_state_disabled(&state) {
            Some(Envelope::err(alloc::vec![ExertError::new(
                "E_STATE_DISABLED",
                Some(state.clone()),
                format!("source state '{state}' is disabled"),
            )]))
        } else if candidates.is_empty() {
            Some(Envelope::err(alloc::vec![ExertError::new(
                "E_NO_EDGE",
                Some(state.clone()),
                format!("no active edge from state '{state}' on event '{event}'"),
            )]))
        } else {
            None
        };
        Self {
            canon,
            facts,
            memo: BTreeMap::new(),
            memo_err: BTreeMap::new(),
            stage_ms: BTreeMap::new(),
            pending: BTreeSet::new(),
            mode: Mode::Step {
                state,
                event,
                dry_run,
                candidates,
                edge_idx: 0,
                phase2: false,
                waves: Vec::new(),
                wave_idx: 0,
                node_idx: 0,
                waived: Vec::new(),
                effect_results: BTreeMap::new(),
                edge_errs: Vec::new(),
                all_errs: Vec::new(),
            },
            done,
        }
    }

    fn pull_calls(&mut self, max_batch: usize) -> BatchOut {
        if let Some(env) = &self.done {
            return BatchOut::Done {
                result: env.clone(),
            };
        }
        if let Some(pending) = self.pending.iter().next() {
            return BatchOut::Done {
                result: Envelope::err(alloc::vec![ExertError::new(
                    "E_AWAITING_RESUME",
                    Some(pending.clone()),
                    format!("must call resume('{pending}', envelope) before advancing"),
                )]),
            };
        }

        loop {
            match &mut self.mode {
                Mode::Check {
                    targets,
                    waves,
                    wave_idx,
                    node_idx,
                    waived,
                    errors,
                } => {
                    while *wave_idx < waves.len() && *node_idx >= waves[*wave_idx].len() {
                        *wave_idx += 1;
                        *node_idx = 0;
                    }
                    if *wave_idx >= waves.len() {
                        let env = build_check_envelope(
                            targets,
                            waves,
                            waived,
                            &self.memo,
                            &self.stage_ms,
                            errors,
                        );
                        self.done = Some(env.clone());
                        return BatchOut::Done { result: env };
                    }

                    let mut batch: Vec<CallReq> = Vec::new();
                    while *node_idx < waves[*wave_idx].len() && batch.len() < max_batch {
                        let id = waves[*wave_idx][*node_idx].clone();
                        *node_idx += 1;
                        if self.memo.contains_key(&id) {
                            continue;
                        }
                        if let Some(cached_errs) = self.memo_err.get(&id) {
                            errors.extend(cached_errs.clone());
                            continue;
                        }
                        let node = &self.canon.execs[&id];
                        if node.status() == NodeStatus::DisabledPass {
                            push_unique(waived, &id);
                            continue;
                        }
                        if failed_dep(&self.canon, &self.memo_err, &id).is_some() {
                            self.memo_err.entry(id).or_default();
                            continue;
                        }
                        match build_call(node, &self.canon, &self.facts, &self.memo) {
                            Ok(call) => {
                                self.pending.insert(id);
                                batch.push(call);
                            }
                            Err(err) => {
                                self.memo_err.insert(id, alloc::vec![err.clone()]);
                                errors.push(err);
                            }
                        }
                    }
                    if !batch.is_empty() {
                        return BatchOut::Calls { calls: batch };
                    }
                }

                Mode::Probe {
                    state,
                    candidates,
                    edge_idx,
                    waves,
                    wave_idx,
                    node_idx,
                    edge_waived,
                    passable,
                    blocked,
                    edge_errs,
                } => {
                    if *edge_idx >= candidates.len() {
                        let env = Envelope::ok(json!({
                            "state": state,
                            "passable": passable,
                            "blocked": blocked,
                            "stage_ms": self.stage_ms,
                            "stage_total_ms": total_stage_ms(&self.stage_ms),
                        }));
                        self.done = Some(env.clone());
                        return BatchOut::Done { result: env };
                    }
                    if *wave_idx == 0 && *node_idx == 0 && waves.is_empty() && edge_errs.is_empty()
                    {
                        let edge = &candidates[*edge_idx];
                        if self.canon.is_state_disabled(state) {
                            edge_errs.push(ExertError::new(
                                "E_STATE_DISABLED",
                                Some(state.clone()),
                                format!("source state '{state}' is disabled"),
                            ));
                        } else if self.canon.is_state_disabled(&edge.to) {
                            edge_errs.push(ExertError::new(
                                "E_STATE_DISABLED",
                                Some(edge.to.clone()),
                                format!("target state '{}' is disabled", edge.to),
                            ));
                        } else {
                            match topo_waves(&self.canon, &edge.gates) {
                                Ok(w) => *waves = w,
                                Err(errs) => {
                                    blocked.insert(edge.id.clone(), errs);
                                    *edge_idx += 1;
                                    continue;
                                }
                            }
                        }
                    }
                    if !edge_errs.is_empty() {
                        blocked
                            .insert(candidates[*edge_idx].id.clone(), core::mem::take(edge_errs));
                        waves.clear();
                        edge_waived.clear();
                        *wave_idx = 0;
                        *node_idx = 0;
                        *edge_idx += 1;
                        continue;
                    }
                    while *wave_idx < waves.len() && *node_idx >= waves[*wave_idx].len() {
                        *wave_idx += 1;
                        *node_idx = 0;
                    }
                    if *wave_idx >= waves.len() {
                        let e = &candidates[*edge_idx];
                        let mut item = json!({
                            "edge": e.id,
                            "on": e.on,
                            "to": e.to,
                            "priority": e.priority,
                        });
                        if !edge_waived.is_empty()
                            && let Some(obj) = item.as_object_mut()
                        {
                            obj.insert(String::from("waived"), json!(edge_waived));
                        }
                        passable.push(item);
                        waves.clear();
                        edge_waived.clear();
                        *wave_idx = 0;
                        *node_idx = 0;
                        *edge_idx += 1;
                        continue;
                    }

                    let mut batch: Vec<CallReq> = Vec::new();
                    while *node_idx < waves[*wave_idx].len() && batch.len() < max_batch {
                        let id = waves[*wave_idx][*node_idx].clone();
                        *node_idx += 1;
                        if self.memo.contains_key(&id) {
                            continue;
                        }
                        if let Some(cached) = self.memo_err.get(&id) {
                            edge_errs.extend(cached.clone());
                            continue;
                        }
                        let node = &self.canon.execs[&id];
                        if node.status() == NodeStatus::DisabledPass {
                            push_unique(edge_waived, &id);
                            continue;
                        }
                        if let Some(dep_errs) =
                            failed_dep(&self.canon, &self.memo_err, &id).cloned()
                        {
                            if !dep_errs.is_empty() {
                                edge_errs.extend(dep_errs);
                            } else if edge_errs.is_empty() {
                                edge_errs.push(ExertError::new(
                                    "E_DEP_FAILED",
                                    Some(id.clone()),
                                    format!("skipped '{id}' because an upstream dependency failed"),
                                ));
                            }
                            self.memo_err.entry(id).or_default();
                            continue;
                        }
                        match build_call(node, &self.canon, &self.facts, &self.memo) {
                            Ok(call) => {
                                self.pending.insert(id);
                                batch.push(call);
                            }
                            Err(err) => {
                                self.memo_err.insert(id, alloc::vec![err.clone()]);
                                edge_errs.push(err);
                            }
                        }
                    }
                    if !batch.is_empty() {
                        return BatchOut::Calls { calls: batch };
                    }
                }

                Mode::Step {
                    state,
                    event,
                    dry_run,
                    candidates,
                    edge_idx,
                    phase2,
                    waves,
                    wave_idx,
                    node_idx,
                    waived,
                    effect_results,
                    edge_errs,
                    all_errs,
                } => {
                    if !*phase2 {
                        if *edge_idx >= candidates.len() {
                            let env = Envelope::err(if all_errs.is_empty() {
                                alloc::vec![ExertError::new(
                                    "E_TRANSITION_BLOCKED",
                                    Some(state.clone()),
                                    format!("no edge passed for ({state}, {event})"),
                                )]
                            } else {
                                all_errs.clone()
                            });
                            self.done = Some(env.clone());
                            return BatchOut::Done { result: env };
                        }
                        if *wave_idx == 0
                            && *node_idx == 0
                            && waves.is_empty()
                            && edge_errs.is_empty()
                        {
                            let edge = &candidates[*edge_idx];
                            if self.canon.is_state_disabled(&edge.to) {
                                all_errs.push(ExertError::new(
                                    "E_STATE_DISABLED",
                                    Some(edge.to.clone()),
                                    format!("target state '{}' is disabled", edge.to),
                                ));
                                waived.clear();
                                *edge_idx += 1;
                                continue;
                            }
                            match topo_waves(&self.canon, &edge.gates) {
                                Ok(w) => *waves = w,
                                Err(errs) => {
                                    all_errs.extend(errs);
                                    waived.clear();
                                    *edge_idx += 1;
                                    continue;
                                }
                            }
                        }
                        if !edge_errs.is_empty() {
                            all_errs.append(edge_errs);
                            waves.clear();
                            waived.clear();
                            *wave_idx = 0;
                            *node_idx = 0;
                            *edge_idx += 1;
                            continue;
                        }
                        while *wave_idx < waves.len() && *node_idx >= waves[*wave_idx].len() {
                            *wave_idx += 1;
                            *node_idx = 0;
                        }
                        if *wave_idx >= waves.len() {
                            let edge = &candidates[*edge_idx];
                            if *dry_run || edge.effects.is_empty() {
                                let env = Envelope::ok(json!({
                                    "from": state,
                                    "on": event,
                                    "edge": edge.id,
                                    "to": edge.to,
                                    "dry_run": *dry_run,
                                    "effects": effect_results,
                                    "waived": waived,
                                    "stage_ms": self.stage_ms,
                                    "stage_total_ms": total_stage_ms(&self.stage_ms),
                                }));
                                self.done = Some(env.clone());
                                return BatchOut::Done { result: env };
                            }
                            *phase2 = true;
                            *wave_idx = 0;
                            *node_idx = 0;
                            match topo_waves(&self.canon, &edge.effects) {
                                Ok(w) => *waves = w,
                                Err(errs) => {
                                    let env = Envelope::err(errs);
                                    self.done = Some(env.clone());
                                    return BatchOut::Done { result: env };
                                }
                            }
                            continue;
                        }
                    } else {
                        let edge = &candidates[*edge_idx];
                        if !edge_errs.is_empty() {
                            let env = if let Some(fault) = &edge.fault_to {
                                if self.canon.is_state_disabled(fault) {
                                    let mut errs = edge_errs.clone();
                                    errs.push(ExertError::new(
                                        "E_STATE_DISABLED",
                                        Some(fault.clone()),
                                        format!("fault_to state '{fault}' is disabled"),
                                    ));
                                    Envelope::err(errs)
                                } else {
                                    Envelope::ok(json!({
                                        "from": state,
                                        "on": event,
                                        "edge": edge.id,
                                        "to": fault,
                                        "faulted": true,
                                        "waived": waived,
                                        "errors": edge_errs,
                                        "stage_ms": self.stage_ms,
                                        "stage_total_ms": total_stage_ms(&self.stage_ms),
                                    }))
                                }
                            } else {
                                Envelope::err(edge_errs.clone())
                            };
                            self.done = Some(env.clone());
                            return BatchOut::Done { result: env };
                        }
                        while *wave_idx < waves.len() && *node_idx >= waves[*wave_idx].len() {
                            *wave_idx += 1;
                            *node_idx = 0;
                        }
                        if *wave_idx >= waves.len() {
                            let env = Envelope::ok(json!({
                                "from": state,
                                "on": event,
                                "edge": edge.id,
                                "to": edge.to,
                                "dry_run": false,
                                "effects": effect_results,
                                "waived": waived,
                                "stage_ms": self.stage_ms,
                                "stage_total_ms": total_stage_ms(&self.stage_ms),
                            }));
                            self.done = Some(env.clone());
                            return BatchOut::Done { result: env };
                        }
                    }

                    let mut batch: Vec<CallReq> = Vec::new();
                    while *node_idx < waves[*wave_idx].len() && batch.len() < max_batch {
                        let id = waves[*wave_idx][*node_idx].clone();
                        *node_idx += 1;
                        if !*phase2 && self.memo.contains_key(&id) {
                            continue;
                        }
                        if !*phase2 && let Some(cached) = self.memo_err.get(&id) {
                            edge_errs.extend(cached.clone());
                            continue;
                        }
                        let node = &self.canon.execs[&id];
                        if node.status() == NodeStatus::DisabledPass {
                            push_unique(waived, &id);
                            continue;
                        }
                        if let Some(dep_errs) =
                            failed_dep(&self.canon, &self.memo_err, &id).cloned()
                        {
                            if !dep_errs.is_empty() {
                                edge_errs.extend(dep_errs);
                            } else if edge_errs.is_empty() {
                                edge_errs.push(ExertError::new(
                                    "E_DEP_FAILED",
                                    Some(id.clone()),
                                    format!("skipped '{id}' because an upstream dependency failed"),
                                ));
                            }
                            if !*phase2 {
                                self.memo_err.entry(id).or_default();
                            }
                            continue;
                        }
                        match build_call(node, &self.canon, &self.facts, &self.memo) {
                            Ok(call) => {
                                self.pending.insert(id);
                                batch.push(call);
                            }
                            Err(err) => {
                                if !*phase2 {
                                    self.memo_err.insert(id, alloc::vec![err.clone()]);
                                }
                                edge_errs.push(err);
                            }
                        }
                    }
                    if !batch.is_empty() {
                        return BatchOut::Calls { calls: batch };
                    }
                }
            }
        }
    }

    /// Advances the coroutine sequentially, yielding one host call ([`StepOut::Call`]) or finishing ([`StepOut::Done`]).
    pub fn next_action(&mut self) -> StepOut {
        match self.pull_calls(1) {
            BatchOut::Calls { mut calls } => StepOut::Call {
                call: calls.remove(0),
            },
            BatchOut::Done { result } => StepOut::Done { result },
        }
    }

    /// Advances the coroutine by an entire parallel-safe DAG wave ([`BatchOut::Calls`]) or finishes ([`BatchOut::Done`]).
    pub fn next_ready_batch(&mut self) -> BatchOut {
        self.pull_calls(usize::MAX)
    }

    /// Returns total executable nodes planned in `Check` mode (`None` for `Probe`/`Step`).
    pub fn check_total_nodes(&self) -> Option<usize> {
        match &self.mode {
            Mode::Check { waves, .. } => Some(waves.iter().map(Vec::len).sum()),
            _ => None,
        }
    }

    /// Returns all newly dependency-ready calls for continuous dispatch in `Check` mode.
    ///
    /// For `Probe`/`Step`, preserves wave and Phase-1/Phase-2 barriers by delegating to
    /// [`Self::next_ready_batch`] when no calls are pending.
    pub fn next_ready_calls(&mut self) -> BatchOut {
        if let Some(env) = &self.done {
            return BatchOut::Done {
                result: env.clone(),
            };
        }
        if !matches!(self.mode, Mode::Check { .. }) {
            return if self.pending.is_empty() {
                self.next_ready_batch()
            } else {
                BatchOut::Calls { calls: Vec::new() }
            };
        }
        let Mode::Check {
            targets,
            waves,
            wave_idx,
            node_idx,
            waived,
            errors,
        } = &mut self.mode
        else {
            unreachable!();
        };

        let mut blocked: BTreeSet<String> = BTreeSet::new();
        let mut batch: Vec<CallReq> = Vec::new();
        for wave in waves.iter() {
            for id in wave {
                if self.memo.contains_key(id)
                    || self.memo_err.contains_key(id)
                    || self.pending.contains(id)
                    || waived.contains(id)
                {
                    continue;
                }
                let node = &self.canon.execs[id];
                if node.status() == NodeStatus::DisabledPass {
                    push_unique(waived, id);
                    continue;
                }
                if failed_dep(&self.canon, &self.memo_err, id).is_some() {
                    self.memo_err.entry(id.clone()).or_default();
                    continue;
                }
                if extract_deps(node)
                    .into_iter()
                    .any(|d| self.pending.contains(&d) || blocked.contains(&d))
                {
                    blocked.insert(id.clone());
                    continue;
                }
                match build_call(node, &self.canon, &self.facts, &self.memo) {
                    Ok(call) => {
                        self.pending.insert(id.clone());
                        batch.push(call);
                    }
                    Err(err) => {
                        self.memo_err.insert(id.clone(), alloc::vec![err.clone()]);
                        errors.push(err);
                    }
                }
            }
        }

        if !batch.is_empty() || !self.pending.is_empty() || !blocked.is_empty() {
            return BatchOut::Calls { calls: batch };
        }
        *wave_idx = waves.len();
        *node_idx = 0;
        let env = build_check_envelope(targets, waves, waived, &self.memo, &self.stage_ms, errors);
        self.done = Some(env.clone());
        BatchOut::Done { result: env }
    }

    /// Feeds the host execution [`Envelope`] for pending call `id` back into the coroutine.
    pub fn resume(&mut self, id: &str, env: Envelope) -> Result<(), ExertError> {
        self.resume_timed(id, env, None)
    }

    /// Feeds the host execution [`Envelope`] and optional host-measured `elapsed_ms` back into the coroutine.
    pub fn resume_timed(
        &mut self,
        id: &str,
        env: Envelope,
        elapsed_ms: Option<u64>,
    ) -> Result<(), ExertError> {
        if self.pending.is_empty() {
            return Err(ExertError::new(
                "E_NO_PENDING_CALL",
                Some(id.to_string()),
                "resume called with no pending call",
            ));
        }
        if !self.pending.remove(id) {
            let expected = self.pending.iter().next().cloned().unwrap_or_default();
            return Err(ExertError::new(
                "E_RESUME_ID_MISMATCH",
                Some(id.to_string()),
                format!("expected resume for '{expected}', got '{id}'"),
            ));
        }

        if let Some(ms) = elapsed_ms {
            self.stage_ms.insert(id.to_string(), ms);
        }

        match env {
            Envelope::Data { data } => {
                self.memo.insert(id.to_string(), data.clone());
                if let Mode::Step {
                    phase2: true,
                    effect_results,
                    ..
                } = &mut self.mode
                {
                    effect_results.insert(id.to_string(), data);
                }
            }
            Envelope::Errors { errors } => match &mut self.mode {
                Mode::Check { errors: out, .. } => {
                    self.memo_err.insert(id.to_string(), errors.clone());
                    out.extend(errors);
                }
                Mode::Probe { edge_errs, .. } => {
                    self.memo_err.insert(id.to_string(), errors.clone());
                    edge_errs.extend(errors);
                }
                Mode::Step {
                    phase2, edge_errs, ..
                } => {
                    if !*phase2 {
                        self.memo_err.insert(id.to_string(), errors.clone());
                    }
                    edge_errs.extend(errors);
                }
            },
        }
        Ok(())
    }

    /// Returns the set of all active FSA states mentioned in explicit `state` records or `edge` endpoints.
    pub fn known_states(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for st in self.canon.states.keys() {
            out.insert(st.clone());
        }
        for e in self.canon.edges.iter().filter(|e| e.is_enabled()) {
            out.insert(e.from.clone());
            out.insert(e.to.clone());
            if let Some(f) = &e.fault_to {
                out.insert(f.clone());
            }
        }
        out
    }

    /// Returns a reference to the compiled [`Canon`] bound to this session.
    pub fn canon(&self) -> &Canon {
        &self.canon
    }
}
