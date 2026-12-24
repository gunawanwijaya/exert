// @ts-check
import { DEFAULT_FACTS, OVERLAY_CATALOG } from "./engine.js";

export const STORAGE_KEY = "exert_crm_state_v1";

const VALID_STATES = new Set([
  "draft",
  "legal_review",
  "deal_desk",
  "closed_won",
  "provisioned",
  "rollback_hold",
]);
const VALID_ROLES = new Set(["ae", "vp_sales", "ai_sdr"]);
const VALID_TIERS = new Set(["A", "B", "C"]);
const VALID_REGIONS = new Set(["US", "EU"]);
const VALID_OVERLAYS = new Set(OVERLAY_CATALOG.map((o) => o.id));

/**
 * @typedef {{
 *   id: string,
 *   title: string,
 *   summary: string,
 *   state: string,
 *   facts: typeof DEFAULT_FACTS,
 *   overlays: string[],
 *   tryHint: string,
 * }} BusinessScenario
 */

/** @type {BusinessScenario[]} */
export const BUSINESS_SCENARIOS = [
  {
    id: "enterprise_discount",
    title: "Enterprise $75k @ 35% off",
    summary: "AI SDR tries to close a steep-discount enterprise quote fast.",
    state: "draft",
    facts: {
      ...DEFAULT_FACTS,
      actor_role: "ai_sdr",
      arr_usd: 75000,
      discount_pct: 35,
      credit_tier: "A",
      region: "US",
      dpa_signed: false,
      security_ok: true,
      sim_outage: false,
    },
    overlays: [],
    tryHint: "Try fast_track_close (blocked), or click Run AI SDR Turn to escalate safely.",
  },
  {
    id: "eu_gdpr_dpa",
    title: "EU Customer Missing DPA",
    summary: "Deal sits in legal_review under + EU GDPR without a signed DPA.",
    state: "legal_review",
    facts: {
      ...DEFAULT_FACTS,
      actor_role: "ae",
      arr_usd: 48000,
      discount_pct: 15,
      credit_tier: "A",
      region: "EU",
      dpa_signed: false,
      security_ok: true,
      sim_outage: false,
    },
    overlays: ["eu-gdpr"],
    tryHint: "Notice approve_legal is blocked. Check DPA Signed, or change the rule overlay.",
  },
  {
    id: "provisioning_outage",
    title: "Provisioning 503 Crash",
    summary: "Booked deal hits a Phase-2 tenant outage and routes to rollback_hold.",
    state: "closed_won",
    facts: {
      ...DEFAULT_FACTS,
      actor_role: "ae",
      arr_usd: 48000,
      discount_pct: 15,
      credit_tier: "A",
      region: "US",
      dpa_signed: true,
      security_ok: true,
      sim_outage: true,
    },
    overlays: [],
    tryHint: "Click Execute on provision to trigger fault_to -> rollback_hold.",
  },
];

