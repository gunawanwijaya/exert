#![cfg(feature = "mcp")]

use exert::serve::http::{bind_http_listener, serve_http_loop};
use exert::serve::mcp_rpc::{dispatch_rpc, req_id_key};
use exert::serve::session::SessionHub;
use serde_json::json;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

fn temp_canon(tag: &str, body: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("exert_mcp_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(".exert.jsonl");
    fs::write(&file, body).unwrap();
    (dir, file)
}

#[test]
fn positive_mcp_initialize_tools_resources_completions_and_prompts() {
    let (dir, file) = temp_canon(
        "full",
        "{\"kind\":\"fact\",\"id\":\"ok\",\"default\":\"yes\"}\n\
         {\"kind\":\"tool\",\"id\":\"echo_tool\",\"cmd\":[\"echo\",\"hi\"]}\n\
         {\"kind\":\"gate\",\"id\":\"chk\",\"cmd\":[\"test\",\"$ok\",\"=\",\"yes\"]}\n\
         {\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"draft\",\"on\":\"go\",\"to\":\"done\",\"gates\":[\"chk\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    let init = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
    );
    assert_eq!(
        init.response.unwrap()["result"]["serverInfo"]["name"],
        "exert"
    );

    let list = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    );
    let tools = list.response.unwrap()["result"]["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert!(tools.iter().any(|t| t["name"] == "exert_check"));
    assert!(tools.iter().any(|t| t["name"] == "echo_tool"));

    // Run exert_check with progressToken
    let chk = dispatch_rpc(
        &hub,
        "s1",
        &json!({
            "jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"exert_check","arguments":{"targets":["chk"]},"_meta":{"progressToken":"p1"}}
        }),
    );
    assert_eq!(chk.response.unwrap()["result"]["isError"], false);
    assert!(
        chk.notifications
            .iter()
            .any(|n| n["method"] == "notifications/progress")
    );

    let chk_auto = dispatch_rpc(
        &hub,
        "s1",
        &json!({
            "jsonrpc":"2.0","id":30,"method":"tools/call",
            "params":{"name":"exert_check","arguments":{"targets":["chk"],"jobs":0}}
        }),
    )
    .response
    .unwrap();
    assert_eq!(chk_auto["result"]["isError"], false);

    let (direct_res, direct_notifs) = exert::serve::mcp_tools::call_tool_for_actor(
        &hub,
        None,
        "exert_check",
        &json!({"targets":["chk"]}),
        Some(&json!("direct-tok")),
        None,
    );
    assert_eq!(direct_res["isError"], false);
    let prog_vals: Vec<u64> = direct_notifs
        .iter()
        .filter(|n| n["method"] == "notifications/progress")
        .map(|n| n["params"]["progress"].as_u64().expect("progress int"))
        .collect();
    assert!(
        prog_vals.len() >= 2,
        "expected RunStart + NodeDone progress: {direct_notifs:?}"
    );
    assert!(
        prog_vals.windows(2).all(|w| w[0] < w[1]),
        "MCP progress must strictly increase: {prog_vals:?}"
    );

    let mut streamed: Vec<serde_json::Value> = Vec::new();
    let stream_out = exert::serve::mcp_rpc::dispatch_rpc_stream(
        &hub,
        "s1",
        None,
        &json!({
            "jsonrpc":"2.0","id":34,"method":"tools/call",
            "params":{"name":"exert_check","arguments":{"targets":["chk"]},"_meta":{"progressToken":"stream-tok"}}
        }),
        &mut |n| streamed.push(n),
    );
    assert!(stream_out.notifications.is_empty());
    assert_eq!(stream_out.response.unwrap()["result"]["isError"], false);
    assert!(
        streamed
            .iter()
            .any(|n| n["method"] == "notifications/progress" && n["params"]["total"] == 1),
        "expected streamed progress with total=1: {streamed:?}"
    );
    let chk_auto_env = parse_tool_envelope(&chk_auto);
    assert!(chk_auto_env["data"]["elapsed_ms"].as_u64().is_some());
    assert!(chk_auto_env["data"]["stage_total_ms"].as_u64().is_some());

    for (id, bad_jobs, expected_code) in [
        (31, json!(33), "E_JOBS"),
        (32, json!(-1), "E_BAD_ARGS"),
        (33, json!("2"), "E_BAD_ARGS"),
    ] {
        let resp = dispatch_rpc(
            &hub,
            "s1",
            &json!({
                "jsonrpc":"2.0","id":id,"method":"tools/call",
                "params":{"name":"exert_check","arguments":{"targets":["chk"],"jobs":bad_jobs}}
            }),
        )
        .response
        .unwrap();
        assert_eq!(resp["result"]["isError"], true, "jobs={bad_jobs}");
        let err_env = parse_tool_envelope(&resp);
        let err = &err_env["errors"][0];
        assert_eq!(err["code"], expected_code, "jobs={bad_jobs}");
        assert!(
            err["hint"].as_str().is_some_and(|h| !h.is_empty()),
            "jobs={bad_jobs} missing hint: {err}"
        );
    }

    // Run exert_probe & exert_step
    let prb = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"exert_probe","arguments":{"state":"draft"}}}),
    );
    let prb_resp = prb.response.unwrap();
    assert_eq!(
        parse_tool_envelope(&prb_resp)["data"]["passable"][0]["edge"],
        "e1"
    );

    let stp = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"exert_step","arguments":{"state":"draft","event":"go","dry_run":true}}}),
    );
    let stp_resp = stp.response.unwrap();
    assert_eq!(parse_tool_envelope(&stp_resp)["data"]["to"], "done");

    // Query + dry_run + stage_rows (enabled=false forced)
    let q = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"exert_query","arguments":{"query":"draft"}}}),
    );
    let q_resp = q.response.unwrap();
    assert!(
        parse_tool_envelope(&q_resp)["data"]["total"]
            .as_u64()
            .unwrap()
            >= 1
    );

    let stage = dispatch_rpc(
        &hub,
        "s1",
        &json!({
            "jsonrpc":"2.0","id":7,"method":"tools/call",
            "params":{"name":"exert_stage_rows","arguments":{"rows":["{\"kind\":\"gate\",\"id\":\"staged_g\",\"enabled\":true,\"cmd\":[\"true\"]}"]}}
        }),
    );
    let stage_resp = stage.response.unwrap();
    assert_eq!(parse_tool_envelope(&stage_resp)["data"]["staged"], 1);
    assert!(!hub.canon_snapshot().execs["staged_g"].is_enabled());

    // Resources, templates, read, subscribe, completions, prompts, logging/setLevel
    let tpls = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":8,"method":"resources/templates/list"}),
    );
    assert_eq!(
        tpls.response.unwrap()["result"]["resourceTemplates"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    let r_node = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":9,"method":"resources/read","params":{"uri":"exert://node/chk"}}),
    );
    assert!(
        r_node.response.unwrap()["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("chk")
    );

    let r_state = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":10,"method":"resources/read","params":{"uri":"exert://state/draft"}}),
    );
    assert!(
        r_state.response.unwrap()["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("e1")
    );

    let comp = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":11,"method":"completion/complete","params":{"argument":{"name":"state","value":"dr"}}}),
    );
    assert_eq!(
        comp.response.unwrap()["result"]["completion"]["values"][0],
        "draft"
    );

    let lvl = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":12,"method":"logging/setLevel","params":{"level":"error"}}),
    );
    assert!(lvl.response.unwrap()["result"].is_object());
    assert!(!hub.allows_log("s1", exert::serve::session::LogLevel::Info));

    let prm = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":13,"method":"prompts/get","params":{"name":"exert_audit_repo"}}),
    );
    assert!(prm.response.unwrap()["result"]["messages"].is_array());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_mcp_http_roundtrip_and_api_save_csrf_guard() {
    let (dir, file) = temp_canon(
        "http",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");
    let csrf = hub.csrf_token.clone();
    let fp = hub.canon_snapshot().fingerprint.clone();

    let (listener, addr) = bind_http_listener(Some(0)).expect("bind ephemeral");
    let hub_srv = Arc::clone(&hub);
    thread::spawn(move || serve_http_loop(hub_srv, listener));

    fn http_req(addr: std::net::SocketAddr, raw: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    // 1. POST /mcp initialize
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#;
    let init_res = http_req(
        addr,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(init_res.starts_with("HTTP/1.1 200 OK"));
    assert!(init_res.contains("Mcp-Session-Id:"));

    // 2. POST /admin/save rejected without CSRF
    let bad_save = http_req(
        addr,
        "POST /admin/save HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert!(bad_save.starts_with("HTTP/1.1 403 Forbidden"));

    // 3. POST /admin/save succeeds with valid CSRF + matching fingerprint
    let save_body = serde_json::to_string(&json!({
        "fingerprint": fp,
        "content": "{\"kind\":\"gate\",\"id\":\"g2\",\"cmd\":[\"true\"]}\n"
    }))
    .unwrap();
    let ok_save = http_req(
        addr,
        &format!(
            "POST /admin/save HTTP/1.1\r\nHost: localhost\r\nX-Exert-Csrf: {csrf}\r\nContent-Length: {}\r\n\r\n{save_body}",
            save_body.len()
        ),
    );
    assert!(ok_save.starts_with("HTTP/1.1 200 OK"));
    assert!(hub.canon_snapshot().execs.contains_key("g2"));

    // 4. GET /mcp SSE replays update events
    let sse = http_req(
        addr,
        "GET /mcp?oneshot=1 HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\nLast-Event-ID: 0\r\n\r\n",
    );
    assert!(sse.contains("notifications/tools/list_changed"));

    let _ = req_id_key(&json!(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_and_negative_mcp_rpc_and_http_edge_branches() {
    use exert::serve::mcp_rpc::cancel_flag_for_test;
    use exert::serve::session::LogLevel;
    use std::sync::atomic::Ordering;

    let (dir, file) = temp_canon(
        "edges",
        "{\"kind\":\"fact\",\"id\":\"ok\",\"default\":\"yes\"}\n\
         {\"kind\":\"tool\",\"id\":\"echo_tool\",\"cmd\":[\"echo\",\"hi\"]}\n\
         {\"kind\":\"gate\",\"id\":\"chk\",\"cmd\":[\"test\",\"$ok\",\"=\",\"yes\"]}\n\
         {\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"draft\",\"on\":\"go\",\"to\":\"done\",\"gates\":[\"chk\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    // LogLevel::parse all variants
    for lvl in [
        "debug",
        "info",
        "notice",
        "warning",
        "error",
        "critical",
        "alert",
        "emergency",
    ] {
        assert!(LogLevel::parse(lvl).is_some());
    }
    assert!(LogLevel::parse("bogus").is_none());

    // Cancellation registry via notifications/cancelled
    let flag = cancel_flag_for_test(&hub, "req-99");
    let _ = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"req-99"}}),
    );
    assert!(flag.load(Ordering::Relaxed));
    assert!(!hub.trigger_cancel("missing-id"));
    let _ = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );

    // ping, prompts/list, prompts/get (exert_author_edge + unknown), unknown method
    assert!(
        dispatch_rpc(&hub, "s1", &json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
            .response
            .unwrap()["result"]
            .is_object()
    );
    assert_eq!(
        dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":2,"method":"prompts/list"})
        )
        .response
        .unwrap()["result"]["prompts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(
        dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":3,"method":"prompts/get","params":{"name":"exert_author_edge","arguments":{"state":"draft"}}})
        )
        .response
        .unwrap()["result"]["messages"]
            .is_array()
    );
    assert!(
        dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":4,"method":"prompts/get","params":{"name":"nope"}})
        )
        .response
        .unwrap()["error"]
            .is_object()
    );
    assert_eq!(
        dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":5,"method":"no/such/method"})
        )
        .response
        .unwrap()["error"]["code"],
        -32601
    );

    // resources/list, resources/read (file + missing + unsupported), subscribe/unsubscribe, completion for node id
    let rlist = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":6,"method":"resources/list"}),
    );
    let file_uri = rlist.response.unwrap()["result"]["resources"][0]["uri"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":7,"method":"resources/read","params":{"uri":file_uri}})
        )
        .response
        .unwrap()["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("echo_tool")
    );
    for bad_uri in ["exert://node/nope", "exert://file/nope", "http://bad"] {
        assert!(
            dispatch_rpc(
                &hub,
                "s1",
                &json!({"jsonrpc":"2.0","id":8,"method":"resources/read","params":{"uri":bad_uri}})
            )
            .response
            .unwrap()["error"]
                .is_object()
        );
    }
    let _ = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":9,"method":"resources/subscribe","params":{"uri":file_uri}}),
    );
    let _ = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":10,"method":"resources/unsubscribe","params":{"uri":file_uri}}),
    );
    let comp_node = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":11,"method":"completion/complete","params":{"argument":{"name":"id","value":"ec"}}}),
    );
    assert_eq!(
        comp_node.response.unwrap()["result"]["completion"]["values"][0],
        "echo_tool"
    );

    // tools/call: canon tool directly, exert_dry_run (ok + err), missing args, unknown tool, invalid logging/setLevel
    let direct = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"echo_tool","arguments":{}}}),
    );
    assert_eq!(direct.response.unwrap()["result"]["isError"], false);

    let dry_ok = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"exert_dry_run","arguments":{"rows":["{\"kind\":\"gate\",\"id\":\"g_new\",\"cmd\":[\"true\"]}"]}}}),
    );
    let dry_ok_resp = dry_ok.response.unwrap();
    assert_eq!(parse_tool_envelope(&dry_ok_resp)["data"]["valid"], true);

    let dry_bad = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"exert_dry_run","arguments":{"rows":["not-json"]}}}),
    );
    assert_eq!(dry_bad.response.unwrap()["result"]["isError"], true);

    for bad_call in [
        json!({"name":"exert_probe","arguments":{}}),
        json!({"name":"exert_step","arguments":{"state":"draft"}}),
        json!({"name":"unknown_tool","arguments":{}}),
    ] {
        let r = dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":15,"method":"tools/call","params":bad_call}),
        );
        assert_eq!(r.response.unwrap()["result"]["isError"], true);
    }
    assert!(
        dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":16,"method":"logging/setLevel","params":{"level":"nope"}})
        )
        .response
        .unwrap()["error"]
            .is_object()
    );

    // HTTP endpoints: GET /, GET /admin/canon, POST /admin/save error codes (400/409/422), POST /mcp SSE + 202 + 400, GET /mcp 405, DELETE /mcp, 404
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind");
    let hub_srv = Arc::clone(&hub);
    thread::spawn(move || serve_http_loop(hub_srv, listener));

    fn req(addr: std::net::SocketAddr, raw: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    let csrf = hub.csrf_token.clone();
    let fp = hub.canon_snapshot().fingerprint.clone();

    assert!(req(addr, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").starts_with("HTTP/1.1 200 OK"));
    assert!(req(addr, "GET /admin/canon HTTP/1.1\r\nHost: localhost\r\n\r\n").contains(&fp));
    assert!(
        req(addr, "GET /missing HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .starts_with("HTTP/1.1 404 Not Found")
    );
    assert!(
        req(addr, "GET /mcp HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .starts_with("HTTP/1.1 405 Method Not Allowed")
    );
    assert!(
        req(
            addr,
            "DELETE /mcp HTTP/1.1\r\nHost: localhost\r\nMcp-Session-Id: s1\r\n\r\n"
        )
        .starts_with("HTTP/1.1 200 OK")
    );

    // /admin/save error paths
    assert!(
        req(
            addr,
            &format!("POST /admin/save HTTP/1.1\r\nHost: localhost\r\nX-Exert-Csrf: {csrf}\r\nContent-Length: 3\r\n\r\nbad")
        )
        .starts_with("HTTP/1.1 400 Bad Request")
    );
    let stale = r#"{"fingerprint":"wrong","content":""}"#;
    assert!(
        req(
            addr,
            &format!("POST /admin/save HTTP/1.1\r\nHost: localhost\r\nX-Exert-Csrf: {csrf}\r\nContent-Length: {}\r\n\r\n{stale}", stale.len())
        )
        .starts_with("HTTP/1.1 409 Conflict")
    );
    let invalid_content =
        serde_json::to_string(&json!({"fingerprint": fp, "content": "not-json\n"})).unwrap();
    assert!(
        req(
            addr,
            &format!("POST /admin/save HTTP/1.1\r\nHost: localhost\r\nX-Exert-Csrf: {csrf}\r\nContent-Length: {}\r\n\r\n{invalid_content}", invalid_content.len())
        )
        .starts_with("HTTP/1.1 422 Unprocessable Entity")
    );

    // POST /mcp parse error (400), notification (202), SSE response (200 text/event-stream)
    assert!(
        req(
            addr,
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: 3\r\n\r\nbad"
        )
        .starts_with("HTTP/1.1 400 Bad Request")
    );
    let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert!(
        req(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{notif}",
                notif.len()
            )
        )
        .starts_with("HTTP/1.1 202 Accepted")
    );
    let sse_call = r#"{"jsonrpc":"2.0","id":20,"method":"tools/call","params":{"name":"exert_check","arguments":{"targets":["chk"]},"_meta":{"progressToken":"t1"}}}"#;
    let sse_res = req(
        addr,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\nContent-Length: {}\r\n\r\n{sse_call}",
            sse_call.len()
        ),
    );
    assert!(sse_res.contains("Content-Type: text/event-stream"));
    assert!(sse_res.contains("notifications/progress"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_mcp_serve_stdio_cli_roundtrip() {
    use std::process::{Command, Stdio};

    let (dir, file) = temp_canon(
        "stdio",
        "{\"kind\":\"gate\",\"id\":\"ok\",\"cmd\":[\"true\"]}\n",
    );

    let help = Command::new(env!("CARGO_BIN_EXE_exert"))
        .args(["serve", "--help"])
        .output()
        .expect("serve help");
    assert!(help.status.success());

    let mut child = Command::new(env!("CARGO_BIN_EXE_exert"))
        .args(["serve", "--stdio", "-f"])
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn exert serve --stdio");

    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}}"
        )
        .unwrap();
        writeln!(stdin, "{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{{\"requestId\":99}}}}").unwrap();
        writeln!(stdin, "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{{\"name\":\"exert_check\",\"arguments\":{{}}}}}}").unwrap();
    }

    let out = child.wait_with_output().expect("wait stdio");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"serverInfo\""));
    assert!(stdout.contains("\"isError\":false"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_and_negative_mcp_upstream_stdio_proxy() {
    use exert::serve::mcp_upstream::allow_matches;

    assert!(allow_matches(&["*".into()], "anything"));
    assert!(allow_matches(&["exert_*".into()], "exert_check"));
    assert!(!allow_matches(&["exert_check".into()], "exert_step"));

    let (dir, child_file) = temp_canon(
        "up_child",
        "{\"kind\":\"gate\",\"id\":\"ok\",\"cmd\":[\"true\"]}\n",
    );
    let parent_file = dir.join("parent.jsonl");
    let exe = env!("CARGO_BIN_EXE_exert");
    let up_row = json!({
        "kind": "upstream",
        "id": "sub",
        "cmd": [exe, "serve", "--stdio", "-f", child_file.display().to_string()],
        "allow": ["exert_ch*"]
    });
    fs::write(&parent_file, format!("{up_row}\n")).unwrap();

    let hub = SessionHub::open(vec![parent_file.display().to_string()]).expect("open parent");
    let list = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    );
    let tools = list.response.unwrap()["result"]["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert!(tools.iter().any(|t| t["name"] == "sub__exert_check"));
    assert!(!tools.iter().any(|t| t["name"] == "sub__exert_step"));

    let ok_call = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"sub__exert_check","arguments":{}}}),
    );
    assert_eq!(ok_call.response.unwrap()["result"]["isError"], false);

    let denied = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"sub__exert_step","arguments":{}}}),
    );
    assert_eq!(denied.response.unwrap()["result"]["isError"], true);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn negative_mcp_upstream_spawn_and_eof_guards() {
    use exert::serve::mcp_upstream::UpstreamPool;

    let empty_pool = UpstreamPool::default();
    assert!(empty_pool.list_tools().is_empty());
    assert!(empty_pool.try_call("none__tool", &json!({})).is_none());

    let (dir, file) = temp_canon(
        "up_err",
        "{\"kind\":\"upstream\",\"id\":\"badbin\",\"cmd\":[\"__exert_no_such_bin__\"],\"allow\":[\"*\"]}\n\
         {\"kind\":\"upstream\",\"id\":\"eof\",\"cmd\":[\"sh\",\"-c\",\"exit 0\"],\"allow\":[\"*\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    // Failed spawn and immediate EOF return empty tool lists without panicking
    let list = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    );
    assert!(list.response.unwrap()["result"]["tools"].is_array());

    // Direct calls surface E_UPSTREAM_SPAWN / E_UPSTREAM_EOF as isError=true
    for name in ["badbin__ping", "eof__ping"] {
        let res = dispatch_rpc(
            &hub,
            "s1",
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":{}}}),
        );
        assert_eq!(res.response.unwrap()["result"]["isError"], true);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_mcp_session_hub_loads_directory_spec() {
    let dir = std::env::temp_dir().join(format!("exert_mcp_dir_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("01.jsonl"),
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n",
    )
    .unwrap();
    fs::write(
        dir.join("02.jsonl"),
        "{\"kind\":\"gate\",\"id\":\"g2\",\"cmd\":[\"true\"]}\n",
    )
    .unwrap();

    let hub = SessionHub::open(vec![dir.display().to_string()]).expect("open dir");
    assert_eq!(hub.canon_snapshot().execs.len(), 2);
    assert!(SessionHub::open(vec!["__exert_no_such_file__.jsonl".into()]).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn edge_mcp_upstream_empty_cmd_noise_and_rpc_error() {
    let err_script = concat!(
        "read _init; echo 'not-json-banner'; ",
        "echo '{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}'; ",
        "read _notif; read _call; ",
        "echo '{\"jsonrpc\":\"2.0\",\"id\":2,\"error\":{\"code\":-32000,\"message\":\"boom\"}}'"
    );
    let err_row = json!({
        "kind": "upstream",
        "id": "errsrv",
        "cmd": ["sh", "-c", err_script],
        "allow": ["*"]
    });
    let (dir, file) = temp_canon(
        "up_rpc_err",
        &format!(
            "{{\"kind\":\"upstream\",\"id\":\"emptycmd\",\"cmd\":[],\"allow\":[\"*\"]}}\n{err_row}\n"
        ),
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    let empty_res = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"emptycmd__ping","arguments":{}}}),
    );
    assert_eq!(empty_res.response.unwrap()["result"]["isError"], true);

    let err_res = dispatch_rpc(
        &hub,
        "s1",
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"errsrv__fail","arguments":{}}}),
    );
    let body = err_res.response.unwrap()["result"].to_string();
    assert!(body.contains("boom"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_and_negative_serve_auth_and_acl() {
    use exert::canon::{Canon, SourceDoc};
    use exert::serve::auth::{
        acl_matches, actor_allows, generate_agent_token, generate_session_key, hash_password,
        sha256_hex, sign_session, verify_password, verify_session, verify_token,
    };

    // Argon2id password hashing + verification
    let phc = hash_password("s3cr3t-pass").expect("hash");
    assert!(phc.starts_with("$argon2id$"));
    assert!(verify_password("s3cr3t-pass", &phc));
    assert!(!verify_password("wrong", &phc));
    assert!(!verify_password("s3cr3t-pass", "not-a-phc"));

    // Agent bearer token generation + constant-time SHA-256 verification
    let (tok, digest) = generate_agent_token();
    assert!(tok.starts_with("exert_tok_"));
    assert_eq!(digest, sha256_hex(&tok));
    assert!(verify_token(&tok, &digest));
    assert!(!verify_token("exert_tok_bad", &digest));
    assert!(!verify_token(&tok, "short"));

    // HMAC-SHA256 session cookie signing, expiry, and tamper guards
    let key = generate_session_key();
    let cookie = sign_session(&key, "human_admin", 2000);
    assert_eq!(
        verify_session(&key, &cookie, 1500).as_deref(),
        Some("human_admin")
    );
    assert_eq!(verify_session(&key, &cookie, 2001), None);
    assert_eq!(verify_session(&key, &format!("{cookie}00"), 1500), None);
    assert_eq!(verify_session(&key, "human_admin.2000.zzzz", 1500), None);
    assert_eq!(verify_session(&key, "human_admin.2000.abc", 1500), None);
    assert_eq!(verify_session(&key, "malformed", 1500), None);

    // ACL pattern matching & Canon actor_allows
    assert!(acl_matches(&["*".into()], "anything"));
    assert!(acl_matches(&["admin:*".into()], "admin:save"));
    assert!(acl_matches(
        &["step:draft:submit".into()],
        "step:draft:submit"
    ));
    assert!(!acl_matches(&["admin:*".into()], "mcp:tools"));

    let canon_src = [
        r#"{"kind":"meta","session_env":"TEST_UNIT_SESSION_KEY"}"#,
        r#"{"kind":"acl","id":"role_admin","allow":["admin:*","mcp:*"]}"#,
        r#"{"kind":"acl","id":"role_off","enabled":false,"allow":["*"]}"#,
        r#"{"kind":"actor","id":"human_admin","roles":["role_admin"],"kdf_env":"TEST_UNIT_ADMIN_KDF"}"#,
        r#"{"kind":"actor","id":"actor_off","enabled":false,"roles":["role_admin"]}"#,
    ]
    .join("\n");
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "auth.jsonl",
        root: ".",
        content: &canon_src,
    }])
    .expect("parse");
    canon.validate().expect("valid");
    assert!(actor_allows(&canon, "human_admin", "admin:save"));
    assert!(!actor_allows(&canon, "human_admin", "step:x:y"));
    assert!(!actor_allows(&canon, "actor_off", "admin:save"));
    assert!(!actor_allows(&canon, "ghost", "admin:save"));

    // Unknown ACL role, XOR violations, invalid/duplicate env keys, and missing meta.session_env
    for (bad_src, expected_code) in [
        (
            r#"{"kind":"actor","id":"bad_acl","roles":["role_missing"],"token_env":"TOK_A"}"#,
            "E_UNKNOWN_ACL",
        ),
        (
            r#"{"kind":"acl","id":"r","allow":["mcp:call:nonexistent_tool"]}
{"kind":"actor","id":"a","roles":["r"],"token_env":"TOK_Z"}"#,
            "E_ACL_UNKNOWN_TARGET",
        ),
        (
            r#"{"kind":"acl","id":"r","allow":["*"]}
{"kind":"actor","id":"neither","roles":["r"]}"#,
            "E_SCHEMA_ACTOR_CRED",
        ),
        (
            r#"{"kind":"meta","session_env":"S_KEY"}
{"kind":"acl","id":"r","allow":["*"]}
{"kind":"actor","id":"both","roles":["r"],"kdf_env":"K_A","token_env":"T_A"}"#,
            "E_SCHEMA_ACTOR_CRED",
        ),
        (
            r#"{"kind":"acl","id":"r","allow":["*"]}
{"kind":"actor","id":"bad_key","roles":["r"],"token_env":"lower_key"}"#,
            "E_INVALID_ENV_KEY",
        ),
        (
            r#"{"kind":"acl","id":"r","allow":["*"]}
{"kind":"actor","id":"a1","roles":["r"],"token_env":"SHARED_KEY"}
{"kind":"actor","id":"a2","roles":["r"],"token_env":"SHARED_KEY"}"#,
            "E_DUP_ENV_KEY",
        ),
        (
            r#"{"kind":"acl","id":"r","allow":["*"]}
{"kind":"actor","id":"human_no_sess","roles":["r"],"kdf_env":"HUMAN_KDF"}"#,
            "E_MISSING_SESSION_ENV",
        ),
    ] {
        let bad_canon = Canon::parse_sources(&[SourceDoc {
            name: "bad_auth.jsonl",
            root: ".",
            content: bad_src,
        }])
        .expect("parse");
        let errs = bad_canon.validate().unwrap_err();
        assert!(
            errs.iter().any(|e| e.code == expected_code),
            "expected {expected_code}, got {errs:?}"
        );
    }

    // Headless token_env-only canon is valid WITHOUT meta.session_env
    let headless_src = r#"{"kind":"acl","id":"r","allow":["mcp:*"]}
{"kind":"actor","id":"bot","roles":["r"],"token_env":"BOT_SHA256"}"#;
    Canon::parse_sources(&[SourceDoc {
        name: "headless.jsonl",
        root: ".",
        content: headless_src,
    }])
    .expect("parse")
    .validate()
    .expect("token-only canon needs no session_env");
}

