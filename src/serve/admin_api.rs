//! Embedded Admin Workbench HTTP endpoints (`/admin/*`, multi-file CAS save, `/admin/check`, `/admin/otel/*`, `/admin/fs`).

use crate::bitset::{FilterExpr, TagAxisKind};
use crate::fsa::Session;
use crate::model::{Envelope, ExertError};
use crate::runner::{RunEvent, resolve_jobs, run_session_traced, run_session_traced_observed};
use crate::serve::session::SessionHub;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Embedded single-truth OpenAPI 3.1.0 specification for `/admin/*`.
pub const OPENAPI_ADMIN_JSON: &str = include_str!("../../schemas/openapi.admin.json");

const FALLBACK_ADMIN_HTML: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Exert Admin</title></head><body><main><h1>Exert Admin Workbench</h1><p>Bundle not built yet. Run <code>make size</code> to build <code>target/.cache/exert/bundle/admin.min.html</code>.</p></main></body></html>"#;

/// Simple HTTP response returned by Admin API handlers.
#[derive(Debug, Clone)]
pub struct ApiResp {
    /// HTTP status code (`200`, `400`, `401`, `403`, `404`, `409`, `422`, `500`, `503`).
    pub status: u16,
    /// MIME content type.
    pub content_type: &'static str,
    /// Extra response headers (such as `Set-Cookie`).
    pub headers: Vec<(String, String)>,
    /// UTF-8 response body.
    pub body: String,
}

impl ApiResp {
    /// Builds a JSON response.
    pub fn json(status: u16, val: &Value) -> Self {
        Self {
            status,
            content_type: "application/json",
            headers: Vec::new(),
            body: serde_json::to_string(val).unwrap_or_default(),
        }
    }

    /// Builds a JSON `{ "data": ... }` response.
    pub fn ok(data: Value) -> Self {
        Self::json(200, &json!({ "data": data }))
    }

    /// Builds a JSON `{ "errors": [...] }` response.
    pub fn err(status: u16, errors: Vec<ExertError>) -> Self {
        Self::json(status, &json!({ "errors": errors }))
    }

    /// Builds a single-error JSON response.
    pub fn err_one(status: u16, code: &str, msg: impl Into<String>) -> Self {
        Self::err(status, vec![ExertError::new(code, None, msg)])
    }
}