/** Safely hydrate persisted CRM state from localStorage. */
export function loadPersistedState() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return null;

    const f = parsed.facts && typeof parsed.facts === "object" ? parsed.facts : {};
    const arrNum = Number(f.arr_usd);
    const discNum = Number(f.discount_pct);

    const facts = {
      arr_usd: Number.isFinite(arrNum)
        ? Math.min(120000, Math.max(10000, arrNum))
        : DEFAULT_FACTS.arr_usd,
      discount_pct: Number.isFinite(discNum)
        ? Math.min(45, Math.max(0, discNum))
        : DEFAULT_FACTS.discount_pct,
      dpa_signed: typeof f.dpa_signed === "boolean" ? f.dpa_signed : DEFAULT_FACTS.dpa_signed,
      credit_tier: VALID_TIERS.has(String(f.credit_tier))
        ? String(f.credit_tier)
        : DEFAULT_FACTS.credit_tier,
      security_ok: typeof f.security_ok === "boolean" ? f.security_ok : DEFAULT_FACTS.security_ok,
      region: VALID_REGIONS.has(String(f.region)) ? String(f.region) : DEFAULT_FACTS.region,
      actor_role: VALID_ROLES.has(String(f.actor_role))
        ? String(f.actor_role)
        : DEFAULT_FACTS.actor_role,
      sim_outage: typeof f.sim_outage === "boolean" ? f.sim_outage : DEFAULT_FACTS.sim_outage,
    };

    const currentState = VALID_STATES.has(String(parsed.currentState))
      ? String(parsed.currentState)
      : "draft";
    /** @type {unknown[]} */
    const rawOverlays = Array.isArray(parsed.activeOverlays) ? parsed.activeOverlays : [];
    const activeOverlays = rawOverlays.map(String).filter((id) => VALID_OVERLAYS.has(id));
    /** @type {Array<{ id: string, op: string, summary: string, ok: boolean }>} */
    const ledger = [];
    if (Array.isArray(parsed.ledger)) {
      for (const item of parsed.ledger.slice(-40)) {
        if (!item || typeof item !== "object") continue;
        ledger.push({
          id: String(item.id ?? ""),
          op: String(item.op ?? ""),
          summary: String(item.summary ?? ""),
          ok: Boolean(item.ok),
        });
      }
    }

    return {
      currentState,
      facts,
      activeOverlays,
      prevSha: typeof parsed.prevSha === "string" ? parsed.prevSha : "",
      scenarioId: typeof parsed.scenarioId === "string" ? parsed.scenarioId : "",
      coachOpen: Boolean(parsed.coachOpen),
      graphLayer:
        parsed.graphLayer === "all" ? /** @type {"all"} */ ("all") : /** @type {"fsa"} */ ("fsa"),
      graphDir: parsed.graphDir === "LR" ? /** @type {"LR"} */ ("LR") : /** @type {"TB"} */ ("TB"),
      inspectorTab:
        parsed.inspectorTab === "canon" || parsed.inspectorTab === "ledger"
          ? /** @type {"canon" | "ledger"} */ (parsed.inspectorTab)
          : /** @type {"trace"} */ ("trace"),
      theme: parsed.theme === "light" ? "light" : "dark",
      ledger,
    };
  } catch {
    return null;
  }
}

/** @param {Record<string, unknown>} payload */
export function savePersistedState(payload) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // ignore storage errors
  }
}

export function clearPersistedState() {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // ignore storage errors
  }
}

