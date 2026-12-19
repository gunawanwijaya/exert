//! Detached `#![no_std]` bitset-backed RBAC policy evaluation (`feature = "rbac"`).

use crate::bitset::glob_matches;
use crate::canon::Canon;
use alloc::format;
use alloc::string::String;

/// Returns `true` if `action` (e.g. `"admin:save"`, `"mcp:call:x03.size"`, `"step:pending:approve"`) matches any pattern in `allow`.
pub fn acl_matches(allow: &[String], action: &str) -> bool {
    allow.iter().any(|pat| glob_matches(pat, action))
}

/// Checks whether `actor_id` is permitted to perform `action` via `canon`'s precompiled O(1) bitset ACL index.
pub fn actor_allows(canon: &Canon, actor_id: &str, action: &str) -> bool {
    canon.acl_index.allows(actor_id, action)
}

/// Checks whether `actor_id` is permitted to invoke MCP tool `tool_id` (`mcp:call:<tool_id>`).
pub fn actor_allows_tool(canon: &Canon, actor_id: &str, tool_id: &str) -> bool {
    let scope = format!("mcp:call:{tool_id}");
    canon.acl_index.allows(actor_id, &scope)
}

/// Checks whether `actor_id` is permitted to probe outgoing transitions from `state` (`probe:<state>`).
pub fn actor_allows_probe(canon: &Canon, actor_id: &str, state: &str) -> bool {
    let scope = format!("probe:{state}");
    canon.acl_index.allows(actor_id, &scope)
}

/// Checks whether `actor_id` is permitted to fire FSA transition `(state, event)` (`step:<state>:<event>`).
pub fn actor_allows_step(canon: &Canon, actor_id: &str, state: &str, event: &str) -> bool {
    let scope = format!("step:{state}:{event}");
    canon.acl_index.allows(actor_id, &scope)
}