fn bad_json_resp(ctx: &str, err: serde_json::Error) -> ApiResp {
    let msg = err.to_string();
    if msg.contains("unknown field") {
        ApiResp::err(
            400,
            vec![
                ExertError::new(
                    "E_UNKNOWN_FIELD",
                    None,
                    format!("unknown field in {ctx} JSON: {msg}"),
                )
                .with_hint("remove or rename the unknown field (see /admin/openapi.json)"),
            ],
        )
    } else {
        ApiResp::err(
            400,
            vec![
                ExertError::new("E_BAD_JSON", None, format!("invalid {ctx} JSON: {msg}"))
                    .with_hint("match the request schema at /admin/openapi.json"),
            ],
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginReq {
    actor: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveCanonReq {
    fingerprint: String,
    #[serde(default)]
    file: Option<String>,
    content: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct CheckReq {
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    filters: Vec<String>,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
    #[serde(default)]
    jobs: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeReq {
    state: String,
    #[serde(default)]
    event: Option<String>,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepReq {
    state: String,
    event: String,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
    #[serde(default)]
    dry_run: bool,
}

/// Loads `target/.cache/exert/bundle/admin.min.html` (or fallback HTML if unbuilt).
pub fn load_admin_html(hub: &SessionHub) -> ApiResp {
    let mut candidates = Vec::new();
    if let Ok(custom) = std::env::var("EXERT_UI_FILE")
        && !custom.trim().is_empty()
    {
        candidates.push(PathBuf::from(custom));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("admin.min.html"));
    }
    candidates.push(PathBuf::from("admin.min.html"));
    candidates.push(PathBuf::from("target/.cache/exert/bundle/admin.min.html"));
    candidates.push(
        hub.root_dir()
            .join("target/.cache/exert/bundle/admin.min.html"),
    );
    for p in candidates {
        if let Ok(html) = fs::read_to_string(&p) {
            return ApiResp {
                status: 200,
                content_type: "text/html; charset=utf-8",
                headers: Vec::new(),
                body: html,
            };
        }
    }
    ApiResp {
        status: 200,
        content_type: "text/html; charset=utf-8",
        headers: Vec::new(),
        body: String::from(FALLBACK_ADMIN_HTML),
    }
}

/// Parses a single query parameter from a raw query string (`a=1&b=2`).
pub fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(pct_decode(v));
        }
    }
    None
}

fn pct_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_n(bytes[i + 1]), hex_n(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_n(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn require_auth(hub: &SessionHub, actor: Option<&str>) -> Result<(), ApiResp> {
    if hub.auth_enabled() && actor.is_none() {
        return Err(ApiResp::err_one(
            401,
            "E_UNAUTHENTICATED",
            "authentication required",
        ));
    }
    Ok(())
}

fn require_csrf(hub: &SessionHub, csrf_hdr: Option<&str>) -> Result<(), ApiResp> {
    if csrf_hdr != Some(hub.csrf_token.as_str()) {
        return Err(ApiResp::err_one(
            403,
            "E_CSRF_INVALID",
            "missing or invalid X-Exert-Csrf header",
        ));
    }
    Ok(())
}

/// Dispatches non-streaming `/admin/*` HTTP routes.
pub fn handle_admin_request(
    hub: &SessionHub,
    method: &str,
    path: &str,
    query: &str,
    actor: Option<&str>,
    csrf_hdr: Option<&str>,
    body: &str,
) -> ApiResp {
    match (method, path) {
        ("GET", "/") | ("GET", "/admin") => load_admin_html(hub),
        ("GET", "/admin/openapi.json") => ApiResp {
            status: 200,
            content_type: "application/json",
            headers: Vec::new(),
            body: String::from(OPENAPI_ADMIN_JSON),
        },
        ("POST", "/admin/login") => handle_login(hub, body),
        ("POST", "/admin/logout") => handle_logout(),
        ("GET", "/admin/me") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            let roles = actor.map(|a| hub.actor_roles(a)).unwrap_or_default();
            ApiResp::ok(json!({
                "auth_enabled": hub.auth_enabled(),
                "actor": actor,
                "roles": roles,
                "csrf": hub.csrf_token,
            }))
        }
        ("GET", "/admin/canon") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            if !hub.allows_actor(actor, "admin:read") {
                return ApiResp::err_one(403, "E_FORBIDDEN", "requires admin:read");
            }
            handle_get_canon(hub)
        }
        ("POST", "/admin/check") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            if !hub.allows_actor(actor, "admin:check") {
                return ApiResp::err_one(403, "E_FORBIDDEN", "requires admin:check");
            }
            if let Err(r) = require_csrf(hub, csrf_hdr) {
                return r;
            }
            handle_check(hub, body)
        }
        ("POST", "/admin/probe") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            handle_probe(hub, actor, body)
        }
        ("POST", "/admin/step") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            if let Err(r) = require_csrf(hub, csrf_hdr) {
                return r;
            }
            handle_step(hub, actor, body)
        }
        ("POST", "/admin/save") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            if !hub.allows_actor(actor, "admin:save") {
                return ApiResp::err_one(403, "E_FORBIDDEN", "requires admin:save");
            }
            if let Err(r) = require_csrf(hub, csrf_hdr) {
                return r;
            }
            handle_save(hub, body)
        }
        ("GET", "/admin/fs") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            if !hub.allows_actor(actor, "admin:read") {
                return ApiResp::err_one(403, "E_FORBIDDEN", "requires admin:read");
            }
            handle_fs(hub, query)
        }
        ("GET", "/admin/otel/buffer") => {
            if let Err(r) = require_auth(hub, actor) {
                return r;
            }
            if !hub.allows_actor(actor, "admin:read") {
                return ApiResp::err_one(403, "E_FORBIDDEN", "requires admin:read");
            }
            let limit = query_param(query, "limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(200);
            ApiResp::ok(hub.otel.snapshot_json(limit))
        }
        _ => ApiResp::err_one(404, "E_NOT_FOUND", format!("unknown route {method} {path}")),
    }
}

fn handle_login(hub: &SessionHub, body: &str) -> ApiResp {
    let req: LoginReq = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => return bad_json_resp("login", e),
    };
    let Some((cookie_val, roles)) = hub.authenticate_password(&req.actor, &req.password) else {
        return ApiResp::err_one(401, "E_INVALID_CREDENTIALS", "invalid actor or password");
    };
    let mut resp = ApiResp::ok(json!({
        "actor": req.actor,
        "roles": roles,
        "csrf": hub.csrf_token,
    }));
    resp.headers.push((
        String::from("Set-Cookie"),
        format!("exert_session={cookie_val}; HttpOnly; SameSite=Strict; Path=/"),
    ));
    resp
}