/** @type {Record<string, { title: string, does: string, wiring: string, ruleIds: string[], limits: string, allows: string }>} */
const CONTROL_SPECS = {
  "fact:actor_role": {
    title: "Persona ($actor_role)",
    does: "Sets who is attempting the transition (AE, VP Sales, or AI SDR).",
    wiring:
      "facts.actor_role -> OP_PROBE/OP_STEP -> g_actor_sales, g_actor_close -> op: check_role",
    ruleIds: ["actor_role", "g_actor_close", "g_actor_sales"],
    limits: "ai_sdr is blocked from fast_track_close, close_won, and reopen (E_ROLE_DENIED).",
    allows: "ae and vp_sales can close; ai_sdr can submit_legal.",
  },
  "fact:credit_tier": {
    title: "Credit Tier ($credit_tier)",
    does: "Selects customer credit rating evaluated on quote submission and close.",
    wiring: "facts.credit_tier -> OP_PROBE/OP_STEP -> g_credit_ok -> op: check_credit",
    ruleIds: ["credit_tier", "g_credit_ok"],
    limits: "Tier C blocks ARR > $25,000 (E_CREDIT_LIMIT).",
    allows: "Tier A/B for any ARR; Tier C when ARR <= $25,000.",
  },
  "fact:region": {
    title: "Region ($region)",
    does: "Sets customer data residency passed to DPA compliance and tenant provisioning.",
    wiring: "facts.region -> OP_PROBE/OP_STEP -> g_dpa_policy, t_provision_tenant",
    ruleIds: ["region", "g_dpa_policy"],
    limits: "Under + EU GDPR, missing DPA blocks approval/close/provision (E_DPA_REQUIRED).",
    allows: "US or EU; EU requires DPA Signed when + EU GDPR overlay is active.",
  },
  "fact:arr_usd": {
    title: "ARR USD ($arr_usd)",
    does: "Controls annual recurring revenue checked by credit and fast-track caps.",
    wiring: "facts.arr_usd -> OP_PROBE/OP_STEP -> g_fast_track_cap, g_credit_ok, t_book_revenue",
    ruleIds: ["arr_usd", "g_fast_track_cap", "g_credit_ok"],
    limits: "Blocks fast_track_close above $50,000; blocks Tier C above $25,000.",
    allows: "<= $50,000 fast-track (with <= 15% discount); any amount via legal_review.",
  },
  "fact:discount_pct": {
    title: "Discount % ($discount_pct)",
    does: "Controls requested quote discount checked against fast-track and margin floors.",
    wiring:
      "facts.discount_pct -> OP_PROBE/OP_STEP -> g_fast_track_cap, g_margin_floor -> op: check_discount",
    ruleIds: ["discount_pct", "g_margin_floor", "g_fast_track_cap"],
    limits: "Blocks >15% on fast_track_close; blocks >20% on close_won (E_MARGIN_FLOOR).",
    allows: "<=15% fast-track, <=20% standard close, or >20% when + Exec Waiver is active.",
  },
  "fact:dpa_signed": {
    title: "DPA Signed ($dpa_signed)",
    does: "Tracks whether the Data Processing Addendum is countersigned.",
    wiring: "facts.dpa_signed -> OP_PROBE/OP_STEP -> g_dpa_policy -> op: check_dpa",
    ruleIds: ["dpa_signed", "g_dpa_policy"],
    limits: "False blocks approve_legal, close_won, and provision when + EU GDPR is active.",
    allows: "Optional in base policy; required (true) under + EU GDPR.",
  },
  "fact:security_ok": {
    title: "Security OK ($security_ok)",
    does: "Tracks security questionnaire sign-off required before closing or provisioning.",
    wiring: "facts.security_ok -> OP_PROBE/OP_STEP -> g_security_pass -> op: check_bool",
    ruleIds: ["security_ok", "g_security_pass"],
    limits: "False blocks fast_track_close, approve_legal, close_won, and provision.",
    allows: "True unlocks all compliance-gated transitions.",
  },
  "fact:sim_outage": {
    title: "Simulate Outage ($sim_outage)",
    does: "Injects an HTTP 503 failure inside Phase-2 tenant provisioning.",
    wiring:
      "facts.sim_outage -> OP_STEP (Phase-2) -> t_provision_tenant -> fault_to: rollback_hold",
    ruleIds: ["sim_outage", "t_provision_tenant", "e_provision"],
    limits: "When true, Phase-2 faults with E_PROVISION_OUTAGE and diverts to rollback_hold.",
    allows: "When false, provision succeeds and transitions closed_won -> provisioned.",
  },
  "overlay:eu-gdpr": {
    title: "+ EU GDPR Overlay",
    does: "Tightens g_dpa_policy globally to require a signed DPA and defaults region to EU.",
    wiring: "OP_LOAD(base + eu-gdpr) -> override: true on fact:region & gate:g_dpa_policy",
    ruleIds: ["g_dpa_policy", "region"],
    limits: "Blocks any deal with dpa_signed=false across approve_legal, close_won, provision.",
    allows: "Deals with dpa_signed=true pass; changes the active Canon SHA globally.",
  },
  "overlay:exec-waiver": {
    title: "+ Exec Waiver Overlay",
    does: "Disables g_margin_floor with on_disabled='pass' so >20% discounts are audited as waived.",
    wiring: "OP_LOAD(base + exec-waiver) -> enabled: false, on_disabled: 'pass' -> data.waived",
    ruleIds: ["g_margin_floor"],
    limits: "Does not bypass g_fast_track_cap, g_actor_close, or g_dpa_policy.",
    allows: "Allows close_won at >20% discount while recording g_margin_floor in data.waived.",
  },
  "overlay:quarter-freeze": {
    title: "+ Quarter Freeze Overlay",
    does: "Circuit-breaks state closed_won (enabled: false) without editing any edge definitions.",
    wiring: "OP_LOAD(base + quarter-freeze) -> state:closed_won enabled:false -> E_STATE_DISABLED",
    ruleIds: ["closed_won"],
    limits: "Blocks all transitions into or out of closed_won with E_STATE_DISABLED.",
    allows: "Deals can still progress draft -> legal_review -> deal_desk.",
  },
  "overlay:bad-kind-override": {
    title: "+ Bad Kind Clash Overlay",
    does: "Intentionally overrides gate g_margin_floor with kind='fact' to prove fail-closed loading.",
    wiring: "OP_LOAD -> Canon::parse_sources -> E_OVERLAY_KIND (rejects before any step runs)",
    ruleIds: ["g_margin_floor"],
    limits: "Halts OP_LOAD with E_OVERLAY_KIND; all actions stay locked until disabled.",
    allows: "Same-kind overrides only (gate -> gate, fact -> fact, state -> state).",
  },
  "feat:ai_sdr": {
    title: "AI SDR Guardrail Turn",
    does: "Runs a 4-step automated agent sequence using the same pure exert.wasm ABI.",
    wiring: "OP_STEP(fast_track_close) -> OP_PROBE(draft) -> OP_STEP(dry_run) -> OP_STEP(commit)",
    ruleIds: ["e_fast_track", "e_submit_legal", "g_actor_close"],
    limits: "Agent cannot bypass g_actor_close or g_fast_track_cap on $75k / 35% off.",
    allows: "Reads ExertError.hint, probes legal moves, dry-runs, and commits submit_legal.",
  },
  "feat:op_check": {
    title: "Tag-Bitset Audit (OP_CHECK)",
    does: "Runs a standalone DAG check filtered by record tags without moving FSA state.",
    wiring: "OP_CHECK({ filters: ['tier=...'] }) -> SmallBitSet tag mask -> OP_RESUME loop",
    ruleIds: ["g_security_pass", "g_dpa_policy", "g_margin_floor"],
    limits: "Fails fast on any matching enabled gate that returns an error envelope.",
    allows: "Filters by scalar mutex tags (tier=compliance, tier=finance) or @kind=gate.",
  },
  "feat:sha": {
    title: "Canon SHA Fingerprint",
    does: "Cryptographic hash of the exact active .jsonl rule set returned by OP_LOAD.",
    wiring: "OP_LOAD -> Canon.fingerprint (deterministic across base + active overlays)",
    ruleIds: ["meta"],
    limits: "Any overlay edit alters the SHA and governs ALL deals on this instance.",
    allows: "Verifies exact policy provenance between base.jsonl and modified rule sets.",
  },
};