#[test]
fn positive_and_negative_admin_openapi_contract_and_auth() {
    use exert::serve::auth::{generate_agent_token, hash_password};
    use serde_json::{Value, json};
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::thread;

    fn http_call(
        port: u16,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, Vec<(String, String)>, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        stream.write_all(req.as_bytes()).expect("write");
        let mut raw = String::new();
        stream.read_to_string(&mut raw).expect("read");
        let (head, resp_body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let mut lines = head.lines();
        let status_line = lines.next().unwrap_or("");
        let code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let mut hdrs = Vec::new();
        for l in lines {
            if let Some((k, v)) = l.split_once(':') {
                hdrs.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
            }
        }
        (code, hdrs, resp_body.to_string())
    }

    let tmp_dir = std::env::temp_dir().join(format!("exert_admin_contract_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("mkdir");
    let canon_file = tmp_dir.join("secured.jsonl");

    let admin_phc = hash_password("admin-pass-123").expect("hash admin");
    let viewer_phc = hash_password("viewer-pass-123").expect("hash viewer");
    let (agent_tok, agent_sha) = generate_agent_token();

    let env_file = tmp_dir.join(".exert.env");
    let sess_hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    exert::serve::env_store::upsert_env_file(&env_file, "CUSTOM_SESS_KEY", sess_hex)
        .expect("upsert sess");
    exert::serve::env_store::upsert_env_file(&env_file, "CUSTOM_ADMIN_PHC", &admin_phc)
        .expect("upsert admin");
    exert::serve::env_store::upsert_env_file(&env_file, "CUSTOM_VIEWER_PHC", &viewer_phc)
        .expect("upsert viewer");
    exert::serve::env_store::upsert_env_file(&env_file, "CUSTOM_AGENT_SHA", &agent_sha)
        .expect("upsert agent");

    let canon_body = [
        json!({"kind":"meta","initial":"draft","session_env":"CUSTOM_SESS_KEY"}).to_string(),
        json!({"kind":"gate","id":"g_ok","cmd":["true"],"tags":{"speed":"fast"}}).to_string(),
        json!({"kind":"tool","id":"t_secret_eff","cmd":["echo","eff"]}).to_string(),
        json!({"kind":"edge","id":"e_submit","from":"draft","on":"submit","to":"review","gates":["g_ok"]}).to_string(),
        json!({"kind":"acl","id":"role_admin","allow":["admin:*","probe:*","step:*","mcp:*"]}).to_string(),
        json!({"kind":"acl","id":"role_viewer","allow":["admin:read","probe:draft"]}).to_string(),
        json!({"kind":"acl","id":"role_agent","allow":["mcp:rpc","mcp:sse","mcp:session","mcp:call:exert_*"]}).to_string(),
        json!({"kind":"actor","id":"human_admin","roles":["role_admin"],"kdf_env":"CUSTOM_ADMIN_PHC"}).to_string(),
        json!({"kind":"actor","id":"human_viewer","roles":["role_viewer"],"kdf_env":"CUSTOM_VIEWER_PHC"}).to_string(),
        json!({"kind":"actor","id":"agent_ci","roles":["role_agent"],"token_env":"CUSTOM_AGENT_SHA"}).to_string(),
    ]
    .join("\n")
        + "\n";
    fs::write(&canon_file, &canon_body).expect("write canon");

    let hub = SessionHub::open(vec![canon_file.display().to_string()]).expect("open hub");
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind ephemeral");
    let port = addr.port();
    thread::spawn(move || serve_http_loop(hub, listener));

    // 1. Verify /admin HTML shell and /admin/openapi.json match schemas/openapi.admin.json
    let (html_code, _, _) = http_call(port, "GET", "/admin", &[], "");
    assert_eq!(html_code, 200);

    let disk_oas = fs::read_to_string("schemas/openapi.admin.json").expect("disk openapi");
    let (oas_code, _, live_oas) = http_call(port, "GET", "/admin/openapi.json", &[], "");
    assert_eq!(oas_code, 200);
    assert_eq!(live_oas, disk_oas);

    let spec: Value = serde_json::from_str(&live_oas).expect("valid openapi json");
    assert_eq!(spec["openapi"], "3.1.0");

    // 2. Contract parity loop: every (method, path) in OpenAPI exists (no 404) & enforces 401 on secured ops
    let paths = spec["paths"].as_object().expect("paths object");
    assert!(!paths.is_empty());
    for (route_path, ops_val) in paths {
        let ops = ops_val.as_object().expect("ops object");
        for (method_low, op) in ops {
            let method = method_low.to_ascii_uppercase();
            let body = if method == "POST" { "{}" } else { "" };
            let (code, _, _) = http_call(port, &method, route_path, &[], body);
            assert_ne!(
                code, 404,
                "OpenAPI route {method} {route_path} returned 404"
            );
            if op.get("security").is_some() {
                assert_eq!(
                    code, 401,
                    "Secured OpenAPI route {method} {route_path} must return 401 when unauthenticated"
                );
            }
        }
    }

    // Unknown /admin/* route returns 404
    let (not_found, _, _) = http_call(port, "GET", "/admin/unknown", &[], "");
    assert_eq!(not_found, 404);

    // 3. Login negative + positive flows
    let (bad_login, _, _) = http_call(
        port,
        "POST",
        "/admin/login",
        &[],
        r#"{"actor":"human_admin","password":"wrong"}"#,
    );
    assert_eq!(bad_login, 401);

    let (login_code, login_hdrs, login_body) = http_call(
        port,
        "POST",
        "/admin/login",
        &[],
        r#"{"actor":"human_admin","password":"admin-pass-123"}"#,
    );
    assert_eq!(login_code, 200);
    let set_cookie = login_hdrs
        .iter()
        .find(|(k, _)| k == "set-cookie")
        .map(|(_, v)| v.as_str())
        .expect("Set-Cookie header");
    assert!(set_cookie.contains("HttpOnly"));
    let admin_cookie = set_cookie
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string();
    let login_json: Value = serde_json::from_str(&login_body).expect("login json");
    let csrf = login_json["data"]["csrf"]
        .as_str()
        .expect("csrf")
        .to_string();

    // 4. /admin/me, /admin/canon, /admin/probe, /admin/step, /admin/save
    let (me_code, _, me_body) =
        http_call(port, "GET", "/admin/me", &[("Cookie", &admin_cookie)], "");
    assert_eq!(me_code, 200);
    assert!(me_body.contains("human_admin"));

    let (canon_code, _, canon_resp) = http_call(
        port,
        "GET",
        "/admin/canon",
        &[("Cookie", &admin_cookie)],
        "",
    );
    assert_eq!(canon_code, 200);
    let canon_json: Value = serde_json::from_str(&canon_resp).expect("canon json");
    let fp = canon_json["data"]["fingerprint"]
        .as_str()
        .expect("fp")
        .to_string();

    let (probe_code, _, _) = http_call(
        port,
        "POST",
        "/admin/probe",
        &[("Cookie", &admin_cookie)],
        r#"{"state":"draft","facts":{}}"#,
    );
    assert_eq!(probe_code, 200);

    // Step without CSRF fails 403; with CSRF succeeds 200
    let (step_nocsrf, _, _) = http_call(
        port,
        "POST",
        "/admin/step",
        &[("Cookie", &admin_cookie)],
        r#"{"state":"draft","event":"submit","facts":{}}"#,
    );
    assert_eq!(step_nocsrf, 403);

    let (step_ok, _, step_body) = http_call(
        port,
        "POST",
        "/admin/step",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"state":"draft","event":"submit","facts":{}}"#,
    );
    assert_eq!(step_ok, 200);
    assert!(step_body.contains("review"));

    // Save stale fingerprint -> 409; valid fingerprint -> 200
    let (save_stale, _, _) = http_call(
        port,
        "POST",
        "/admin/save",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        &json!({"fingerprint":"0000","content":canon_body}).to_string(),
    );
    assert_eq!(save_stale, 409);

    let (save_ok, _, _) = http_call(
        port,
        "POST",
        "/admin/save",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        &json!({"fingerprint":fp,"content":canon_body}).to_string(),
    );
    assert_eq!(save_ok, 200);

    // Saving a canon with an actor whose env var is NOT in .exert.env fails 422 E_AUTH_INIT
    let missing_env_canon = format!(
        "{canon_body}{}\n",
        json!({"kind":"actor","id":"ghost","roles":["role_viewer"],"token_env":"MISSING_HOT_RELOAD_ENV"})
    );
    let (save_unwired, _, save_unwired_body) = http_call(
        port,
        "POST",
        "/admin/save",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        &json!({"fingerprint":fp,"content":missing_env_canon}).to_string(),
    );
    assert_eq!(save_unwired, 422);
    assert!(save_unwired_body.contains("E_AUTH_INIT"));

    // 5. Limited viewer role: allowed admin:read + probe:draft, forbidden admin:save, probe:review, step, and /mcp
    let (_, viewer_hdrs, _) = http_call(
        port,
        "POST",
        "/admin/login",
        &[],
        r#"{"actor":"human_viewer","password":"viewer-pass-123"}"#,
    );
    let viewer_cookie = viewer_hdrs
        .iter()
        .find(|(k, _)| k == "set-cookie")
        .and_then(|(_, v)| v.split(';').next())
        .expect("viewer cookie")
        .to_string();

    let (v_canon, _, _) = http_call(
        port,
        "GET",
        "/admin/canon",
        &[("Cookie", &viewer_cookie)],
        "",
    );
    assert_eq!(v_canon, 200);

    let (v_probe_ok, _, _) = http_call(
        port,
        "POST",
        "/admin/probe",
        &[("Cookie", &viewer_cookie)],
        r#"{"state":"draft"}"#,
    );
    assert_eq!(v_probe_ok, 200);

    let (v_probe_deny, _, _) = http_call(
        port,
        "POST",
        "/admin/probe",
        &[("Cookie", &viewer_cookie)],
        r#"{"state":"review"}"#,
    );
    assert_eq!(v_probe_deny, 403);

    let (v_save_deny, _, _) = http_call(
        port,
        "POST",
        "/admin/save",
        &[("Cookie", &viewer_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"fingerprint":"x","content":""}"#,
    );
    assert_eq!(v_save_deny, 403);

    // 6. /mcp Bearer authentication & ACL enforcement
    let rpc_init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let (mcp_unauth, _, _) = http_call(port, "POST", "/mcp", &[], rpc_init);
    assert_eq!(mcp_unauth, 401);

    let (mcp_forbidden, _, _) = http_call(
        port,
        "POST",
        "/mcp",
        &[("Cookie", &viewer_cookie)],
        rpc_init,
    );
    assert_eq!(mcp_forbidden, 403);

    let bearer = format!("Bearer {agent_tok}");
    let (mcp_ok, _, mcp_body) = http_call(
        port,
        "POST",
        "/mcp",
        &[("Authorization", &bearer)],
        rpc_init,
    );
    assert_eq!(mcp_ok, 200);
    assert!(mcp_body.contains("protocolVersion"));

    // 6b. Removed legacy /api/* aliases return 404; /admin/check + /admin/otel/buffer + /admin/sse?oneshot=1 succeed
    let (legacy_code, _, _) =
        http_call(port, "GET", "/api/canon", &[("Cookie", &admin_cookie)], "");
    assert_eq!(legacy_code, 404);

    let (chk_code, _, chk_body) = http_call(
        port,
        "POST",
        "/admin/check",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"filters":["speed=fast"],"jobs":2}"#,
    );
    assert_eq!(chk_code, 200);
    assert!(chk_body.contains("g_ok"));
    let chk_json: Value = serde_json::from_str(&chk_body).expect("check json");
    assert!(chk_json["data"]["elapsed_ms"].as_u64().is_some());
    assert!(chk_json["data"]["stage_total_ms"].as_u64().is_some());

    let (auto_code, _, _) = http_call(
        port,
        "POST",
        "/admin/check",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"filters":["speed=fast"],"jobs":0}"#,
    );
    assert_eq!(auto_code, 200);

    let (max_code, _, max_body) = http_call(
        port,
        "POST",
        "/admin/check",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"filters":["speed=fast"],"jobs":33}"#,
    );
    assert_eq!(max_code, 422);
    let max_json: Value = serde_json::from_str(&max_body).expect("max jobs json");
    assert_eq!(max_json["errors"][0]["code"], "E_JOBS");
    assert!(
        max_json["errors"][0]["hint"]
            .as_str()
            .is_some_and(|h| !h.is_empty())
    );

    let (neg_code, _, neg_body) = http_call(
        port,
        "POST",
        "/admin/check",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"filters":["speed=fast"],"jobs":-1}"#,
    );
    assert_eq!(neg_code, 400);
    let neg_json: Value = serde_json::from_str(&neg_body).expect("neg jobs json");
    assert_eq!(neg_json["errors"][0]["code"], "E_BAD_JSON");
    assert!(
        neg_json["errors"][0]["hint"]
            .as_str()
            .is_some_and(|h| !h.is_empty())
    );

    let (unk_code, _, unk_body) = http_call(
        port,
        "POST",
        "/admin/check",
        &[("Cookie", &admin_cookie), ("X-Exert-Csrf", &csrf)],
        r#"{"filters":["speed=fast"],"bogus":true}"#,
    );
    assert_eq!(unk_code, 400);
    let unk_json: Value = serde_json::from_str(&unk_body).expect("unk field json");
    assert_eq!(unk_json["errors"][0]["code"], "E_UNKNOWN_FIELD");
    assert!(
        unk_json["errors"][0]["hint"]
            .as_str()
            .is_some_and(|h| !h.is_empty())
    );

    let (otel_code, _, otel_body) = http_call(
        port,
        "GET",
        "/admin/otel/buffer?limit=50",
        &[("Cookie", &admin_cookie)],
        "",
    );
    assert_eq!(otel_code, 200);
    assert!(otel_body.contains("exec.node.g_ok"));

    let (canon_check_code, _, canon_check_body) = http_call(
        port,
        "GET",
        "/admin/canon",
        &[("Cookie", &admin_cookie)],
        "",
    );
    assert_eq!(canon_check_code, 200);
    assert!(
        canon_check_body.contains(r#""tag_limits""#),
        "expected tag_limits in /admin/canon: {canon_check_body}"
    );

    let (sse_code, _, sse_body) = http_call(
        port,
        "GET",
        "/admin/sse?after_seq=0&after_run_seq=0&oneshot=1",
        &[("Cookie", &admin_cookie)],
        "",
    );
    assert_eq!(sse_code, 200);
    assert!(sse_body.contains("event: otel"));
    assert!(
        sse_body.contains("event: run"),
        "expected event: run in {sse_body}"
    );
    assert!(sse_body.contains(r#""kind":"node_start""#));
    assert!(sse_body.contains(r#""kind":"node_done""#));

    // 6c. Agent with mcp:call:exert_* cannot invoke raw effect tool t_secret_eff directly
    let call_raw = r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"t_secret_eff","arguments":{}}}"#;
    let (raw_code, _, raw_body) = http_call(
        port,
        "POST",
        "/mcp",
        &[("Authorization", &bearer)],
        call_raw,
    );
    assert_eq!(raw_code, 200);
    assert!(raw_body.contains("E_FORBIDDEN"));

    // 7. Logout clears session cookie
    let (logout_code, logout_hdrs, _) = http_call(
        port,
        "POST",
        "/admin/logout",
        &[("Cookie", &admin_cookie)],
        "",
    );
    assert_eq!(logout_code, 200);
    assert!(
        logout_hdrs
            .iter()
            .any(|(k, v)| k == "set-cookie" && v.contains("Max-Age=0"))
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn positive_and_negative_env_store_security_guards() {
    use exert::canon::{Canon, SourceDoc};
    use exert::serve::auth::{generate_agent_token, hash_password};
    use exert::serve::env_store::{EnvStore, parse_dotenv, upsert_env_file};
    use std::fs;
    use std::process::Command;

    let tmp = std::env::temp_dir().join(format!("exert_env_guards_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("mkdir");

    let phc = hash_password("pw").expect("phc");
    let (_, sha) = generate_agent_token();
    let sess = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";

    let canon_src = [
        r#"{"kind":"meta","session_env":"GUARD_SESS"}"#,
        r#"{"kind":"acl","id":"r","allow":["*"]}"#,
        r#"{"kind":"actor","id":"u","roles":["r"],"kdf_env":"GUARD_KDF"}"#,
        r#"{"kind":"actor","id":"b","roles":["r"],"token_env":"GUARD_TOK"}"#,
    ]
    .join("\n");
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "g.jsonl",
        root: ".",
        content: &canon_src,
    }])
    .expect("parse");
    canon.validate().expect("valid");

    let env_path = tmp.join(".exert.env");

    // 1. Missing secrets -> E_AUTH_INIT
    let errs = EnvStore::load_for_canon(&env_path, &canon).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E_AUTH_INIT"));

    // 2. Write valid 0600 .exert.env via upsert_env_file -> succeeds
    upsert_env_file(&env_path, "GUARD_SESS", sess).expect("sess");
    upsert_env_file(&env_path, "GUARD_KDF", &phc).expect("kdf");
    upsert_env_file(&env_path, "GUARD_TOK", &sha).expect("tok");

    let store = EnvStore::load_for_canon(&env_path, &canon).expect("0600 valid");
    assert_eq!(store.get("GUARD_KDF"), Some(phc.as_str()));
    assert!(store.session_key().is_some());

    // 3. Unix 0644 insecure permissions -> E_AUTH_ENV_INSECURE
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&env_path, fs::Permissions::from_mode(0o644)).expect("chmod 644");
        let errs = EnvStore::load_for_canon(&env_path, &canon).unwrap_err();
        assert!(errs.iter().any(|e| e.code == "E_AUTH_ENV_INSECURE"));
        fs::set_permissions(&env_path, fs::Permissions::from_mode(0o600)).expect("chmod 600");
    }

    // 4. Inside a git repo WITHOUT .gitignore -> E_AUTH_ENV_PUBLIC; WITH .gitignore -> passes
    let git_ok = Command::new("git")
        .arg("init")
        .current_dir(&tmp)
        .output()
        .is_ok_and(|o| o.status.success());
    if git_ok {
        let errs = EnvStore::load_for_canon(&env_path, &canon).unwrap_err();
        assert!(
            errs.iter().any(|e| e.code == "E_AUTH_ENV_PUBLIC"),
            "unignored .exert.env must fail with E_AUTH_ENV_PUBLIC, got {errs:?}"
        );

        fs::write(tmp.join(".gitignore"), ".exert.env\n").expect("write gitignore");
        EnvStore::load_for_canon(&env_path, &canon).expect("gitignored 0600 passes");
    }

    // 5. Malformed dotenv line rejected
    assert!(parse_dotenv("NOT_A_PAIR").is_err());
    assert!(parse_dotenv("lowercase_key=123").is_err());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn positive_and_negative_cli_auth_subcommands() {
    use exert::canon::{Canon, SourceDoc};
    use exert::serve::env_store::EnvStore;
    use exert::serve::{env_file_exists, format_auth_envelope, run_auth_cli};
    use serde_json::{Value, json};
    use std::fs;
    use std::io::Write;
    use std::process::{Command, Stdio};

    let tmp = std::env::temp_dir().join(format!("exert_auth_cli_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("mkdir");
    let env_path = tmp.join(".exert.env");
    let env_str = env_path.display().to_string();

    // 1. Negative CLI validations: missing subcommand, missing --env, bad --env syntax, weak password
    for bad_args in [
        vec![],
        vec!["session"],
        vec!["session", "--env", "lowercase_bad"],
        vec!["passwd", "--env", "ADMIN_PHC"],
        vec!["token", "--env", "BOT_SHA"],
        vec!["unknown", "--env", "FOO"],
    ] {
        let args: Vec<String> = bad_args.into_iter().map(String::from).collect();
        let (line, ok) = format_auth_envelope(run_auth_cli(&args));
        assert!(!ok, "expected failure for {args:?}, got {line}");
        assert!(line.contains("errors"));
    }

    // 2. Positive `exert auth session --env MY_SESS --env-file <tmp>`
    let sess_res = run_auth_cli(&[
        "session".into(),
        "--env".into(),
        "MY_SESS".into(),
        "--env-file".into(),
        env_str.clone(),
    ])
    .expect("auth session");
    assert_eq!(sess_res["env_key"], "MY_SESS");
    assert!(env_file_exists(&env_path));

    // 3. Positive `exert auth token ci_bot --env MY_BOT_SHA --env-file <tmp>`
    let tok_res = run_auth_cli(&[
        "token".into(),
        "ci_bot".into(),
        "--env".into(),
        "MY_BOT_SHA".into(),
        "--env-file".into(),
        env_str.clone(),
    ])
    .expect("auth token");
    let raw_tok = tok_res["token"].as_str().expect("plaintext token");
    assert!(raw_tok.starts_with("exert_tok_"));

    // 4. Positive `exert auth passwd gunawan --env MY_ADMIN_PHC --password-stdin --env-file <tmp>` via compiled binary
    let bin = env!("CARGO_BIN_EXE_exert");
    let mut child = Command::new(bin)
        .args([
            "auth",
            "passwd",
            "gunawan",
            "--env",
            "MY_ADMIN_PHC",
            "--password-stdin",
            "--env-file",
            &env_str,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn exert auth passwd");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"strong-passphrase-2026\n")
        .expect("write pw");
    let out = child.wait_with_output().expect("wait");
    assert!(
        out.status.success(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let out_json: Value = serde_json::from_slice(&out.stdout).expect("envelope json");
    assert_eq!(out_json["data"]["actor"], "gunawan");
    assert_eq!(out_json["data"]["env_key"], "MY_ADMIN_PHC");

    // Verify 0600 permissions & full round-trip load against a Canon referencing all 3 explicit env keys!
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&env_path).expect("stat").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    let canon_src = [
        json!({"kind":"meta","session_env":"MY_SESS"}).to_string(),
        json!({"kind":"acl","id":"role_admin","allow":["*"]}).to_string(),
        json!({"kind":"acl","id":"role_agent","allow":["mcp:*"]}).to_string(),
        json!({"kind":"actor","id":"gunawan","roles":["role_admin"],"kdf_env":"MY_ADMIN_PHC"})
            .to_string(),
        json!({"kind":"actor","id":"ci_bot","roles":["role_agent"],"token_env":"MY_BOT_SHA"})
            .to_string(),
    ]
    .join("\n");
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "cli_roundtrip.jsonl",
        root: ".",
        content: &canon_src,
    }])
    .expect("parse");
    canon.validate().expect("validate");
    let store = EnvStore::load_for_canon(&env_path, &canon).expect("load_for_canon");
    assert!(exert::serve::auth::verify_password(
        "strong-passphrase-2026",
        store.get("MY_ADMIN_PHC").expect("kdf")
    ));
    assert!(exert::serve::auth::verify_token(
        raw_tok,
        store.get("MY_BOT_SHA").expect("tok")
    ));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn positive_and_negative_admin_fs_sandbox_and_mode_bits() {
    use exert::serve::http::bind_http_listener;
    use exert::serve::http::serve_http_loop;
    use exert::serve::session::SessionHub;
    use serde_json::Value;
    use std::fs;
    use std::thread;

    let tmp = std::env::temp_dir().join(format!("exert_fs_sandbox_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("sub")).expect("mkdir sub");

    let canon_path = tmp.join(".exert.jsonl");
    fs::write(&canon_path, r#"{"kind":"meta","root":"."}"#).expect("write canon");
    fs::write(tmp.join("sub/hello.txt"), "hello").expect("write sub file");
    let secret_path = tmp.join("secret.key");
    fs::write(&secret_path, "top-secret").expect("write secret");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&secret_path, fs::Permissions::from_mode(0o600)).expect("chmod 600");
    }

    let hub = SessionHub::open(vec![canon_path.display().to_string()]).expect("open hub");
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind");
    let port = addr.port();
    thread::spawn(move || serve_http_loop(hub, listener));

    fn fs_http_get(port: u16, target: &str) -> (u16, String) {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let req = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).expect("write");
        let mut raw = String::new();
        s.read_to_string(&mut raw).expect("read");
        let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let code = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        (code, body.to_string())
    }

    let (st_root, body_root) = fs_http_get(port, "/admin/fs");
    assert_eq!(st_root, 200);
    let root_json: Value = serde_json::from_str(&body_root).expect("fs json");
    let entries = root_json["data"]["entries"].as_array().expect("entries");
    assert!(
        entries
            .iter()
            .any(|e| e["name"] == "sub" && e["is_dir"] == true)
    );
    #[cfg(unix)]
    {
        let sec = entries
            .iter()
            .find(|e| e["name"] == "secret.key")
            .expect("secret.key listed");
        assert_eq!(sec["mode"], "0600");
        assert_eq!(sec["readable"], false);
    }

    let (st_sub, body_sub) = fs_http_get(port, "/admin/fs?dir=sub");
    assert_eq!(st_sub, 200);
    let sub_json: Value = serde_json::from_str(&body_sub).expect("sub json");
    assert_eq!(sub_json["data"]["dir"], "sub");
    assert!(
        sub_json["data"]["entries"]
            .as_array()
            .expect("sub entries")
            .iter()
            .any(|e| e["name"] == "hello.txt" && e["size"] == 5)
    );

    let (st_up, body_up) = fs_http_get(port, "/admin/fs?dir=../etc");
    assert_eq!(st_up, 400);
    assert!(body_up.contains("E_FS_OUTSIDE_ROOT"));

    let (st_abs, body_abs) = fs_http_get(port, "/admin/fs?dir=/etc");
    assert_eq!(st_abs, 400);
    assert!(body_abs.contains("E_FS_OUTSIDE_ROOT"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn session_hub_run_ring_condvar_and_eviction() {
    let tmp = std::env::temp_dir().join(format!(
        "exert_run_ring_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir tmp");
    let canon_path = tmp.join(".exert.jsonl");
    std::fs::write(
        &canon_path,
        "{\"kind\":\"gate\",\"id\":\"g_one\",\"cmd\":[\"true\"]}\n",
    )
    .expect("write canon");

    let hub = exert::serve::session::SessionHub::open(vec![canon_path.display().to_string()])
        .expect("open hub");

    assert_eq!(hub.latest_run_seq(), 0);
    assert!(hub.run_events_since(0).is_empty());

    // 1. Timeout path when no event arrives yet
    hub.wait_run_events(0, std::time::Duration::from_millis(5));
    assert_eq!(hub.latest_run_seq(), 0);

    // 2. Cross-thread Condvar wakeup on Heartbeat push
    let hub_bg = std::sync::Arc::clone(&hub);
    let handle = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(15));
        hub_bg.push_run_event(&exert::runner::RunEvent::Heartbeat {
            elapsed_ms: 15,
            done: 0,
            total: Some(1),
            active: Vec::new(),
            waiting: 1,
        });
    });

    let t0 = std::time::Instant::now();
    hub.wait_run_events(0, std::time::Duration::from_secs(2));
    assert!(
        t0.elapsed() < std::time::Duration::from_secs(1),
        "Condvar wakeup took too long: {:?}",
        t0.elapsed()
    );
    handle.join().expect("join bg pusher");

    assert_eq!(hub.latest_run_seq(), 1);
    let evs = hub.run_events_since(0);
    assert_eq!(evs.len(), 1);
    assert!(evs[0].1.contains(r#""kind":"heartbeat""#));

    // 3. Immediate fast-path return when ring is already ahead of after_seq
    hub.wait_run_events(0, std::time::Duration::from_secs(2));

    // 4. Bounded eviction beyond MAX_SSE_REPLAY (256)
    for _ in 0..270 {
        hub.push_run_event(&exert::runner::RunEvent::RunStart {
            total: Some(1),
            max_workers: 1,
        });
    }
    assert_eq!(hub.latest_run_seq(), 271);
    let retained = hub.run_events_since(0);
    assert_eq!(retained.len(), 256);
    assert_eq!(retained[0].0, 16);
    assert_eq!(retained[255].0, 271);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn positive_and_negative_mcp_explicit_env_file_fails_closed() {
    use exert::serve::auth::generate_agent_token;
    use exert::serve::env_store::upsert_env_file;

    fn post_mcp(addr: std::net::SocketAddr, auth: Option<&str>, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(addr).expect("connect");
        let mut req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(hdr) = auth {
            req.push_str(&format!("Authorization: {hdr}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        s.write_all(req.as_bytes()).expect("write");
        let mut raw = String::new();
        s.read_to_string(&mut raw).expect("read");
        let (head, resp_body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let code = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        (code, resp_body.to_string())
    }

    // 1. Explicit --env-file with zero canon actors must fail closed at startup (never silently drop to anonymous).
    let (dir_empty, file_empty) = temp_canon(
        "explicit_env_empty",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n",
    );
    let env_empty = dir_empty.join("custom.env");
    upsert_env_file(&env_empty, "UNUSED_KEY", "value").expect("write env");
    let err = match SessionHub::open_with_env(
        vec![file_empty.display().to_string()],
        Some(env_empty.clone()),
    ) {
        Ok(_) => panic!("expected E_AUTH_INIT when --env-file is supplied with zero actors"),
        Err(errs) => errs,
    };
    assert!(
        err.iter().any(|e| e.code == "E_AUTH_INIT"),
        "expected E_AUTH_INIT, got {err:?}"
    );
    let _ = fs::remove_dir_all(&dir_empty);

    // 2. Explicit --env-file with active actor enforces 401 E_UNAUTHENTICATED on unauthenticated/bad POST /mcp, 200 on valid Bearer.
    let (dir_sec, file_sec) = temp_canon(
        "explicit_env_sec",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n\
         {\"kind\":\"acl\",\"id\":\"r_agent\",\"allow\":[\"mcp:*\"]}\n\
         {\"kind\":\"actor\",\"id\":\"bot\",\"roles\":[\"r_agent\"],\"token_env\":\"EXERT_TEST_BOT_SHA\"}\n",
    );
    let (tok, sha) = generate_agent_token();
    let env_sec = dir_sec.join("custom.env");
    upsert_env_file(&env_sec, "EXERT_TEST_BOT_SHA", &sha).expect("write token");

    let hub_sec =
        SessionHub::open_with_env(vec![file_sec.display().to_string()], Some(env_sec.clone()))
            .expect("open explicit env hub");
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind explicit env");
    thread::spawn(move || serve_http_loop(hub_sec, listener));

    let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let call_req = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"exert_check","arguments":{"targets":["g1"]}}}"#;

    for body in [init_req, call_req] {
        let (code, resp) = post_mcp(addr, None, body);
        assert_eq!(code, 401, "unauthenticated POST /mcp must return 401");
        assert!(
            resp.contains("E_UNAUTHENTICATED"),
            "expected E_UNAUTHENTICATED, got {resp}"
        );

        let (bad_code, bad_resp) = post_mcp(addr, Some("Bearer exert_tok_invalid"), body);
        assert_eq!(bad_code, 401, "invalid bearer POST /mcp must return 401");
        assert!(
            bad_resp.contains("E_UNAUTHENTICATED"),
            "expected E_UNAUTHENTICATED, got {bad_resp}"
        );
    }

    let bearer = format!("Bearer {tok}");
    let (ok_init, init_resp) = post_mcp(addr, Some(&bearer), init_req);
    assert_eq!(ok_init, 200);
    assert!(init_resp.contains("protocolVersion"));

    let (ok_call, call_resp) = post_mcp(addr, Some(&bearer), call_req);
    assert_eq!(ok_call, 200);
    assert!(call_resp.contains("\"isError\":false"));

    // 3. Anonymous loopback server still rejects explicit invalid Authorization header with 401.
    let (dir_anon, file_anon) = temp_canon(
        "anon_bad_bearer",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n",
    );
    let anon_hub = SessionHub::open(vec![file_anon.display().to_string()]).expect("open anon");
    let (anon_listener, anon_addr) = bind_http_listener(Some(0)).expect("bind anon");
    thread::spawn(move || serve_http_loop(anon_hub, anon_listener));

    let (anon_unauth, _) = post_mcp(anon_addr, None, init_req);
    assert_eq!(anon_unauth, 200);
    let (anon_bad, anon_bad_resp) = post_mcp(anon_addr, Some("Bearer bogus"), init_req);
    assert_eq!(anon_bad, 401);
    assert!(anon_bad_resp.contains("E_UNAUTHENTICATED"));

    let _ = fs::remove_dir_all(&dir_sec);
    let _ = fs::remove_dir_all(&dir_anon);
}

fn parse_tool_envelope(resp: &serde_json::Value) -> serde_json::Value {
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .expect("content[0].text string");
    serde_json::from_str(text).expect("valid JSON envelope in content[0].text")
}

#[test]
fn positive_mcp_tool_result_does_not_duplicate_full_json_payload() {
    let (dir, file) = temp_canon(
        "no_dup_payload",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"],\"desc\":\"alpha gate\"}\n\
         {\"kind\":\"gate\",\"id\":\"g2\",\"cmd\":[\"true\"],\"desc\":\"beta gate\"}\n\
         {\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"draft\",\"on\":\"go\",\"to\":\"done\",\"gates\":[\"g1\",\"g2\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    let cases = [
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"exert_query","arguments":{"query":"gate"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"exert_check","arguments":{"targets":["g1","g2"]}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"exert_probe","arguments":{"state":"draft"}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"exert_step","arguments":{"state":"draft","event":"go","dry_run":true}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"exert_probe","arguments":{}}}),
    ];

    for req in cases {
        let resp = dispatch_rpc(&hub, "s1", &req).response.expect("response");
        let res = &resp["result"];
        assert!(
            res.get("structuredContent").is_none(),
            "must omit structuredContent when outputSchema is absent to avoid 2x wire payload: {res}"
        );
        let content = res["content"].as_array().expect("content array");
        assert_eq!(content.len(), 1, "expected single content block: {res}");
        assert_eq!(content[0]["type"], "text");

        let text = content[0]["text"].as_str().expect("content text");
        assert!(!text.is_empty());
        assert!(
            !text.contains('\n'),
            "compact JSON payload must be single-line: {text:?}"
        );
        let env: serde_json::Value =
            serde_json::from_str(text).expect("content text must be valid JSON");
        assert!(
            env.get("data").is_some() || env.get("errors").is_some(),
            "expected Envelope object in content[0].text: {env}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_and_negative_mcp_canonical_tool_names_and_rbac() {
    use exert::canon::{Canon, SourceDoc, is_valid_record_id};
    use exert::serve::auth::generate_agent_token;
    use exert::serve::env_store::upsert_env_file;
    use exert::serve::mcp_rpc::dispatch_rpc_as;

    // 0. Negative: dotted canon ID fails loudly at parse time (zero silent MCP aliasing)
    let bad = Canon::parse_sources(&[SourceDoc {
        name: "bad.jsonl",
        root: ".",
        content: "{\"kind\":\"tool\",\"id\":\"x03.size\",\"cmd\":[\"true\"]}\n",
    }])
    .expect_err("dotted tool id must fail loudly");
    assert_eq!(bad[0].code, "E_SCHEMA_ID");

    let (dir, file) = temp_canon(
        "canonical_tools",
        "{\"kind\":\"tool\",\"id\":\"x03_size\",\"cmd\":[\"echo\",\"sized\"]}\n\
         {\"kind\":\"tool\",\"id\":\"x04-web_cdp\",\"cmd\":[\"echo\",\"cdp\"]}\n\
         {\"kind\":\"acl\",\"id\":\"r_bot\",\"allow\":[\"mcp:call:exert_query\",\"mcp:call:x03_size\"]}\n\
         {\"kind\":\"acl\",\"id\":\"r_ro\",\"allow\":[\"mcp:call:exert_query\"]}\n\
         {\"kind\":\"actor\",\"id\":\"bot\",\"roles\":[\"r_bot\"],\"token_env\":\"EXERT_T_BOT\"}\n\
         {\"kind\":\"actor\",\"id\":\"ro\",\"roles\":[\"r_ro\"],\"token_env\":\"EXERT_T_RO\"}\n",
    );
    let (_, sha_bot) = generate_agent_token();
    let (_, sha_ro) = generate_agent_token();
    let env_path = dir.join(".exert.env");
    upsert_env_file(&env_path, "EXERT_T_BOT", &sha_bot).expect("bot env");
    upsert_env_file(&env_path, "EXERT_T_RO", &sha_ro).expect("ro env");

    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    // 1. tools/list exports verbatim canonical names matching ^[a-zA-Z][a-zA-Z0-9_-]{0,31}$
    let list_resp = dispatch_rpc_as(
        &hub,
        "s1",
        Some("bot"),
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
    )
    .response
    .expect("tools/list");
    let names: Vec<&str> = list_resp["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        names.contains(&"x03_size"),
        "expected x03_size in {names:?}"
    );
    assert!(
        !names.contains(&"x04-web_cdp"),
        "RBAC must filter x04-web_cdp: {names:?}"
    );
    for n in &names {
        assert!(is_valid_record_id(n), "invalid MCP tool name exported: {n}");
    }

    // 2. Canonical tool executes verbatim with identical ID in tools/list, tools/call, and result
    let call_ok = dispatch_rpc_as(
        &hub,
        "s1",
        Some("bot"),
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"x03_size","arguments":{}}}),
    )
    .response
    .expect("call x03_size");
    assert_eq!(call_ok["result"]["isError"], false, "{call_ok}");
    let env_ok = parse_tool_envelope(&call_ok);
    assert!(
        env_ok["data"]["passed"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == "x03_size")),
        "expected x03_size in passed: {env_ok}"
    );

    // 3. Negative: unauthorized actor fails closed with E_FORBIDDEN
    let call_denied = dispatch_rpc_as(
        &hub,
        "s1",
        Some("ro"),
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"x03_size","arguments":{}}}),
    )
    .response
    .expect("denied x03_size");
    assert_eq!(call_denied["result"]["isError"], true);
    let env_err = parse_tool_envelope(&call_denied);
    assert_eq!(env_err["errors"][0]["code"], "E_FORBIDDEN");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_and_negative_mcp_standalone_sse_stream_priming_push_and_close() {
    use std::io::{BufRead, BufReader};
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    let (dir, file) = temp_canon(
        "mcp_sse_live",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind");
    let hub_srv = Arc::clone(&hub);
    thread::spawn(move || serve_http_loop(hub_srv, listener));

    fn read_sse_frame(reader: &mut BufReader<TcpStream>) -> String {
        let mut frame = String::new();
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).expect("read sse line");
            if n == 0 {
                break;
            }
            if line == "\n" || line == "\r\n" {
                break;
            }
            frame.push_str(&line);
        }
        frame
    }

    let mut s = TcpStream::connect(addr).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(3)))
        .expect("timeout");
    s.write_all(
        b"GET /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAccept: text/event-stream\r\nMcp-Session-Id: sess-live-1\r\n\r\n",
    )
    .expect("write GET /mcp");

    let mut reader = BufReader::new(s);
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).expect("read header");
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
        headers.push_str(&line);
    }
    assert!(headers.starts_with("HTTP/1.1 200 OK"), "headers: {headers}");
    assert!(headers.contains("Content-Type: text/event-stream"));
    assert!(headers.contains("Mcp-Session-Id: sess-live-1"));

    // 1. Immediate MCP 2025-11-25 priming event advances Last-Event-ID while keeping stream open
    let priming = read_sse_frame(&mut reader);
    assert!(priming.contains("id: "), "expected priming id: {priming:?}");
    assert!(
        priming.contains("retry: 1000"),
        "expected retry hint: {priming:?}"
    );
    assert!(
        priming.contains("data:"),
        "expected empty priming data line: {priming:?}"
    );
    assert_eq!(hub.active_sse.load(Ordering::Relaxed), 1);

    // 2. Live push wakes the waiting stream immediately
    hub.push_sse_event(
        json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }).to_string(),
    );
    let pushed = read_sse_frame(&mut reader);
    assert!(pushed.contains("event: message"), "pushed: {pushed:?}");
    assert!(
        pushed.contains("notifications/tools/list_changed"),
        "pushed: {pushed:?}"
    );

    // 3. DELETE /mcp terminates the session and closes the open GET /mcp stream cleanly
    let mut del = TcpStream::connect(addr).expect("connect delete");
    del.write_all(
        b"DELETE /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nMcp-Session-Id: sess-live-1\r\n\r\n",
    )
    .expect("write delete");
    let mut del_resp = String::new();
    del.read_to_string(&mut del_resp).expect("read delete");
    assert!(del_resp.starts_with("HTTP/1.1 200 OK"), "del: {del_resp}");

    let mut trailing = String::new();
    let eof_bytes = reader.read_to_string(&mut trailing).expect("read eof");
    assert_eq!(eof_bytes, 0, "stream should close cleanly on DELETE");
    drop(reader);

    for _ in 0..30 {
        if hub.active_sse.load(Ordering::Relaxed) == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(hub.active_sse.load(Ordering::Relaxed), 0);

    // 4. Negative: reusing a terminated Mcp-Session-Id returns 404 E_SESSION_CLOSED
    let mut reuse = TcpStream::connect(addr).expect("connect reuse");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{}}"#;
    reuse
        .write_all(
            format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nMcp-Session-Id: sess-live-1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .expect("write reuse");
    let mut reuse_resp = String::new();
    reuse.read_to_string(&mut reuse_resp).expect("read reuse");
    assert!(
        reuse_resp.starts_with("HTTP/1.1 404 Not Found"),
        "reuse: {reuse_resp}"
    );
    assert!(reuse_resp.contains("E_SESSION_CLOSED"));

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn positive_mcp_traceparent_propagation_via_meta() {
    let body = format!(
        "{}\n",
        json!({
            "kind": "gate",
            "id": "tp_gate",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
        }),
    );
    let (dir, file) = temp_canon("traceparent_meta", &body);
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    let trace_id = "11111111111111111111111111111111";
    let parent_span = "2222222222222222";
    let inbound_tp = format!("00-{trace_id}-{parent_span}-01");

    let out = dispatch_rpc(
        &hub,
        "s_tp",
        &json!({
            "jsonrpc": "2.0",
            "id": 42,
            "method": "tools/call",
            "params": {
                "name": "exert_check",
                "arguments": { "targets": ["tp_gate"] },
                "_meta": { "traceparent": inbound_tp }
            }
        }),
    );
    let resp = out.response.expect("rpc response");
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .expect("content[0].text");
    let env: serde_json::Value = serde_json::from_str(text).expect("envelope json");
    let sub_tp = env["data"]["results"]["tp_gate"]["tp"]
        .as_str()
        .expect("subprocess TRACEPARENT");

    let snap = hub.otel.snapshot_json(32);
    let spans = snap["spans"].as_array().expect("spans");
    let tool_span = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("mcp.tool.exert_check"))
        .expect("mcp.tool.exert_check span");
    let node_span = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("exec.node.tp_gate"))
        .expect("exec.node.tp_gate span");

    let tool_sid = tool_span["span_id"].as_str().expect("tool span_id");
    let node_sid = node_span["span_id"].as_str().expect("node span_id");
    assert_eq!(tool_span["trace_id"].as_str(), Some(trace_id));
    assert_eq!(tool_span["parent_span_id"].as_str(), Some(parent_span));
    assert_eq!(node_span["trace_id"].as_str(), Some(trace_id));
    assert_eq!(node_span["parent_span_id"].as_str(), Some(tool_sid));
    assert_eq!(sub_tp, format!("00-{trace_id}-{node_sid}-01"));

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn positive_and_negative_mcp_http_traceparent_header_propagation() {
    use exert::otel::parse_traceparent;

    let body = format!(
        "{}\n{}\n",
        json!({
            "kind": "gate",
            "id": "tp_http",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
        }),
        json!({
            "kind": "gate",
            "id": "tp_fallback",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
        }),
    );
    let (dir, file) = temp_canon("traceparent_http", &body);
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open hub");

    let (listener, addr) = bind_http_listener(Some(0)).expect("bind ephemeral");
    let hub_srv = Arc::clone(&hub);
    thread::spawn(move || serve_http_loop(hub_srv, listener));

    fn post_mcp(
        addr: std::net::SocketAddr,
        traceparent_hdr: &str,
        payload: &serde_json::Value,
    ) -> String {
        let req_body = serde_json::to_string(payload).unwrap();
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nTraceparent: {traceparent_hdr}\r\nContent-Length: {}\r\n\r\n{req_body}",
            req_body.len()
        );
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    // 1. Valid HTTP Traceparent header correlates spans and overrides _meta.traceparent
    let trace_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let parent_span = "bbbbbbbbbbbbbbbb";
    let hdr_tp = format!("00-{trace_id}-{parent_span}-01");
    let raw_ok = post_mcp(
        addr,
        &hdr_tp,
        &json!({
            "jsonrpc": "2.0",
            "id": 101,
            "method": "tools/call",
            "params": {
                "name": "exert_check",
                "arguments": { "targets": ["tp_http"] },
                "_meta": { "traceparent": "00-99999999999999999999999999999999-8888888888888888-01" }
            }
        }),
    );
    assert!(raw_ok.starts_with("HTTP/1.1 200 OK"), "got: {raw_ok}");
    let (_, ok_body) = raw_ok.split_once("\r\n\r\n").expect("http body");
    let rpc_ok: serde_json::Value = serde_json::from_str(ok_body).expect("rpc json");
    let env_ok: serde_json::Value =
        serde_json::from_str(rpc_ok["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let sub_tp_ok = env_ok["data"]["results"]["tp_http"]["tp"].as_str().unwrap();

    // 2. Malformed HTTP Traceparent header falls back cleanly to a fresh root trace
    let raw_fb = post_mcp(
        addr,
        "not-a-valid-traceparent",
        &json!({
            "jsonrpc": "2.0",
            "id": 102,
            "method": "tools/call",
            "params": {
                "name": "exert_check",
                "arguments": { "targets": ["tp_fallback"] }
            }
        }),
    );
    assert!(raw_fb.starts_with("HTTP/1.1 200 OK"), "got: {raw_fb}");
    let (_, fb_body) = raw_fb.split_once("\r\n\r\n").expect("http body");
    let rpc_fb: serde_json::Value = serde_json::from_str(fb_body).expect("rpc json");
    let env_fb: serde_json::Value =
        serde_json::from_str(rpc_fb["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let sub_tp_fb = env_fb["data"]["results"]["tp_fallback"]["tp"]
        .as_str()
        .unwrap();

    let snap = hub.otel.snapshot_json(32);
    let spans = snap["spans"].as_array().expect("spans");

    // Verify valid HTTP header chain: parent_span -> mcp.tool.exert_check -> exec.node.tp_http -> subprocess
    let node_ok = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("exec.node.tp_http"))
        .expect("exec.node.tp_http span");
    let node_ok_sid = node_ok["span_id"].as_str().unwrap();
    let tool_ok_sid = node_ok["parent_span_id"].as_str().unwrap();
    let tool_ok = spans
        .iter()
        .find(|s| s["span_id"].as_str() == Some(tool_ok_sid))
        .expect("parent mcp.tool span for tp_http");
    assert_eq!(tool_ok["name"].as_str(), Some("mcp.tool.exert_check"));
    assert_eq!(tool_ok["trace_id"].as_str(), Some(trace_id));
    assert_eq!(tool_ok["parent_span_id"].as_str(), Some(parent_span));
    assert_eq!(node_ok["trace_id"].as_str(), Some(trace_id));
    assert_eq!(sub_tp_ok, format!("00-{trace_id}-{node_ok_sid}-01"));

    // Verify malformed header fallback: None -> fresh root mcp.tool -> exec.node.tp_fallback -> subprocess
    let fb_ctx = parse_traceparent(sub_tp_fb).expect("fallback subprocess gets valid TRACEPARENT");
    assert_ne!(fb_ctx.trace_id, trace_id);
    let node_fb = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("exec.node.tp_fallback"))
        .expect("exec.node.tp_fallback span");
    let tool_fb_sid = node_fb["parent_span_id"].as_str().unwrap();
    let tool_fb = spans
        .iter()
        .find(|s| s["span_id"].as_str() == Some(tool_fb_sid))
        .expect("parent mcp.tool span for tp_fallback");
    assert_eq!(tool_fb["name"].as_str(), Some("mcp.tool.exert_check"));
    assert!(tool_fb["parent_span_id"].is_null());
    assert_eq!(node_fb["trace_id"].as_str(), Some(fb_ctx.trace_id.as_str()));
    assert_eq!(node_fb["span_id"].as_str(), Some(fb_ctx.span_id.as_str()));

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(all(feature = "cli", unix))]
#[test]
fn positive_cross_transport_parity_lite_cli_and_http_mcp() {
    use exert::canon::{Canon, SourceDoc};
    use exert::fsa::Session;
    use exert::model::Envelope;
    use exert::runner::run_session;
    use std::collections::BTreeMap;
    use std::process::Command;

    let dir = std::env::temp_dir().join(format!("exert_parity_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let base_path = dir.join("base.jsonl");
    let patch_path = dir.join("patch.jsonl");
    let bad_path = dir.join("bad_kind.jsonl");

    let base_src = format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
        json!({"kind": "meta", "root": "."}),
        json!({"kind": "fact", "id": "tier", "default": "free"}),
        json!({"kind": "fact", "id": "absent_fact"}),
        json!({"kind": "gate", "id": "g_pass", "enabled": false, "on_disabled": "pass", "cmd": ["false"]}),
        json!({"kind": "gate", "id": "g_reject", "enabled": false, "on_disabled": "reject", "cmd": ["true"]}),
        json!({"kind": "gate", "id": "g_missing", "cmd": ["echo", "$absent_fact"]}),
        json!({"kind": "tool", "id": "t_tier", "cmd": ["sh", "-c", r#"printf '{"tier":"%s"}' "$1""#, "_", "$tier"]}),
        json!({"kind": "edge", "id": "e_waived", "from": "s0", "on": "go_waived", "to": "s_waived", "gates": ["g_pass"], "effects": ["t_tier"]}),
        json!({"kind": "edge", "id": "e_blocked", "from": "s0", "on": "go_blocked", "to": "s_blocked", "gates": ["g_reject"], "effects": []}),
        json!({"kind": "edge", "id": "e_missing", "from": "s0", "on": "go_missing", "to": "s_missing", "gates": ["g_missing"], "effects": []}),
    );
    let patch_src = format!(
        "{}\n",
        json!({"kind": "fact", "id": "tier", "override": true, "default": "pro"}),
    );
    let bad_src = format!(
        "{}\n",
        json!({"kind": "gate", "id": "tier", "override": true, "cmd": ["true"]}),
    );
    fs::write(&base_path, &base_src).unwrap();
    fs::write(&patch_path, &patch_src).unwrap();
    fs::write(&bad_path, &bad_src).unwrap();

    // A. Cross-kind override fails identically with E_OVERLAY_KIND in lite, CLI, and SessionHub
    let lite_bad = Canon::parse_sources(&[
        SourceDoc {
            name: "base.jsonl",
            root: ".",
            content: &base_src,
        },
        SourceDoc {
            name: "bad_kind.jsonl",
            root: ".",
            content: &bad_src,
        },
    ])
    .expect_err("lite rejects cross-kind override");
    assert_eq!(lite_bad[0].code, "E_OVERLAY_KIND");

    let cli_bad = Command::new(env!("CARGO_BIN_EXE_exert"))
        .args([
            "-f",
            &base_path.display().to_string(),
            "-f",
            &bad_path.display().to_string(),
            "-n",
        ])
        .output()
        .expect("cli bad");
    assert!(!cli_bad.status.success());
    let cli_bad_json: serde_json::Value = serde_json::from_slice(&cli_bad.stdout).unwrap();
    assert_eq!(
        cli_bad_json["errors"][0]["code"].as_str(),
        Some("E_OVERLAY_KIND")
    );

    let hub_bad = SessionHub::open(vec![
        base_path.display().to_string(),
        bad_path.display().to_string(),
    ])
    .err()
    .expect("SessionHub rejects cross-kind override");
    assert_eq!(hub_bad[0].code, "E_OVERLAY_KIND");

    // B. Valid multi-file overlay runs identically across lite, CLI, and HTTP POST /mcp
    let canon = Canon::parse_sources(&[
        SourceDoc {
            name: "base.jsonl",
            root: ".",
            content: &base_src,
        },
        SourceDoc {
            name: "patch.jsonl",
            root: ".",
            content: &patch_src,
        },
    ])
    .expect("valid overlay");
    let hub = SessionHub::open(vec![
        base_path.display().to_string(),
        patch_path.display().to_string(),
    ])
    .expect("open parity hub");
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind parity http");
    let hub_srv = Arc::clone(&hub);
    thread::spawn(move || serve_http_loop(hub_srv, listener));

    let post_mcp_step = |event: &str| -> serde_json::Value {
        let req_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "exert_step",
                "arguments": { "state": "s0", "event": event }
            }
        })
        .to_string();
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{req_body}",
            req_body.len()
        );
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        let (_, body) = resp.split_once("\r\n\r\n").expect("http body");
        let rpc: serde_json::Value = serde_json::from_str(body).unwrap();
        serde_json::from_str(rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };

    let cli_step = |event: &str| -> serde_json::Value {
        let out = Command::new(env!("CARGO_BIN_EXE_exert"))
            .args([
                "-f",
                &base_path.display().to_string(),
                "-f",
                &patch_path.display().to_string(),
                "-s",
                "s0",
                "-e",
                event,
            ])
            .output()
            .expect("cli step");
        serde_json::from_slice(&out.stdout).expect("cli step json")
    };

    // 1. Waived gate + overridden fact default -> identical transition to s_waived with tier == "pro"
    let lite_waived = serde_json::to_value(run_session(Session::step(
        canon.clone(),
        "s0".into(),
        "go_waived".into(),
        BTreeMap::new(),
        false,
    )))
    .unwrap();
    let cli_waived = cli_step("go_waived");
    let mcp_waived = post_mcp_step("go_waived");
    for env in [&lite_waived, &cli_waived, &mcp_waived] {
        assert_eq!(env["data"]["to"].as_str(), Some("s_waived"));
        assert_eq!(env["data"]["waived"], json!(["g_pass"]));
        assert_eq!(
            env["data"]["effects"]["t_tier"]["tier"].as_str(),
            Some("pro")
        );
    }

    // 2. DisabledReject -> E_NODE_DISABLED across all three
    let lite_blocked = run_session(Session::step(
        canon.clone(),
        "s0".into(),
        "go_blocked".into(),
        BTreeMap::new(),
        false,
    ));
    let cli_blocked = cli_step("go_blocked");
    let mcp_blocked = post_mcp_step("go_blocked");
    match lite_blocked {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_NODE_DISABLED"),
        other => panic!("expected E_NODE_DISABLED, got {other:?}"),
    }
    assert_eq!(
        cli_blocked["errors"][0]["code"].as_str(),
        Some("E_NODE_DISABLED")
    );
    assert_eq!(
        mcp_blocked["errors"][0]["code"].as_str(),
        Some("E_NODE_DISABLED")
    );

    // 3. Missing fact -> E_FACT_MISSING across all three
    let lite_missing = run_session(Session::step(
        canon,
        "s0".into(),
        "go_missing".into(),
        BTreeMap::new(),
        false,
    ));
    let cli_missing = cli_step("go_missing");
    let mcp_missing = post_mcp_step("go_missing");
    match lite_missing {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_FACT_MISSING"),
        other => panic!("expected E_FACT_MISSING, got {other:?}"),
    }
    assert_eq!(
        cli_missing["errors"][0]["code"].as_str(),
        Some("E_FACT_MISSING")
    );
    assert_eq!(
        mcp_missing["errors"][0]["code"].as_str(),
        Some("E_FACT_MISSING")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(all(feature = "cli", unix))]
#[test]
fn positive_mcp_stdio_pipe_propagates_meta_traceparent() {
    use exert::otel::OtelHub;
    use std::process::{Command, Stdio};

    let body = format!(
        "{}\n",
        json!({
            "kind": "gate",
            "id": "tp_stdio",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
        }),
    );
    let (dir, file) = temp_canon("stdio_traceparent", &body);
    let otel_path = dir.join("stdio_otel.ndjson");

    let trace_id = "33333333333333333333333333333333";
    let parent_span = "4444444444444444";
    let inbound_tp = format!("00-{trace_id}-{parent_span}-01");

    let mut child = Command::new(env!("CARGO_BIN_EXE_exert"))
        .args(["serve", "--stdio", "-f", &file.display().to_string()])
        .env("EXERT_OTEL_FILE", &otel_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn serve --stdio");

    {
        let mut stdin = child.stdin.take().expect("stdin");
        let req1 = json!({"jsonrpc":"2.0","id":1,"method":"initialize"});
        let req2 = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "exert_check",
                "arguments": { "targets": ["tp_stdio"] },
                "_meta": { "traceparent": inbound_tp }
            }
        });
        writeln!(stdin, "{req1}").unwrap();
        writeln!(stdin, "{req2}").unwrap();
    }

    let out = child.wait_with_output().expect("stdio output");
    assert!(
        out.status.success(),
        "stdio serve failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("rpc line json"))
        .collect();
    assert_eq!(
        lines.len(),
        2,
        "expected 2 json-rpc responses, got: {stdout}"
    );
    let env: serde_json::Value =
        serde_json::from_str(lines[1]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let sub_tp = env["data"]["results"]["tp_stdio"]["tp"]
        .as_str()
        .expect("subprocess TRACEPARENT");

    let hydrated = OtelHub::local(64, Some(otel_path));
    let snap = hydrated.snapshot_json(32);
    let spans = snap["spans"].as_array().expect("spans");
    let tool_span = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("mcp.tool.exert_check"))
        .expect("mcp.tool.exert_check span");
    let node_span = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("exec.node.tp_stdio"))
        .expect("exec.node.tp_stdio span");

    let tool_sid = tool_span["span_id"].as_str().unwrap();
    let node_sid = node_span["span_id"].as_str().unwrap();
    assert_eq!(tool_span["trace_id"].as_str(), Some(trace_id));
    assert_eq!(tool_span["parent_span_id"].as_str(), Some(parent_span));
    assert_eq!(node_span["trace_id"].as_str(), Some(trace_id));
    assert_eq!(node_span["parent_span_id"].as_str(), Some(tool_sid));
    assert_eq!(sub_tp, format!("00-{trace_id}-{node_sid}-01"));

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(all(feature = "cli", unix))]
#[test]
fn positive_and_negative_cli_auth_to_serve_http_provisioning() {
    use std::io::{BufRead, BufReader};
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    let dir = std::env::temp_dir().join(format!("exert_prov_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let env_path = dir.join(".exert.env");
    let canon_path = dir.join(".exert.jsonl");
    let auth_path = dir.join(".exert.auth.jsonl");
    let bin = env!("CARGO_BIN_EXE_exert");

    // 1. Provision session secret + bot token via compiled `exert auth` CLI
    let sess_out = Command::new(bin)
        .args([
            "auth",
            "session",
            "--env",
            "PROV_SESS",
            "--env-file",
            &env_path.display().to_string(),
        ])
        .output()
        .expect("exert auth session");
    assert!(
        sess_out.status.success(),
        "auth session failed: {}",
        String::from_utf8_lossy(&sess_out.stdout)
    );

    let tok_out = Command::new(bin)
        .args([
            "auth",
            "token",
            "ci_bot",
            "--env",
            "PROV_BOT_SHA",
            "--env-file",
            &env_path.display().to_string(),
        ])
        .output()
        .expect("exert auth token");
    assert!(
        tok_out.status.success(),
        "auth token failed: {}",
        String::from_utf8_lossy(&tok_out.stdout)
    );
    let tok_json: serde_json::Value = serde_json::from_slice(&tok_out.stdout).expect("tok json");
    let raw_tok = tok_json["data"]["token"]
        .as_str()
        .expect("plaintext token")
        .to_string();
    assert!(raw_tok.starts_with("exert_tok_"));

    let canon_body = format!(
        "{}\n{}\n{}\n",
        json!({"kind": "meta", "root": "."}),
        json!({"kind": "gate", "id": "g_ok", "cmd": ["true"]}),
        json!({"kind": "edge", "id": "e_go", "from": "s0", "on": "go", "to": "s1", "gates": ["g_ok"], "effects": []}),
    );
    let auth_body = format!(
        "{}\n{}\n{}\n",
        json!({"kind": "meta", "session_env": "PROV_SESS"}),
        json!({"kind": "acl", "id": "role_reader", "allow": ["mcp:rpc", "mcp:call:exert_query"]}),
        json!({"kind": "actor", "id": "ci_bot", "roles": ["role_reader"], "token_env": "PROV_BOT_SHA"}),
    );
    fs::write(&canon_path, canon_body).unwrap();
    fs::write(&auth_path, auth_body).unwrap();

    // 2. Negative: world-readable .exert.env (0644) must fail closed on startup
    fs::set_permissions(&env_path, fs::Permissions::from_mode(0o644)).unwrap();
    let bad_perm = Command::new(bin)
        .args([
            "serve",
            "--http",
            "-p",
            "0",
            "-f",
            &canon_path.display().to_string(),
            "-f",
            &auth_path.display().to_string(),
            "--env-file",
            &env_path.display().to_string(),
        ])
        .output()
        .expect("serve bad perms");
    assert!(
        !bad_perm.status.success(),
        "expected fail-closed startup on 0644 .exert.env"
    );
    let bad_out = format!(
        "{}{}",
        String::from_utf8_lossy(&bad_perm.stdout),
        String::from_utf8_lossy(&bad_perm.stderr)
    );
    assert!(
        bad_out.contains("0644") || bad_out.contains("chmod 0600"),
        "expected insecure mode diagnostic, got: {bad_out}"
    );

    // 3. Restore 0600 permissions and boot real `exert serve --http` on an ephemeral port
    fs::set_permissions(&env_path, fs::Permissions::from_mode(0o600)).unwrap();
    let mut srv = Command::new(bin)
        .args([
            "serve",
            "--http",
            "-p",
            "0",
            "-f",
            &canon_path.display().to_string(),
            "-f",
            &auth_path.display().to_string(),
            "--env-file",
            &env_path.display().to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn exert serve");

    let stderr = srv.stderr.take().expect("piped stderr");

    struct KillOnDrop(std::process::Child);
    impl Drop for KillOnDrop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut _guard = KillOnDrop(srv);

    let mut stderr_reader = BufReader::new(stderr);
    let mut line = String::new();
    let mut captured_stderr = String::new();
    let mut bound_addr: Option<std::net::SocketAddr> = None;
    loop {
        line.clear();
        let n = stderr_reader.read_line(&mut line).expect("read stderr");
        if n == 0 {
            break;
        }
        captured_stderr.push_str(&line);
        if let Some(rest) = line
            .trim()
            .strip_prefix("exert admin & mcp http listening on http://")
            && let Some(addr_str) = rest.strip_suffix("/admin")
        {
            bound_addr = Some(
                addr_str
                    .parse::<std::net::SocketAddr>()
                    .unwrap_or_else(|e| panic!("invalid listen addr '{addr_str}': {e}")),
            );
            break;
        }
    }
    let addr = bound_addr.unwrap_or_else(|| {
        let status = _guard.0.try_wait().ok().flatten();
        panic!("exert serve exited before listening (status={status:?}): {captured_stderr}");
    });
    let port = addr.port();
    thread::spawn(move || {
        let mut sink = std::io::sink();
        let _ = std::io::copy(&mut stderr_reader, &mut sink);
    });

    let post_mcp = |label: &str,
                    auth_hdr: Option<&str>,
                    payload: &serde_json::Value|
     -> (String, String) {
        let body = serde_json::to_string(payload).unwrap();
        let mut raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(h) = auth_hdr {
            raw.push_str(&format!("Authorization: Bearer {h}\r\n"));
        }
        raw.push_str("\r\n");
        raw.push_str(&body);
        let mut s =
            TcpStream::connect(addr).unwrap_or_else(|e| panic!("[{label}] connect {addr}: {e}"));
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(raw.as_bytes())
            .unwrap_or_else(|e| panic!("[{label}] write: {e}"));
        let mut resp = String::new();
        s.read_to_string(&mut resp)
            .unwrap_or_else(|e| panic!("[{label}] read: {e}"));
        let (head, b) = resp
            .split_once("\r\n\r\n")
            .unwrap_or_else(|| panic!("[{label}] malformed HTTP response: {resp:?}"));
        (head.to_string(), b.to_string())
    };

    // 4a. Unauthenticated POST /mcp -> 401 E_UNAUTHENTICATED
    let (h_unauth, b_unauth) = post_mcp(
        "4a_unauth",
        None,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
    );
    assert!(h_unauth.starts_with("HTTP/1.1 401"), "got: {h_unauth}");
    assert!(b_unauth.contains("E_UNAUTHENTICATED"), "got: {b_unauth}");

    // 4b. Wrong Bearer token -> 401
    let (h_bad, _) = post_mcp(
        "4b_bad_bearer",
        Some("exert_tok_wrong"),
        &json!({"jsonrpc":"2.0","id":2,"method":"initialize"}),
    );
    assert!(h_bad.starts_with("HTTP/1.1 401"), "got: {h_bad}");

    // 4c. Valid Bearer token -> allowed `exert_query` succeeds (200)
    let (h_ok, b_ok) = post_mcp(
        "4c_query_ok",
        Some(&raw_tok),
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "exert_query", "arguments": { "query": "g_ok" } }
        }),
    );
    assert!(h_ok.starts_with("HTTP/1.1 200 OK"), "got: {h_ok}");
    let rpc_ok: serde_json::Value = serde_json::from_str(&b_ok).unwrap();
    assert_ne!(rpc_ok["result"]["isError"].as_bool(), Some(true));
    let env_ok: serde_json::Value =
        serde_json::from_str(rpc_ok["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(
        env_ok["data"]["matches"]
            .as_array()
            .is_some_and(|m| !m.is_empty())
    );

    // 4d. Valid Bearer token -> disallowed `exert_step` rejected with E_FORBIDDEN
    let (h_forb, b_forb) = post_mcp(
        "4d_step_forbidden",
        Some(&raw_tok),
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "exert_step", "arguments": { "state": "s0", "event": "go" } }
        }),
    );
    assert!(h_forb.starts_with("HTTP/1.1 200 OK"), "got: {h_forb}");
    let rpc_forb: serde_json::Value = serde_json::from_str(&b_forb).unwrap();
    assert_eq!(rpc_forb["result"]["isError"].as_bool(), Some(true));
    assert!(
        rpc_forb["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("E_FORBIDDEN")
    );

    drop(_guard);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_and_negative_http_loopback_origin_validation() {
    let (dir, file) = temp_canon(
        "origin_validation",
        "{\"kind\":\"gate\",\"id\":\"g1\",\"cmd\":[\"true\"]}\n",
    );
    let hub = SessionHub::open(vec![file.display().to_string()]).expect("open origin hub");
    let (listener, addr) = bind_http_listener(Some(0)).expect("bind origin");
    thread::spawn(move || serve_http_loop(hub, listener));

    let post_with_origin = |origin: &str| -> (String, String) {
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut s = TcpStream::connect(addr).expect("connect");
        s.write_all(raw.as_bytes()).expect("write");
        let mut resp = String::new();
        s.read_to_string(&mut resp).expect("read");
        let (head, b) = resp.split_once("\r\n\r\n").expect("http split");
        (head.to_string(), b.to_string())
    };

    for valid in [
        "http://localhost",
        "http://localhost/",
        "http://localhost:7437",
        "http://127.0.0.1:7437",
        "https://127.0.0.1:8443",
        "http://[::1]",
        "http://[::1]:7437",
        "https://[::1]:8443",
        "HTTP://LOCALHOST:8080",
    ] {
        let (head, body) = post_with_origin(valid);
        assert!(
            head.starts_with("HTTP/1.1 200 OK"),
            "expected 200 for valid loopback origin '{valid}', got: {head} | {body}"
        );
    }

    for invalid in [
        "https://evil.example",
        "http://localhost.evil.com",
        "http://127.0.0.1.evil.com",
        "http://[::1].evil.com",
        "http://localhost@evil.com",
        "http://localhost?evil",
        "http://127.0.0.12",
        "http://localhost:99999",
        "http://localhost:+80",
        "http://localhost:0",
        "http://localhost:",
        "http://localhost:7437/path",
        "http://localhost//",
        "ftp://localhost",
    ] {
        let (head, body) = post_with_origin(invalid);
        assert!(
            head.starts_with("HTTP/1.1 403"),
            "expected 403 for spoofed origin '{invalid}', got: {head} | {body}"
        );
        assert!(
            body.contains("E_ORIGIN_DENIED"),
            "expected E_ORIGIN_DENIED for '{invalid}', got: {body}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