fn handle_logout() -> ApiResp {
    let mut resp = ApiResp::ok(json!({ "ok": true }));
    resp.headers.push((
        String::from("Set-Cookie"),
        String::from("exert_session=; Max-Age=0; HttpOnly; SameSite=Strict; Path=/"),
    ));
    resp
}

fn handle_get_canon(hub: &SessionHub) -> ApiResp {
    let canon = hub.canon_snapshot();
    let files: Vec<Value> = hub
        .raw_files_snapshot()
        .into_iter()
        .map(|(path, content)| json!({ "path": path, "content": content }))
        .collect();
    let records: Vec<Value> = canon
        .records
        .iter()
        .map(|(file, line, rec)| json!({ "file": file, "line": line, "record": rec }))
        .collect();
    let mut tag_axes = serde_json::Map::new();
    for (k, meta) in canon.tag_interner.axes() {
        tag_axes.insert(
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
    let primary_content = files
        .first()
        .and_then(|f| f["content"].as_str())
        .unwrap_or("");
    let primary_file = files
        .first()
        .and_then(|f| f["path"].as_str())
        .unwrap_or(".exert.jsonl");
    ApiResp::ok(json!({
        "fingerprint": canon.fingerprint,
        "initial": canon.initial,
        "session_env": canon.session_env,
        "file": primary_file,
        "content": primary_content,
        "files": files,
        "records": records,
        "tag_axes": tag_axes,
        "tag_limits": canon.tag_limits,
        "workspace": fs::canonicalize(hub.root_dir())
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .or_else(|| hub.root_dir().file_name().and_then(|n| n.to_str()).map(String::from))
                    .unwrap_or_else(|| ".".to_string()),
        "csrf": hub.csrf_token,
    }))
}

fn handle_check(hub: &SessionHub, body: &str) -> ApiResp {
    let req: CheckReq = if body.trim().is_empty() {
        CheckReq::default()
    } else {
        match serde_json::from_str(body) {
            Ok(r) => r,
            Err(e) => {
                return bad_json_resp("check", e);
            }
        }
    };
    let mut filters = Vec::new();
    for raw in &req.filters {
        match FilterExpr::parse(raw) {
            Ok(f) => filters.push(f),
            Err(e) => return ApiResp::err(422, vec![e]),
        }
    }
    let jobs = match resolve_jobs(req.jobs.unwrap_or(1)) {
        Ok(j) => j,
        Err(e) => return ApiResp::err(422, vec![e]),
    };
    let sess = Session::check_filtered(hub.canon_snapshot(), req.targets, &filters, req.facts);
    let empty_limits = BTreeMap::new();
    let mut on_event = |ev: RunEvent| {
        hub.push_run_event(&ev);
    };
    let env = run_session_traced_observed(
        sess,
        jobs,
        &empty_limits,
        None,
        &hub.otel,
        Some(&mut on_event),
    );
    envelope_to_resp(env)
}

fn handle_probe(hub: &SessionHub, actor: Option<&str>, body: &str) -> ApiResp {
    let req: ProbeReq = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => return bad_json_resp("probe", e),
    };
    if !hub.allows_probe(actor, &req.state) {
        return ApiResp::err_one(403, "E_FORBIDDEN", format!("requires probe:{}", req.state));
    }
    let sess = Session::probe(hub.canon_snapshot(), req.state, req.event, req.facts);
    let env = run_session_traced(sess, 1, None, &hub.otel);
    envelope_to_resp(env)
}

fn handle_step(hub: &SessionHub, actor: Option<&str>, body: &str) -> ApiResp {
    let req: StepReq = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => return bad_json_resp("step", e),
    };
    if !hub.allows_step(actor, &req.state, &req.event) {
        return ApiResp::err_one(
            403,
            "E_FORBIDDEN",
            format!("requires step:{}:{}", req.state, req.event),
        );
    }
    let sess = Session::step(
        hub.canon_snapshot(),
        req.state,
        req.event,
        req.facts,
        req.dry_run,
    );
    let env = run_session_traced(sess, 1, None, &hub.otel);
    envelope_to_resp(env)
}

fn handle_save(hub: &SessionHub, body: &str) -> ApiResp {
    let req: SaveCanonReq = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => return bad_json_resp("save", e),
    };
    match hub.save_canon(&req.fingerprint, req.file.as_deref(), &req.content) {
        Ok(canon) => ApiResp::ok(json!({
            "fingerprint": canon.fingerprint,
            "saved": true,
        })),
        Err((status, errs)) => ApiResp::err(status, errs),
    }
}