/**
 * Resolve a 4-row technical specification with live file:line coordinates from recordMap.
 * @param {string} specId
 * @param {{
 *   recordMap: Map<string, { id: string, kind: string, file: string, fileLine: number, composedLine: number, desc: string, enabled: boolean, onDisabled: string, overridden: boolean, history: Array<{ file: string, fileLine: number, composedLine: number, kind: string }> }>,
 *   meta: { edges: Array<Record<string, any>>, states: Map<string, Record<string, any>>, gates: Map<string, Record<string, any>>, tools: Map<string, Record<string, any>> },
 * }} ctx
 */
export function resolveTechSpec(specId, ctx) {
  /** @param {string[]} ids */
  const locateRules = (ids) => {
    /** @type {Array<{ id: string, coord: string, composedLine: number, overrideNote: string }>} */
    const out = [];
    for (const id of ids) {
      const rec = ctx.recordMap.get(id);
      if (!rec) continue;
      const prev = rec.history.length > 1 ? rec.history[rec.history.length - 2] : null;
      out.push({
        id: rec.id,
        coord: `${rec.file}:${rec.fileLine}`,
        composedLine: rec.composedLine,
        overrideNote: prev ? `overrides ${prev.file}:${prev.fileLine}` : "",
      });
    }
    return out;
  };

  if (specId in CONTROL_SPECS) {
    const base = CONTROL_SPECS[specId];
    return {
      title: base.title,
      does: base.does,
      wiring: base.wiring,
      rules: locateRules(base.ruleIds),
      limits: base.limits,
      allows: base.allows,
    };
  }

  if (specId.startsWith("edge:")) {
    const edgeId = specId.slice(5);
    const edge = ctx.meta.edges.find((e) => String(e.id) === edgeId);
    const gates = Array.isArray(edge?.gates) ? edge.gates.map(String) : [];
    const effects = Array.isArray(edge?.effects) ? edge.effects.map(String) : [];
    const faultTo = typeof edge?.fault_to === "string" ? edge.fault_to : "";
    return {
      title: `Transition ${String(edge?.on ?? edgeId)}`,
      does: String(
        edge?.desc ?? `Moves deal from ${String(edge?.from ?? "")} to ${String(edge?.to ?? "")}.`,
      ),
      wiring: `OP_PROBE / OP_STEP(${String(edge?.from ?? "")}, ${String(edge?.on ?? "")}) -> gates[${gates.join(", ") || "none"}] -> effects[${effects.join(", ") || "none"}]`,
      rules: locateRules([edgeId, ...gates.slice(0, 2)]),
      limits: faultTo
        ? `Requires all enabled Phase-1 gates; Phase-2 faults divert to ${faultTo}.`
        : "Blocks if any required Phase-1 gate fails or target state is disabled.",
      allows: `Transitions to '${String(edge?.to ?? "")}' once Phase-1 passes (Dry-Run skips Phase-2 effects).`,
    };
  }

  if (specId.startsWith("node:")) {
    const [, kind, id] = specId.split(":");
    const rec = ctx.recordMap.get(id);
    if (kind === "state") {
      const incoming = ctx.meta.edges
        .filter((e) => e.to === id || e.fault_to === id)
        .map((e) => String(e.on));
      const outgoing = ctx.meta.edges.filter((e) => e.from === id).map((e) => String(e.on));
      const disabled = rec && !rec.enabled;
      return {
        title: `State: ${id}`,
        does: rec?.desc || `Workflow state '${id}' in the Deal-Desk FSA.`,
        wiring: `state:${id} -> OP_PROBE({ state: "${id}" }) / OP_STEP`,
        rules: locateRules([id]),
        limits: disabled
          ? "State disabled (enabled=false) -> blocks transitions with E_STATE_DISABLED."
          : outgoing.length === 0
            ? "Terminal state (no outgoing edges)."
            : "Active state; entering still requires all Phase-1 gates on the incoming edge.",
        allows: disabled
          ? "Disable + Quarter Freeze overlay to re-enable."
          : `In: ${incoming.join(", ") || "initial"} · Out: ${outgoing.join(", ") || "none"}`,
      };
    }
    if (kind === "gate") {
      const gRec = ctx.meta.gates.get(id);
      const waived = rec && !rec.enabled && rec.onDisabled === "pass";
      return {
        title: `Gate: ${id}`,
        does: rec?.desc || `Phase-1 policy gate '${id}'.`,
        wiring: `gate:${id} -> op: ${String(gRec?.op ?? "op")}(${Array.isArray(gRec?.args) ? gRec.args.join(", ") : ""})`,
        rules: locateRules([id]),
        limits: waived
          ? "Currently waived (enabled=false, on_disabled='pass')."
          : "Blocks edge if host op returns { errors: [...] }.",
        allows: waived
          ? "Recorded in data.waived on every passing step."
          : "Passes when host op returns { data: {...} }.",
      };
    }
    if (kind === "edge") return resolveTechSpec(`edge:${id}`, ctx);
  }

  return {
    title: specId,
    does: "Inspects an exert.wasm rule or runtime control.",
    wiring: "OP_LOAD -> OP_VALIDATE -> OP_PROBE / OP_STEP",
    rules: locateRules(["meta"]),
    limits: "Enforced deterministically inside pure exert.wasm.",
    allows: "All rules live in plain-text ./rules/*.jsonl.",
  };
}

