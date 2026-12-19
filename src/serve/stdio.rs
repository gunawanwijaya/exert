//! Newline-delimited JSON-RPC stdio transport for `exert serve --stdio`.

use crate::serve::mcp_rpc::dispatch_rpc;
use crate::serve::session::SessionHub;
use serde_json::Value;
use std::io::{self, BufRead, Write};

/// Runs the blocking MCP JSON-RPC loop over `stdin` -> `stdout`.
pub fn serve_stdio_loop(hub: &SessionHub) {
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let outcome = dispatch_rpc(hub, "stdio", &msg);
        for notif in outcome.notifications {
            let _ = writeln!(stdout, "{notif}");
        }
        if let Some(resp) = outcome.response {
            let _ = writeln!(stdout, "{resp}");
        }
        let _ = stdout.flush();
    }
}