fn load_gitignore_patterns(root: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(root.join(".gitignore")) else {
        return Vec::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn is_gitignored(rel_path: &str, name: &str, is_dir: bool, patterns: &[String]) -> bool {
    if name == ".git" {
        return true;
    }
    let mut ignored = false;
    for raw in patterns {
        let (neg, body) = match raw.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, raw.as_str()),
        };
        let (dir_only, body) = match body.strip_suffix('/') {
            Some(rest) => (true, rest),
            None => (false, body),
        };
        if dir_only && !is_dir {
            continue;
        }
        let anchored = body.starts_with('/');
        let pat = body.trim_start_matches('/').trim_start_matches("**/");
        if pat.is_empty() {
            continue;
        }
        let matched = if anchored || pat.contains('/') {
            glob_match(pat, rel_path)
        } else {
            glob_match(pat, name) || glob_match(pat, rel_path)
        };
        if matched {
            ignored = !neg;
        }
    }
    ignored
}

fn handle_fs(hub: &SessionHub, query: &str) -> ApiResp {
    let rel_raw = query_param(query, "dir").unwrap_or_default();
    let rel = rel_raw.trim();
    let show_all = query_param(query, "all")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false);

    if rel.starts_with('/') || rel.contains('\\') {
        return ApiResp::err_one(
            400,
            "E_FS_OUTSIDE_ROOT",
            format!("directory '{rel}' escapes sandbox root"),
        );
    }
    let rel_path = Path::new(rel);
    for comp in rel_path.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return ApiResp::err_one(
                400,
                "E_FS_OUTSIDE_ROOT",
                format!("directory '{rel}' escapes sandbox root"),
            );
        }
    }

    let Ok(canon_root) = fs::canonicalize(hub.root_dir()) else {
        return ApiResp::err_one(500, "E_IO", "cannot canonicalize root dir");
    };
    let target = if rel.is_empty() || rel == "." {
        canon_root.clone()
    } else {
        let joined = canon_root.join(rel_path);
        match fs::canonicalize(&joined) {
            Ok(c) => c,
            Err(_) => {
                return ApiResp::err_one(
                    404,
                    "E_FS_NOT_FOUND",
                    format!("directory '{rel}' not found"),
                );
            }
        }
    };

    if !target.starts_with(&canon_root) {
        return ApiResp::err_one(
            400,
            "E_FS_OUTSIDE_ROOT",
            format!("directory '{rel}' escapes sandbox root"),
        );
    }

    let Ok(read_dir) = fs::read_dir(&target) else {
        return ApiResp::err_one(400, "E_IO", format!("cannot list directory '{rel}'"));
    };

    let patterns = if show_all {
        Vec::new()
    } else {
        load_gitignore_patterns(&canon_root)
    };

    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if let Ok(meta) = item.metadata() {
            let is_dir = meta.is_dir();
            let rel_entry = if rel.is_empty() || rel == "." {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if !show_all && is_gitignored(&rel_entry, &name, is_dir, &patterns) {
                continue;
            }
            let size = if is_dir { 0 } else { meta.len() };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            #[cfg(unix)]
            let (mode, readable) = {
                use std::os::unix::fs::PermissionsExt;
                let bits = meta.permissions().mode() & 0o777;
                (format!("{bits:04o}"), (bits & 0o044) != 0)
            };
            #[cfg(not(unix))]
            let (mode, readable) = (String::from("0644"), true);

            entries.push(json!({
                "name": name,
                "is_dir": is_dir,
                "size": size,
                "mtime": mtime,
                "mode": mode,
                "readable": readable,
            }));
        }
    }
    entries.sort_by(|a, b| {
        let ad = a["is_dir"].as_bool().unwrap_or(false);
        let bd = b["is_dir"].as_bool().unwrap_or(false);
        bd.cmp(&ad).then_with(|| {
            a["name"]
                .as_str()
                .unwrap_or("")
                .cmp(b["name"].as_str().unwrap_or(""))
        })
    });

    ApiResp::ok(json!({
        "dir": if rel.is_empty() { "." } else { rel },
        "entries": entries,
    }))
}
fn envelope_to_resp(env: Envelope) -> ApiResp {
    let val = serde_json::to_value(&env).unwrap_or_else(|_| json!({}));
    ApiResp::json(200, &val)
}