/**
 * Derive a short, conversational Business CRM Coach verdict from live engine state.
 * @param {{
 *   currentState: string,
 *   facts: typeof DEFAULT_FACTS,
 *   activeOverlays: string[],
 *   fingerprint: string,
 *   baselineSha: string,
 *   prevSha: string,
 *   loadError: Record<string, any> | null,
 *   probeEdges: Array<{ id: string, on: string, to: string, passable: boolean, waived: string[], errors: Array<Record<string, any>> }>,
 * }} st
 */
export function deriveCoachSummary(st) {
  const shaChanged = Boolean(st.baselineSha && st.fingerprint && st.fingerprint !== st.baselineSha);
  const blockedEdges = st.probeEdges.filter((e) => !e.passable);
  const passableEdges = st.probeEdges.filter((e) => e.passable);
  /** @type {Array<{ label: string, action: string, kind: "deal" | "rule" }>} */
  const quickActions = [];

  if (st.loadError) {
    return {
      tone: "err",
      headline: "Rule change rejected fail-closed",
      body: `OP_LOAD refused this overlay (${String(st.loadError.code ?? "E_LOAD")}). No deal can advance while the rule set is invalid.`,
      forkDeal: "Nothing is wrong with the deal itself.",
      forkRule: "Remove '+ Bad Kind Clash' so the canon returns to a valid SHA.",
      shaChanged: false,
      quickActions: [{ label: "Remove Bad Overlay", action: "remove_bad_kind", kind: "rule" }],
    };
  }

  if (st.currentState === "rollback_hold") {
    return {
      tone: "warn",
      headline: "Provisioning crashed -> safely parked in rollback_hold",
      body: "Phase-2 tenant provisioning returned 503, so exert diverted closed_won via fault_to instead of leaving a half-provisioned customer.",
      forkDeal: "Clear 'Simulate Outage' and execute reopen to return cleanly to draft.",
      forkRule: "Rollback routing is enforced by e_provision's fault_to rule.",
      shaChanged,
      quickActions: [{ label: "Clear Outage & Reopen", action: "recover_rollback", kind: "deal" }],
    };
  }

  if (st.currentState === "provisioned") {
    return {
      tone: "ok",
      headline: "Deal booked and tenant provisioned",
      body: "Every Phase-1 policy gate and Phase-2 side effect succeeded cleanly.",
      forkDeal: "Pick another scenario above or click Reset All to test another policy path.",
      forkRule: shaChanged
        ? "This deal closed under a modified Canon SHA (see SHA notice below)."
        : "Closed under unmodified base.jsonl policy.",
      shaChanged,
      quickActions: [],
    };
  }

  if (blockedEdges.length > 0) {
    const firstBlocked = blockedEdges[0];
    const firstErr = firstBlocked.errors[0];
    const code = String(firstErr?.code ?? "E_BLOCKED");
    const reason = String(firstErr?.msg?.[0] ?? "A policy gate rejected this request.");

    if (code === "E_DPA_REQUIRED") {
      quickActions.push({ label: "Fix Deal: Sign DPA", action: "fix_sign_dpa", kind: "deal" });
      quickActions.push({
        label: "Change Rule: Drop EU GDPR",
        action: "toggle_eu_gdpr",
        kind: "rule",
      });
    } else if (code === "E_MARGIN_FLOOR") {
      quickActions.push({
        label: "Fix Deal: Set 20% Discount",
        action: "fix_discount_20",
        kind: "deal",
      });
      quickActions.push({
        label: "Change Rule: + Exec Waiver",
        action: "toggle_exec_waiver",
        kind: "rule",
      });
    } else if (code === "E_ROLE_DENIED" || code === "E_FAST_TRACK_EXCEEDED") {
      quickActions.push({
        label: "Try Legal Path (submit_legal)",
        action: "run_submit_legal",
        kind: "deal",
      });
      quickActions.push({
        label: "Fix Deal: AE + $48k / 15%",
        action: "fix_fast_track",
        kind: "deal",
      });
    } else if (code === "E_STATE_DISABLED") {
      quickActions.push({
        label: "Change Rule: Lift Freeze",
        action: "toggle_quarter_freeze",
        kind: "rule",
      });
    }

    return {
      tone: "warn",
      headline: `Oops — '${firstBlocked.on}' did not pass the gates`,
      body: `${code}: ${reason}`,
      forkDeal:
        passableEdges.length > 0
          ? `Option A (Keep rules): fix the quote facts or take passable path '${passableEdges[0].on}'.`
          : "Option A (Keep rules): adjust the deal facts until the gate turns green.",
      forkRule:
        "Option B (Change rules): toggle a policy overlay — its new Canon SHA will govern ALL deals, not just this one.",
      shaChanged,
      quickActions,
    };
  }

  const waivedEdge = passableEdges.find((e) => e.waived.length > 0);
  if (waivedEdge) {
    return {
      tone: "warn",
      headline: `'${waivedEdge.on}' is unlocked via an audited waiver`,
      body: `Rule g_margin_floor is disabled with on_disabled='pass', so exert records waived=[${waivedEdge.waived.join(", ")}] on commit.`,
      forkDeal: `Click Execute on '${waivedEdge.on}' to advance to '${waivedEdge.to}'.`,
      forkRule: "Every deal evaluated under this Canon SHA now inherits this waiver.",
      shaChanged,
      quickActions: [],
    };
  }

  return {
    tone: "ok",
    headline: `In '${st.currentState}' — ready to move forward`,
    body: `${passableEdges.length} action(s) pass all active Phase-1 gates right now.`,
    forkDeal:
      st.currentState === "closed_won" && st.facts.sim_outage
        ? "Simulate Outage is ON: Execute 'provision' to watch Phase-2 divert into rollback_hold."
        : `Click Dry-Run to preview or Execute '${passableEdges[0]?.on ?? ""}' to commit.`,
    forkRule: "Toggle an overlay on the right to see how changing rules shifts the Canon SHA.",
    shaChanged,
    quickActions: [],
  };
}
