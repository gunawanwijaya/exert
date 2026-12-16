//! Static topology validation and pausable Sans-I/O coroutine for `check`, `probe`, and `step`.

use crate::canon::{Canon, EdgeNode};
use crate::dag::{build_call, topo_order};
use crate::model::{Envelope, ExertError, StepOut};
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
    /// Number of active `fact` declarations.
    pub facts: usize,
    /// Number of active `tool` declarations.
    pub tools: usize,
    /// Number of active `gate` declarations.
    pub gates: usize,
    /// Number of active `edge` declarations.
    pub edges: usize,
}

impl Canon {
    /// Validates DAG acyclicity, `$id` references, and FSA edge gate/effect references with 0 execution.
    pub fn validate(&self) -> Result<ValidationReport, Vec<ExertError>> {
        let mut errors = Vec::new();
        let active_execs: Vec<String> = self
            .exec_order
            .iter()
            .filter(|id| self.execs.get(*id).is_some_and(|n| n.enabled))
            .cloned()
            .collect();

        if let Err(e) = topo_order(self, &active_execs) {
            errors.extend(e);
        }

        for edge in self.edges.iter().filter(|e| e.enabled) {
            for g in &edge.gates {
                match self.execs.get(g) {
                    Some(n) if n.is_gate && n.enabled => {}
                    Some(n) if !n.enabled => errors.push(ExertError::new(
                        "E_NODE_DISABLED",
                        Some(edge.id.clone()),
                        format!("edge '{}' references disabled gate '{g}'", edge.id),
                    )),
                    _ => errors.push(ExertError::new(
                        "E_UNKNOWN_GATE",
                        Some(edge.id.clone()),
                        format!("edge '{}' references unknown gate '{g}'", edge.id),
                    )),
                }
            }
            for eff in &edge.effects {
                match self.execs.get(eff) {
                    Some(n) if n.enabled => {}
                    Some(_) => errors.push(ExertError::new(
                        "E_NODE_DISABLED",
                        Some(edge.id.clone()),
                        format!("edge '{}' references disabled effect '{eff}'", edge.id),
                    )),
                    None => errors.push(ExertError::new(
                        "E_UNKNOWN_EFFECT",
                        Some(edge.id.clone()),
                        format!("edge '{}' references unknown effect '{eff}'", edge.id),
                    )),
                }
            }
        }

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

        let mut seen_env_keys: alloc::collections::BTreeMap<String, String> =
            alloc::collections::BTreeMap::new();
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
        for actor in self.actors.values().filter(|a| a.enabled) {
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

        Ok(ValidationReport {
            fingerprint: self.fingerprint.clone(),
            facts: self.facts.values().filter(|f| f.enabled).count(),
            tools: self
                .execs
                .values()
                .filter(|e| e.enabled && !e.is_gate)
                .count(),
            gates: self
                .execs
                .values()
                .filter(|e| e.enabled && e.is_gate)
                .count(),
            edges: self.edges.iter().filter(|e| e.enabled).count(),
        })
    }
}

#[derive(Debug, Clone)]
enum Mode {
    Check {
        targets: Vec<String>,
        queue: Vec<String>,
        cursor: usize,
        errors: Vec<ExertError>,
    },
    Probe {
        state: String,
        candidates: Vec<EdgeNode>,
        edge_idx: usize,
        queue: Vec<String>,
        cursor: usize,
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
        queue: Vec<String>,
        cursor: usize,
        effect_results: BTreeMap<String, Value>,
        edge_errs: Vec<ExertError>,
        all_errs: Vec<ExertError>,
    },
}

/// Pausable Sans-I/O execution session with per-step DP memoization.
#[derive(Debug, Clone)]
pub struct Session {
    canon: Canon,
    facts: BTreeMap<String, Value>,
    memo: BTreeMap<String, Value>,
    memo_err: BTreeMap<String, Vec<ExertError>>,
    pending_id: Option<String>,
    mode: Mode,
    done: Option<Envelope>,
}

fn global_gates(canon: &Canon) -> Vec<String> {
    canon
        .exec_order
        .iter()
        .filter(|id| {
            canon
                .execs
                .get(*id)
                .is_some_and(|n| canon.is_global_gate(n))
        })
        .cloned()
        .collect()
}

fn sorted_edges(canon: &Canon, state: &str, event: Option<&str>) -> Vec<EdgeNode> {
    let mut matched: Vec<EdgeNode> = canon
        .edges
        .iter()
        .filter(|e| e.enabled && e.from == state && event.is_none_or(|ev| e.on == ev))
        .cloned()
        .collect();
    matched.sort_by_key(|a| core::cmp::Reverse(a.priority));
    matched
}

fn edge_phase1_plan(canon: &Canon, edge: &EdgeNode) -> Result<Vec<String>, Vec<ExertError>> {
    let mut targets = global_gates(canon);
    for g in &edge.gates {
        if !targets.contains(g) {
            targets.push(g.clone());
        }
    }
    topo_order(canon, &targets)
}

impl Session {
    /// Starts a stateless CI/DAG evaluation over explicit `targets` (or all active global gates if empty).
    pub fn check(canon: Canon, targets: Vec<String>, facts: BTreeMap<String, Value>) -> Self {
        let resolved_targets = if targets.is_empty() {
            global_gates(&canon)
        } else {
            targets
        };
        let (queue, done) = match topo_order(&canon, &resolved_targets) {
            Ok(q) => (q, None),
            Err(errs) => (Vec::new(), Some(Envelope::err(errs))),
        };
        Self {
            canon,
            facts,
            memo: BTreeMap::new(),
            memo_err: BTreeMap::new(),
            pending_id: None,
            mode: Mode::Check {
                targets: resolved_targets,
                queue,
                cursor: 0,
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
            pending_id: None,
            mode: Mode::Probe {
                state,
                candidates,
                edge_idx: 0,
                queue: Vec::new(),
                cursor: 0,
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
        let done = if candidates.is_empty() {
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
            pending_id: None,
            mode: Mode::Step {
                state,
                event,
                dry_run,
                candidates,
                edge_idx: 0,
                phase2: false,
                queue: Vec::new(),
                cursor: 0,
                effect_results: BTreeMap::new(),
                edge_errs: Vec::new(),
                all_errs: Vec::new(),
            },
            done,
        }
    }

    /// Advances the coroutine until it either needs a host call ([`StepOut::Call`]) or finishes ([`StepOut::Done`]).
    pub fn next_action(&mut self) -> StepOut {
        if let Some(env) = &self.done {
            return StepOut::Done {
                result: env.clone(),
            };
        }
        if let Some(pending) = &self.pending_id {
            return StepOut::Done {
                result: Envelope::err(alloc::vec![ExertError::new(
                    "E_AWAITING_RESUME",
                    Some(pending.clone()),
                    format!("must call resume('{pending}', envelope) before next_action()"),
                )]),
            };
        }

        loop {
            match &mut self.mode {
                Mode::Check {
                    targets,
                    queue,
                    cursor,
                    errors,
                } => {
                    if *cursor >= queue.len() {
                        let env = if errors.is_empty() {
                            let mut out = serde_json::Map::new();
                            for t in targets.iter() {
                                if let Some(v) = self.memo.get(t) {
                                    out.insert(t.clone(), v.clone());
                                }
                            }
                            Envelope::ok(json!({ "passed": targets, "results": out }))
                        } else {
                            Envelope::err(errors.clone())
                        };
                        self.done = Some(env.clone());
                        return StepOut::Done { result: env };
                    }
                    let id = queue[*cursor].clone();
                    *cursor += 1;
                    if self.memo.contains_key(&id) {
                        continue;
                    }
                    if let Some(cached_errs) = self.memo_err.get(&id) {
                        errors.extend(cached_errs.clone());
                        continue;
                    }
                    let node = &self.canon.execs[&id];
                    match build_call(node, &self.canon, &self.facts, &self.memo) {
                        Ok(call) => {
                            self.pending_id = Some(id);
                            return StepOut::Call { call };
                        }
                        Err(err) => {
                            self.memo_err.insert(id, alloc::vec![err.clone()]);
                            errors.push(err);
                        }
                    }
                }

                Mode::Probe {
                    state,
                    candidates,
                    edge_idx,
                    queue,
                    cursor,
                    passable,
                    blocked,
                    edge_errs,
                } => {
                    if *edge_idx >= candidates.len() {
                        let env = Envelope::ok(json!({
                            "state": state,
                            "passable": passable,
                            "blocked": blocked,
                        }));
                        self.done = Some(env.clone());
                        return StepOut::Done { result: env };
                    }
                    if *cursor == 0 && queue.is_empty() && edge_errs.is_empty() {
                        match edge_phase1_plan(&self.canon, &candidates[*edge_idx]) {
                            Ok(q) => *queue = q,
                            Err(errs) => {
                                blocked.insert(candidates[*edge_idx].id.clone(), errs);
                                *edge_idx += 1;
                                continue;
                            }
                        }
                    }
                    if !edge_errs.is_empty() {
                        blocked
                            .insert(candidates[*edge_idx].id.clone(), core::mem::take(edge_errs));
                        queue.clear();
                        *cursor = 0;
                        *edge_idx += 1;
                        continue;
                    }
                    if *cursor >= queue.len() {
                        let e = &candidates[*edge_idx];
                        passable.push(json!({
                            "edge": e.id,
                            "on": e.on,
                            "to": e.to,
                            "priority": e.priority,
                        }));
                        queue.clear();
                        *cursor = 0;
                        *edge_idx += 1;
                        continue;
                    }
                    let id = queue[*cursor].clone();
                    *cursor += 1;
                    if self.memo.contains_key(&id) {
                        continue;
                    }
                    if let Some(cached) = self.memo_err.get(&id) {
                        edge_errs.extend(cached.clone());
                        continue;
                    }
                    let node = &self.canon.execs[&id];
                    match build_call(node, &self.canon, &self.facts, &self.memo) {
                        Ok(call) => {
                            self.pending_id = Some(id);
                            return StepOut::Call { call };
                        }
                        Err(err) => {
                            self.memo_err.insert(id, alloc::vec![err.clone()]);
                            edge_errs.push(err);
                        }
                    }
                }

                Mode::Step {
                    state,
                    event,
                    dry_run,
                    candidates,
                    edge_idx,
                    phase2,
                    queue,
                    cursor,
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
                            return StepOut::Done { result: env };
                        }
                        if *cursor == 0 && queue.is_empty() && edge_errs.is_empty() {
                            match edge_phase1_plan(&self.canon, &candidates[*edge_idx]) {
                                Ok(q) => *queue = q,
                                Err(errs) => {
                                    all_errs.extend(errs);
                                    *edge_idx += 1;
                                    continue;
                                }
                            }
                        }
                        if !edge_errs.is_empty() {
                            all_errs.append(edge_errs);
                            queue.clear();
                            *cursor = 0;
                            *edge_idx += 1;
                            continue;
                        }
                        if *cursor >= queue.len() {
                            let edge = &candidates[*edge_idx];
                            if *dry_run || edge.effects.is_empty() {
                                let env = Envelope::ok(json!({
                                    "from": state,
                                    "on": event,
                                    "edge": edge.id,
                                    "to": edge.to,
                                    "dry_run": *dry_run,
                                    "effects": effect_results,
                                }));
                                self.done = Some(env.clone());
                                return StepOut::Done { result: env };
                            }
                            *phase2 = true;
                            *cursor = 0;
                            *queue = match topo_order(&self.canon, &edge.effects) {
                                Ok(q) => q,
                                Err(errs) => {
                                    let env = Envelope::err(errs);
                                    self.done = Some(env.clone());
                                    return StepOut::Done { result: env };
                                }
                            };
                            continue;
                        }
                    } else {
                        let edge = &candidates[*edge_idx];
                        if !edge_errs.is_empty() {
                            let env = if let Some(fault) = &edge.fault_to {
                                Envelope::ok(json!({
                                    "from": state,
                                    "on": event,
                                    "edge": edge.id,
                                    "to": fault,
                                    "faulted": true,
                                    "errors": edge_errs,
                                }))
                            } else {
                                Envelope::err(edge_errs.clone())
                            };
                            self.done = Some(env.clone());
                            return StepOut::Done { result: env };
                        }
                        if *cursor >= queue.len() {
                            let env = Envelope::ok(json!({
                                "from": state,
                                "on": event,
                                "edge": edge.id,
                                "to": edge.to,
                                "dry_run": false,
                                "effects": effect_results,
                            }));
                            self.done = Some(env.clone());
                            return StepOut::Done { result: env };
                        }
                    }

                    let id = queue[*cursor].clone();
                    *cursor += 1;
                    if !*phase2 && self.memo.contains_key(&id) {
                        continue;
                    }
                    if !*phase2 && let Some(cached) = self.memo_err.get(&id) {
                        edge_errs.extend(cached.clone());
                        continue;
                    }
                    let node = &self.canon.execs[&id];
                    match build_call(node, &self.canon, &self.facts, &self.memo) {
                        Ok(call) => {
                            self.pending_id = Some(id);
                            return StepOut::Call { call };
                        }
                        Err(err) => {
                            if !*phase2 {
                                self.memo_err.insert(id, alloc::vec![err.clone()]);
                            }
                            edge_errs.push(err);
                        }
                    }
                }
            }
        }
    }

    /// Feeds the host execution [`Envelope`] for the pending call `id` back into the coroutine.
    pub fn resume(&mut self, id: &str, env: Envelope) -> Result<(), ExertError> {
        let Some(expected) = self.pending_id.take() else {
            return Err(ExertError::new(
                "E_NO_PENDING_CALL",
                Some(id.to_string()),
                "resume called with no pending call",
            ));
        };
        if expected != id {
            self.pending_id = Some(expected.clone());
            return Err(ExertError::new(
                "E_RESUME_ID_MISMATCH",
                Some(id.to_string()),
                format!("expected resume for '{expected}', got '{id}'"),
            ));
        }

        match env {
            Envelope::Data { data } => {
                self.memo.insert(expected.clone(), data.clone());
                if let Mode::Step {
                    phase2: true,
                    effect_results,
                    ..
                } = &mut self.mode
                {
                    effect_results.insert(expected, data);
                }
            }
            Envelope::Errors { errors } => match &mut self.mode {
                Mode::Check { errors: out, .. } => {
                    self.memo_err.insert(expected, errors.clone());
                    out.extend(errors);
                }
                Mode::Probe { edge_errs, .. } => {
                    self.memo_err.insert(expected, errors.clone());
                    edge_errs.extend(errors);
                }
                Mode::Step {
                    phase2, edge_errs, ..
                } => {
                    if !*phase2 {
                        self.memo_err.insert(expected, errors.clone());
                    }
                    edge_errs.extend(errors);
                }
            },
        }
        Ok(())
    }

    /// Returns the set of all active FSA states mentioned in `from` / `to` / `fault_to`.
    pub fn known_states(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for e in self.canon.edges.iter().filter(|e| e.enabled) {
            out.insert(e.from.clone());
            out.insert(e.to.clone());
            if let Some(f) = &e.fault_to {
                out.insert(f.clone());
            }
        }
        out
    }
}
