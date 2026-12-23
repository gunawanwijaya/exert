use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_exert"))
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("exert_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir temp");
    dir
}

#[test]
fn positive_cli_help_and_version() {
    let h = bin().arg("--help").output().expect("help");
    assert!(h.status.success());
    assert!(String::from_utf8_lossy(&h.stdout).contains("Usage:"));

    let v = bin().arg("--version").output().expect("version");
    assert!(v.status.success());
    assert!(
        String::from_utf8_lossy(&v.stdout).contains(concat!("exert ", env!("CARGO_PKG_VERSION")))
    );
}

#[test]
fn negative_cli_flag_guards() {
    for args in [
        vec!["--unknown"],
        vec!["--dry-run"],
        vec!["-e", "submit"],
        vec!["-F", "INVALID"],
        vec!["-j", "notnum"],
        vec!["conv", "--bad-flag"],
        vec!["serve", "--bad-flag"],
    ] {
        let out = bin().args(args).output().expect("run");
        assert_eq!(out.status.code(), Some(2));
        let v: Value = serde_json::from_slice(&out.stdout).expect("json err");
        assert!(v["errors"].is_array());
    }
}

#[test]
fn positive_cli_folder_meta_root_validate_and_out_file() {
    let dir = temp_dir("folder");
    let rules = dir.join("rules");
    let app_a = dir.join("app_a");
    let app_b = dir.join("app_b");
    fs::create_dir_all(&rules).unwrap();
    fs::create_dir_all(&app_a).unwrap();
    fs::create_dir_all(&app_b).unwrap();
    fs::write(app_a.join("marker_a.txt"), "ok").unwrap();
    fs::write(app_b.join("marker_b.txt"), "ok").unwrap();

    fs::write(
        rules.join("a.jsonl"),
        "{\"kind\":\"meta\",\"root\":\"../app_a\"}\n{\"kind\":\"gate\",\"id\":\"a_has_file\",\"tags\":{\"speed\":\"fast\",\"stack\":[\"rust\"]},\"cmd\":[\"test\",\"-f\",\"marker_a.txt\"]}\n",
    )
    .unwrap();
    fs::write(
        rules.join("b.jsonl"),
        "{\"kind\":\"meta\",\"root\":\"../app_b\"}\n{\"kind\":\"gate\",\"id\":\"b_has_file\",\"tags\":{\"speed\":\"slow\",\"stack\":[\"web\"]},\"cmd\":[\"test\",\"-f\",\"marker_b.txt\"]}\n",
    )
    .unwrap();

    let val = bin().args(["-n", "-f"]).arg(&rules).output().unwrap();
    assert!(val.status.success());
    let vj: Value = serde_json::from_slice(&val.stdout).unwrap();
    assert_eq!(vj["data"]["gates"], 2);

    // Filtered run (-F speed=fast -j 2) executes only a_has_file
    let filtered = bin()
        .args(["-f"])
        .arg(&rules)
        .args(["-F", "speed=fast", "-j", "2"])
        .output()
        .unwrap();
    assert!(filtered.status.success());
    let fj: Value = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(fj["data"]["passed"], serde_json::json!(["a_has_file"]));

    // Full parallel run + write to -o
    let out_file = dir.join("report.json");
    let run = bin()
        .arg("-f")
        .arg(&rules)
        .args(["-j", "2", "-o"])
        .arg(&out_file)
        .output()
        .unwrap();
    assert!(run.status.success());
    let rep: Value = serde_json::from_str(&fs::read_to_string(&out_file).unwrap()).unwrap();
    assert_eq!(rep["data"]["passed"].as_array().unwrap().len(), 2);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_cli_stdin_explicit_and_git_hook_safe() {
    let dir = temp_dir("stdin_safe");
    let canon = dir.join("c.jsonl");
    fs::write(
        &canon,
        "{\"kind\":\"fact\",\"id\":\"val\",\"default\":\"ok\"}\n{\"kind\":\"gate\",\"id\":\"is_ok\",\"cmd\":[\"test\",\"$val\",\"=\",\"ok\"]}\n",
    )
    .unwrap();

    // Non-TTY git pre-push style stdin WITHOUT `-d -` must NOT fail trying to parse git refs as JSON
    let mut hook_child = bin()
        .arg("-f")
        .arg(&canon)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    hook_child
        .stdin
        .take()
        .unwrap()
        .write_all(b"refs/heads/main 012345 refs/heads/main 6789ab\n")
        .unwrap();
    let hook_out = hook_child.wait_with_output().unwrap();
    assert!(hook_out.status.success());

    // Explicit `-d -` reads NDJSON facts from stdin
    let mut explicit_child = bin()
        .arg("-f")
        .arg(&canon)
        .args(["-d", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    explicit_child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"val\":\"ok\"}\n{\"val\":\"bad\"}\n")
        .unwrap();
    let exp_out = explicit_child.wait_with_output().unwrap();
    assert_eq!(exp_out.status.code(), Some(1));
    let lines: Vec<&str> = std::str::from_utf8(&exp_out.stdout)
        .unwrap()
        .lines()
        .collect();
    assert_eq!(lines.len(), 2);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_cli_stdin_rules_and_batch_jsonl_facts() {
    let dir = temp_dir("batch");
    let canon = dir.join("c.jsonl");
    let batch = dir.join("facts.jsonl");
    fs::write(
        &canon,
        "{\"kind\":\"fact\",\"id\":\"val\"}\n{\"kind\":\"gate\",\"id\":\"is_ok\",\"cmd\":[\"test\",\"$val\",\"=\",\"ok\"]}\n",
    )
    .unwrap();
    fs::write(&batch, "{\"val\":\"ok\"}\n{\"val\":\"bad\"}\n").unwrap();

    let out = bin()
        .arg("-f")
        .arg(&canon)
        .arg("-d")
        .arg(&batch)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let lines: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(serde_json::from_str::<Value>(lines[0]).unwrap()["data"].is_object());
    assert!(serde_json::from_str::<Value>(lines[1]).unwrap()["errors"].is_array());

    let single = bin()
        .arg("-f")
        .arg(&canon)
        .args(["-d", "{\"val\":\"ok\"}"])
        .output()
        .unwrap();
    assert!(single.status.success());

    let mut child = bin()
        .args(["-f", "-", "-n"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"kind\":\"gate\",\"id\":\"g\",\"cmd\":[\"true\"]}\n")
        .unwrap();
    let piped = child.wait_with_output().unwrap();
    assert!(piped.status.success());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn positive_cli_fsa_probe_and_step() {
    let dir = temp_dir("fsa");
    let canon = dir.join("loan.jsonl");
    fs::write(
        &canon,
        "{\"kind\":\"fact\",\"id\":\"ok\",\"default\":\"yes\"}\n\
         {\"kind\":\"gate\",\"id\":\"chk\",\"cmd\":[\"test\",\"$ok\",\"=\",\"yes\"]}\n\
         {\"kind\":\"tool\",\"id\":\"eff\",\"cmd\":[\"echo\",\"paid\"]}\n\
         {\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"review\",\"on\":\"submit\",\"to\":\"done\",\"gates\":[\"chk\"],\"effects\":[\"eff\"]}\n",
    )
    .unwrap();

    let probe = bin()
        .arg("-f")
        .arg(&canon)
        .args(["-s", "review"])
        .output()
        .unwrap();
    assert!(probe.status.success());
    let pv: Value = serde_json::from_slice(&probe.stdout).unwrap();
    assert_eq!(pv["data"]["passable"][0]["edge"], "e1");

    let step = bin()
        .arg("-f")
        .arg(&canon)
        .args(["-s", "review", "-e", "submit", "--dry-run"])
        .output()
        .unwrap();
    assert!(step.status.success());
    let sv: Value = serde_json::from_slice(&step.stdout).unwrap();
    assert_eq!(sv["data"]["to"], "done");
    assert_eq!(sv["data"]["dry_run"], true);

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(feature = "conv")]
#[test]
fn positive_cli_conv_stdin_to_stdout_sorted() {
    let help = bin().args(["conv", "--help"]).output().expect("conv help");
    assert!(help.status.success());

    let mut child = bin()
        .args(["conv", "--to", "exert", "--sort"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"StartAt\":\"A\",\"States\":{\"A\":{\"Type\":\"Pass\",\"Next\":\"B\"},\"B\":{\"Type\":\"Succeed\"}}}")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("\"initial\":\"A\""));
    assert!(text.contains("\"to\":\"B\""));
}

#[cfg(feature = "conv")]
#[test]
fn positive_and_negative_cli_conv_file_and_flags() {
    let dir = temp_dir("conv_cli");
    let in_file = dir.join("in.json");
    let out_file = dir.join("out.jsonl");
    fs::write(
        &in_file,
        r#"{"StartAt":"A","States":{"A":{"Type":"Pass","Next":"B"},"B":{"Type":"Succeed"}}}"#,
    )
    .unwrap();

    let ok = bin()
        .args(["conv", "-f"])
        .arg(&in_file)
        .args(["--from", "asl", "--to", "exert", "-o"])
        .arg(&out_file)
        .output()
        .unwrap();
    assert!(ok.status.success());
    assert!(
        fs::read_to_string(&out_file)
            .unwrap()
            .contains("\"initial\":\"A\"")
    );

    for bad_args in [
        vec!["conv"],
        vec!["conv", "--from", "bogus", "--to", "exert"],
        vec!["conv", "--to", "bogus"],
        vec!["conv", "-f", "__no_such_file__", "--to", "exert"],
    ] {
        let res = bin().args(bad_args).output().unwrap();
        assert_eq!(res.status.code(), Some(2));
    }

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(feature = "mcp")]
#[test]
fn negative_cli_serve_arg_and_missing_file_guards() {
    for bad in [
        vec!["serve", "-p", "notaport"],
        vec!["serve", "-f"],
        vec!["serve", "--unknown"],
    ] {
        let out = bin().args(bad).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
    }

    let missing = bin()
        .args(["serve", "--stdio", "-f", "__exert_missing_canon__.jsonl"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn strict_cli_jobs_and_tag_limit_guards() {
    for bad in [vec!["-j", "33"], vec!["-j", "abc"], vec!["-j", "-1"]] {
        let out = bin().args(bad).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json err");
        assert_eq!(v["errors"][0]["code"], "E_JOBS");
        assert!(
            v["errors"][0]["hint"]
                .as_str()
                .is_some_and(|h| !h.is_empty())
        );
    }

    let dir = std::env::temp_dir().join(format!(
        "exert-cli-lim-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let canon = dir.join("lim.jsonl");
    std::fs::write(
        &canon,
        concat!(
            r#"{"kind":"gate","id":"s1","tags":{"speed":"slow"},"cmd":["sh","-c","printf '{\"data\":true}'"]}"#,
            "\n",
            r#"{"kind":"gate","id":"s2","tags":{"speed":"slow"},"cmd":["sh","-c","printf '{\"data\":true}'"]}"#,
            "\n",
        ),
    )
    .unwrap();
    let cpath = canon.to_str().unwrap();

    for bad_args in [
        vec!["-f", cpath, "--limit"],
        vec!["-f", cpath, "--limit", "speed=slow:0"],
        vec!["-f", cpath, "--limit", "speed=slow:33"],
        vec!["-f", cpath, "--limit", "speed:1"],
        vec![
            "-f",
            cpath,
            "--limit",
            "speed=slow:1",
            "--limit",
            "speed=slow:2",
        ],
        vec!["-f", cpath, "--limit", "speed=missing:1"],
    ] {
        let out = bin().args(bad_args.clone()).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "args={bad_args:?}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json err");
        assert_eq!(v["errors"][0]["code"], "E_TAG_LIMIT", "args={bad_args:?}");
        assert!(
            v["errors"][0]["hint"]
                .as_str()
                .is_some_and(|h| !h.is_empty()),
            "args={bad_args:?}"
        );
    }

    let ok_out = bin()
        .args(["-f", cpath, "-j", "0", "--limit", "speed=slow:1"])
        .output()
        .unwrap();
    assert_eq!(ok_out.status.code(), Some(0));
    let ok_v: serde_json::Value = serde_json::from_slice(&ok_out.stdout).expect("json ok");
    assert!(ok_v["data"]["elapsed_ms"].as_u64().is_some());
    assert!(ok_v["data"]["stage_total_ms"].as_u64().is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_progress_modes_and_ndjson_heartbeat() {
    let bad = bin().args(["--progress", "bogus"]).output().unwrap();
    assert_eq!(bad.status.code(), Some(2));
    let bad_v: serde_json::Value = serde_json::from_slice(&bad.stdout).expect("json err");
    assert_eq!(bad_v["errors"][0]["code"], "E_CLI");
    assert!(
        bad_v["errors"][0]["hint"]
            .as_str()
            .is_some_and(|h| !h.is_empty())
    );

    let bad_eq = bin().args(["--progress=nope"]).output().unwrap();
    assert_eq!(bad_eq.status.code(), Some(2));

    let dir = std::env::temp_dir().join(format!(
        "exert-cli-prog-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let canon = dir.join("prog.jsonl");
    std::fs::write(
        &canon,
        r#"{"kind":"gate","id":"slow","cmd":["sh","-c","sleep 2.25 && printf '{\"data\":true}'"]}"#,
    )
    .unwrap();
    let cpath = canon.to_str().unwrap();

    let out = bin()
        .args(["-f", cpath, "--progress=ndjson"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout_v: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("stdout must stay single JSON envelope");
    assert!(stdout_v["data"]["elapsed_ms"].as_u64().is_some());

    let stderr_txt = String::from_utf8_lossy(&out.stderr);
    let evs: Vec<serde_json::Value> = stderr_txt
        .lines()
        .map(|l| serde_json::from_str(l).expect("valid ndjson line"))
        .collect();
    assert!(evs.iter().any(|e| e["event"] == "run_start"));
    assert!(
        evs.iter()
            .any(|e| e["event"] == "node_start" && e["id"] == "slow")
    );
    assert!(evs.iter().any(|e| e["event"] == "heartbeat"));
    assert!(
        evs.iter()
            .any(|e| e["event"] == "node_done" && e["id"] == "slow" && e["ok"] == true)
    );
    assert!(
        evs.iter()
            .any(|e| e["event"] == "run_done" && e["ok"] == true)
    );

    let fast_canon = dir.join("fast.jsonl");
    std::fs::write(
        &fast_canon,
        r#"{"kind":"gate","id":"fast","cmd":["sh","-c","printf '{\"data\":true}'"]}"#,
    )
    .unwrap();
    let off = bin()
        .args(["-f", fast_canon.to_str().unwrap(), "--progress", "off"])
        .output()
        .unwrap();
    assert_eq!(off.status.code(), Some(0));
    assert!(
        off.stderr.is_empty(),
        "--progress off must keep stderr empty"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(all(feature = "otel", unix))]
#[test]
fn positive_cli_env_traceparent_persists_correlated_otel_span() {
    use exert::otel::{OtelHub, parse_traceparent};

    let dir = temp_dir("cli_traceparent");
    let canon_path = dir.join(".exert.jsonl");
    let otel_path = dir.join("otel.ndjson");
    let canon_body = format!(
        "{}\n",
        serde_json::json!({
            "kind": "gate",
            "id": "tp_cli",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
        })
    );
    fs::write(&canon_path, canon_body).expect("write canon");

    let trace_id = "4bf92f3577b34da6a3ce929d0e0e4736";
    let parent_span = "00f067aa0ba902b7";
    let inbound_tp = format!("00-{trace_id}-{parent_span}-01");

    let out = bin()
        .args(["-f", &canon_path.display().to_string()])
        .env("TRACEPARENT", &inbound_tp)
        .env("EXERT_OTEL_FILE", &otel_path)
        .output()
        .expect("run exert cli");
    assert!(
        out.status.success(),
        "cli failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout json");
    let sub_tp = v["data"]["results"]["tp_cli"]["tp"]
        .as_str()
        .expect("subprocess TRACEPARENT");
    let child_ctx = parse_traceparent(sub_tp).expect("valid child TRACEPARENT");
    assert_eq!(child_ctx.trace_id, trace_id);
    assert_ne!(child_ctx.span_id, parent_span);

    let hydrated = OtelHub::local(64, Some(otel_path.clone()));
    let snap = hydrated.snapshot_json(32);
    let spans = snap["spans"].as_array().expect("persisted spans");
    let node_span = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("exec.node.tp_cli"))
        .expect("persisted exec.node.tp_cli span");
    assert_eq!(node_span["trace_id"].as_str(), Some(trace_id));
    assert_eq!(node_span["parent_span_id"].as_str(), Some(parent_span));
    assert_eq!(
        node_span["span_id"].as_str(),
        Some(child_ctx.span_id.as_str())
    );

    let _ = fs::remove_dir_all(&dir);
}
