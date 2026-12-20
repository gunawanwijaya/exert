//! Newline-delimited JSON-RPC stdio transport for `exert serve --stdio`.

use crate::serve::mcp_rpc::dispatch_rpc_stream;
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
        let outcome = dispatch_rpc_stream(hub, "stdio", None, &msg, &mut |notif| {
            let _ = writeln!(stdout, "{notif}");
            let _ = stdout.flush();
        });
        for notif in outcome.notifications {
            let _ = writeln!(stdout, "{notif}");
        }
        if let Some(resp) = outcome.response {
            let _ = writeln!(stdout, "{resp}");
        }
        let _ = stdout.flush();
    }
}
