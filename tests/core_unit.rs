use exert::canon::{Canon, SourceDoc, stage_disabled_row};
use exert::fsa::Session;
use exert::model::{Envelope, ExertError, Handler, StepOut};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn drive<F>(mut sess: Session, mut host: F) -> Envelope
where
    F: FnMut(&str, &Handler, Option<&Value>) -> Envelope,
{
    loop {
        match sess.next_action() {
            StepOut::Call { call } => {
                let env = host(&call.id, &call.handler, call.stdin.as_ref());
                sess.resume(&call.id, env).expect("resume");
            }
            StepOut::Done { result } => return result,
        }
    }
}

#[test]
fn positive_parse_and_validate_dag_fsa() {
    let raw = r#"
{"kind":"meta","root":".","initial":"draft"}
{"kind":"fact","id":"amount","default":1000}
{"kind":"tool","id":"score","op":"risk.score","args":["$amount"]}
{"kind":"gate","id":"under_cap","op":"num.lte","args":["$score",50]}
{"kind":"tool","id":"notify","op":"mail.send","args":["approved"]}
{"kind":"edge","id":"e_ok","from":"draft","on":"submit","to":"approved","priority":10,"gates":["under_cap"],"effects":["notify"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "loan.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");
    let rep = canon.validate().expect("validate");
    assert_eq!(rep.facts, 1);
    assert_eq!(rep.tools, 2);
    assert_eq!(rep.gates, 1);
    assert_eq!(rep.edges, 1);
    assert_eq!(rep.fingerprint.len(), 16);
}

#[test]
fn negative_duplicate_id_across_files_reports_both_locations() {
    let a = r#"{"kind":"gate","id":"lint","cmd":["echo","a"]}"#;
    let b = "\n\n{\"kind\":\"gate\",\"id\":\"lint\",\"cmd\":[\"echo\",\"b\"]}";
    let err = Canon::parse_sources(&[
        SourceDoc {
            name: "billing.jsonl",
            root: "apps/billing",
            content: a,
        },
        SourceDoc {
            name: "homepage.jsonl",
            root: "apps/homepage",
            content: b,
        },
    ])
    .expect_err("must fail on duplicate id");
    assert_eq!(err[0].code, "E_DUP_ID");
    assert!(err[0].msg[0].contains("homepage.jsonl:3"));
    assert!(err[0].msg[0].contains("billing.jsonl:1"));
}

#[test]
fn positive_explicit_override_allows_shared_id() {
    let a = r#"{"kind":"fact","id":"max_bytes","default":1000}"#;
    let b = r#"{"kind":"fact","id":"max_bytes","override":true,"default":2048}"#;
    let canon = Canon::parse_sources(&[
        SourceDoc {
            name: "base.jsonl",
            root: ".",
            content: a,
        },
        SourceDoc {
            name: "app.jsonl",
            root: ".",
            content: b,
        },
    ])
    .expect("override allowed");
    assert_eq!(canon.facts["max_bytes"].default, Some(json!(2048)));
}

#[test]
fn negative_dag_cycle_and_unknown_ref_rejected() {
    let cyc = r#"
{"kind":"tool","id":"a","op":"x","args":["$b"]}
{"kind":"tool","id":"b","op":"y","args":["$a"]}
"#;
    let c = Canon::parse_sources(&[SourceDoc {
        name: "cyc.jsonl",
        root: ".",
        content: cyc,
    }])
    .expect("parse");
    let errs = c.validate().expect_err("cycle");
    assert_eq!(errs[0].code, "E_DAG_CYCLE");

    let missing_ref = r#"{"kind":"gate","id":"g","op":"x","args":["$ghost"]}"#;
    let c2 = Canon::parse_sources(&[SourceDoc {
        name: "ref.jsonl",
        root: ".",
        content: missing_ref,
    }])
    .expect("parse");
    let errs2 = c2.validate().expect_err("unknown ref");
    assert_eq!(errs2[0].code, "E_UNKNOWN_REF");
}

#[test]
fn positive_spread_and_dot_path_binding_with_dp_memo() {
    let raw = r#"
{"kind":"fact","id":"cfg"}
{"kind":"tool","id":"shared","op":"compute","args":["$cfg.max"]}
{"kind":"gate","id":"g1","cmd":["check","$shared","...$cfg.files"]}
{"kind":"gate","id":"g2","cmd":["lint","$shared","...$cfg.files"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "m.jsonl",
        root: "apps/web",
        content: raw,
    }])
    .expect("parse");
    let mut facts = BTreeMap::new();
    facts.insert(
        "cfg".into(),
        json!({ "max": 4096, "files": ["a.js", "b.js"] }),
    );
    let mut shared_calls = 0usize;
    let env = drive(Session::check(canon, vec![], facts), |id, handler, _| {
        if id == "shared" {
            shared_calls += 1;
            return Envelope::ok(json!("4096B"));
        }
        if let Handler::Cmd { argv, cwd } = handler {
            assert_eq!(cwd, "apps/web");
            assert_eq!(argv[1], "4096B");
            assert_eq!(&argv[2..], &["a.js", "b.js"]);
        }
        Envelope::ok(json!(true))
    });
    assert!(env.is_ok());
    assert_eq!(shared_calls, 1, "shared tool must be DP-memoized");
}

#[test]
fn negative_missing_fact_fails_closed_deterministically() {
    let raw = r#"
{"kind":"fact","id":"target"}
{"kind":"gate","id":"check","op":"lint","args":["$target"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "f.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");
    let env = drive(Session::check(canon, vec![], BTreeMap::new()), |_, _, _| {
        unreachable!("must fail closed before calling host")
    });
    match env {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_FACT_MISSING"),
        Envelope::Data { .. } => panic!("expected E_FACT_MISSING"),
    }
}

#[test]
fn edge_fsa_priority_probe_dry_run_and_fault_to_compensation() {
    let raw = r#"
{"kind":"fact","id":"amt"}
{"kind":"gate","id":"is_small","op":"lte","args":["$amt",5000]}
{"kind":"gate","id":"is_large","op":"gt","args":["$amt",5000]}
{"kind":"tool","id":"disburse","op":"bank.pay","args":["$amt"]}
{"kind":"edge","id":"e_fast","from":"review","on":"submit","to":"approved","priority":10,"gates":["is_small"],"effects":["disburse"],"fault_to":"manual_retry"}
{"kind":"edge","id":"e_vp","from":"review","on":"submit","to":"vp_queue","priority":0,"gates":["is_large"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "loan.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");

    let mut facts = BTreeMap::new();
    facts.insert("amt".into(), json!(3000));

    // 1. Probe lists e_fast passable and e_vp blocked without running disburse.
    let probe = drive(
        Session::probe(canon.clone(), "review".into(), None, facts.clone()),
        |id, _, _| match id {
            "is_small" => Envelope::ok(json!(true)),
            "is_large" => Envelope::err(vec![ExertError::new(
                "E_GATE_FAILED",
                Some(id.into()),
                "not > 5000",
            )]),
            _ => unreachable!("probe must never run effects"),
        },
    );
    let Envelope::Data { data } = probe else {
        panic!("expected probe data");
    };
    assert_eq!(data["passable"][0]["edge"], "e_fast");
    assert!(data["blocked"]["e_vp"].is_array());

    // 2. Dry-run step skips disburse.
    let dry = drive(
        Session::step(
            canon.clone(),
            "review".into(),
            "submit".into(),
            facts.clone(),
            true,
        ),
        |id, _, _| {
            assert_eq!(id, "is_small");
            Envelope::ok(json!(true))
        },
    );
    let Envelope::Data { data } = dry else {
        panic!("expected dry-run pass");
    };
    assert_eq!(data["to"], "approved");
    assert_eq!(data["dry_run"], true);

    // 3. Live step where Phase-2 effect fails routes cleanly to fault_to.
    let faulted = drive(
        Session::step(canon, "review".into(), "submit".into(), facts, false),
        |id, _, _| match id {
            "is_small" => Envelope::ok(json!(true)),
            "disburse" => {
                Envelope::err(vec![ExertError::new("E_BANK_DOWN", Some(id.into()), "503")])
            }
            _ => unreachable!(),
        },
    );
    let Envelope::Data { data } = faulted else {
        panic!("expected fault_to transition");
    };
    assert_eq!(data["to"], "manual_retry");
    assert_eq!(data["faulted"], true);
}

#[test]
fn positive_stage_disabled_row_forces_enabled_false() {
    let out = stage_disabled_row(r#"{"kind":"gate","id":"x","enabled":true,"cmd":["echo","hi"]}"#)
        .expect("stage");
    let v: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["enabled"], false);
}

#[test]
fn positive_relative_meta_root_resolution() {
    let raw = r#"
{"kind":"meta","root":"../../apps/billing"}
{"kind":"gate","id":"b.check","cmd":["echo","ok"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "rules/billing.jsonl",
        root: "org/rules",
        content: raw,
    }])
    .expect("parse");
    assert_eq!(canon.execs["b.check"].root, "apps/billing");
}

#[test]
fn positive_emit_unit_fragment_when_requested() {
    if std::env::var("EXERT_WRITE_FRAGMENTS").is_ok_and(|v| v == "1") {
        let dir = Path::new("target/.cache/exert/fragments");
        let _ = fs::create_dir_all(dir);
    }
}

#[test]
fn negative_schema_and_fsa_validation_guards() {
    // Both cmd and op declared, empty id, invalid JSON, unknown gate/effect, disabled node
    let bad = r#"
not-json
{"kind":"fact","id":""}
{"kind":"tool","id":"both","cmd":["echo"],"op":"x"}
{"kind":"gate","id":"none"}
"#;
    let errs = Canon::parse_sources(&[SourceDoc {
        name: "bad.jsonl",
        root: ".",
        content: bad,
    }])
    .expect_err("must collect parse errors");
    let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
    assert!(codes.contains(&"E_SCHEMA_JSON"));
    assert!(codes.contains(&"E_SCHEMA_ID"));
    assert!(codes.contains(&"E_SCHEMA_HANDLER"));

    let bad_fsa = r#"
{"kind":"gate","id":"off_gate","enabled":false,"op":"x"}
{"kind":"tool","id":"off_eff","enabled":false,"op":"y"}
{"kind":"edge","id":"e1","from":"a","on":"go","to":"b","gates":["off_gate","ghost_g"],"effects":["off_eff","ghost_e"]}
"#;
    let c = Canon::parse_sources(&[SourceDoc {
        name: "fsa_bad.jsonl",
        root: ".",
        content: bad_fsa,
    }])
    .expect("parse");
    let v_errs = c.validate().expect_err("must fail validate");
    let v_codes: Vec<&str> = v_errs.iter().map(|e| e.code.as_str()).collect();
    assert!(v_codes.contains(&"E_NODE_DISABLED"));
    assert!(v_codes.contains(&"E_UNKNOWN_GATE"));
    assert!(v_codes.contains(&"E_UNKNOWN_EFFECT"));
}

#[test]
fn edge_session_protocol_errors_and_nested_op_templates() {
    let raw = r#"
{"kind":"fact","id":"cfg"}
{"kind":"tool","id":"t1","op":"fn.run","args":[{"k":"$cfg.x","arr":["...$cfg.list","$root"]}],"stdin":"$cfg"}
{"kind":"gate","id":"g1","op":"fn.ok","args":["$t1"]}
{"kind":"edge","id":"e1","from":"s0","on":"go","to":"s1","gates":["g1"],"fault_to":"s_err"}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "proto.jsonl",
        root: "sub",
        content: raw,
    }])
    .expect("parse");

    let mut facts = BTreeMap::new();
    facts.insert("cfg".into(), json!({ "x": 7, "list": [1, 2] }));

    // Missing edge returns E_NO_EDGE immediately
    let mut no_edge = Session::step(
        canon.clone(),
        "s0".into(),
        "nope".into(),
        facts.clone(),
        false,
    );
    assert_eq!(no_edge.known_states().len(), 3);
    assert!(matches!(
        no_edge.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));

    // Resume protocol guards: no pending call, awaiting resume, id mismatch
    let mut sess = Session::check(canon, vec!["g1".into()], facts);
    assert_eq!(
        sess.resume("t1", Envelope::ok(json!(1))).unwrap_err().code,
        "E_NO_PENDING_CALL"
    );
    let StepOut::Call { call } = sess.next_action() else {
        panic!("expected t1 call");
    };
    assert_eq!(call.id, "t1");
    assert!(call.stdin.is_some());
    if let Handler::Op { args, .. } = &call.handler {
        assert_eq!(args[0]["k"], 7);
        assert_eq!(args[0]["arr"], json!([1, 2, "sub"]));
    } else {
        panic!("expected op handler");
    }
    assert!(matches!(
        sess.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));
    assert_eq!(
        sess.resume("wrong", Envelope::ok(json!(1)))
            .unwrap_err()
            .code,
        "E_RESUME_ID_MISMATCH"
    );
}

#[cfg(feature = "cmd")]
#[test]
fn positive_and_negative_runner_exec_call() {
    use exert::model::CallReq;
    use exert::runner::{exec_call, run_session};

    // Host op rejected by cmd runner
    let op_res = exec_call(&CallReq {
        id: "op1".into(),
        handler: Handler::Op {
            op: "x".into(),
            args: vec![],
        },
        stdin: None,
        timeout_ms: None,
    });
    assert!(!op_res.is_ok());

    // Missing binary -> E_EXEC_SPAWN
    let spawn_err = exec_call(&CallReq {
        id: "bad_bin".into(),
        handler: Handler::Cmd {
            argv: vec!["__exert_no_such_binary_xyz__".into()],
            cwd: ".".into(),
        },
        stdin: None,
        timeout_ms: None,
    });
    assert!(!spawn_err.is_ok());

    // ANSI + charset stripping + line framing
    let ansi = exec_call(&CallReq {
        id: "ansi".into(),
        handler: Handler::Cmd {
            argv: vec![
                "sh".into(),
                "-c".into(),
                "printf '\\033[31mclean\\033[0m\\033(B\\n'".into(),
            ],
            cwd: ".".into(),
        },
        stdin: None,
        timeout_ms: None,
    });
    assert_eq!(ansi, Envelope::ok(json!(["clean"])));

    // Stdin JSON piping + structured envelope pass-through
    let piped = exec_call(&CallReq {
        id: "cat_json".into(),
        handler: Handler::Cmd {
            argv: vec!["cat".into()],
            cwd: ".".into(),
        },
        stdin: Some(json!({ "data": { "echo": 99 } })),
        timeout_ms: None,
    });
    assert_eq!(piped, Envelope::ok(json!({ "echo": 99 })));

    // Timeout enforcement
    let timed = exec_call(&CallReq {
        id: "slow".into(),
        handler: Handler::Cmd {
            argv: vec!["sleep".into(), "2".into()],
            cwd: ".".into(),
        },
        stdin: None,
        timeout_ms: Some(40),
    });
    match timed {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_EXEC_TIMEOUT"),
        Envelope::Data { .. } => panic!("expected timeout"),
    }

    // Non-zero exit -> E_GATE_FAILED
    let fail = exec_call(&CallReq {
        id: "fail_cmd".into(),
        handler: Handler::Cmd {
            argv: vec!["sh".into(), "-c".into(), "echo boom >&2; exit 1".into()],
            cwd: ".".into(),
        },
        stdin: None,
        timeout_ms: None,
    });
    assert!(!fail.is_ok());

    // End-to-end run_session with cmd handler
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "run.jsonl",
        root: ".",
        content: r#"{"kind":"gate","id":"ok","cmd":["sh","-c","echo '{\"data\":true}'"]}"#,
    }])
    .expect("parse");
    let res = run_session(Session::check(canon, vec![], BTreeMap::new()));
    assert!(res.is_ok());
}

#[cfg(all(feature = "ffi", target_pointer_width = "64"))]
#[test]
fn positive_and_negative_ffi_coroutine_roundtrip() {
    use exert::unsafe_ffi::{
        OP_ABI_VERSION, OP_CHECK, OP_CLEAR, OP_LOAD, OP_PROBE, OP_RESUME, OP_STEP, OP_VALIDATE,
        alloc, dealloc, exert_call,
    };

    fn call_ffi(op: u32, payload: &str) -> Value {
        let bytes = payload.as_bytes();
        let in_ptr = alloc(bytes.len());
        if !bytes.is_empty() {
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), in_ptr, bytes.len());
            }
        }
        let mut out_len: usize = 0;
        let out_ptr = unsafe { exert_call(op, in_ptr, bytes.len(), &mut out_len) };
        if !bytes.is_empty() {
            unsafe { dealloc(in_ptr, bytes.len()) };
        }
        let slice = unsafe { std::slice::from_raw_parts(out_ptr, out_len) };
        let val: Value = serde_json::from_slice(slice).expect("ffi json");
        unsafe { dealloc(out_ptr, out_len) };
        val
    }

    assert_eq!(
        call_ffi(OP_ABI_VERSION, "")["data"]["abi"],
        exert::WASM_ABI_VERSION
    );
    assert!(call_ffi(OP_CLEAR, "")["data"].as_bool().unwrap());
    assert!(call_ffi(OP_VALIDATE, "")["errors"].is_array());
    assert!(call_ffi(999, "")["errors"].is_array());

    let rules = r#"
{"kind":"fact","id":"n","default":1}
{"kind":"gate","id":"g","op":"ok","args":["$n"]}
{"kind":"edge","id":"e","from":"s0","on":"go","to":"s1","gates":["g"]}
"#;
    assert!(call_ffi(OP_LOAD, rules)["data"]["fingerprint"].is_string());
    assert_eq!(call_ffi(OP_VALIDATE, "")["data"]["gates"], 1);

    let chk = call_ffi(OP_CHECK, r#"{"targets":["g"]}"#);
    assert_eq!(chk["status"], "call");
    let done = call_ffi(OP_RESUME, r#"{"id":"g","envelope":{"data":true}}"#);
    assert_eq!(done["status"], "done");

    let prb = call_ffi(OP_PROBE, r#"{"state":"s0"}"#);
    assert_eq!(prb["status"], "call");
    let prb_done = call_ffi(OP_RESUME, r#"{"id":"g","envelope":{"data":true}}"#);
    assert_eq!(prb_done["result"]["data"]["passable"][0]["edge"], "e");

    let stp = call_ffi(OP_STEP, r#"{"state":"s0","event":"go","dry_run":true}"#);
    assert_eq!(stp["status"], "call");
    let stp_done = call_ffi(OP_RESUME, r#"{"id":"g","envelope":{"data":true}}"#);
    assert_eq!(stp_done["result"]["data"]["to"], "s1");

    let _ = call_ffi(OP_CLEAR, "");
}

#[test]
fn edge_dag_topo_and_binding_coverage() {
    use exert::canon::{Canon, SourceDoc};
    use exert::dag::{build_call, topo_order};
    use exert::model::Handler;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    let src = concat!(
        "{\"kind\":\"fact\",\"id\":\"arr\",\"default\":[\"x\",null,42]}\n",
        "{\"kind\":\"fact\",\"id\":\"scalar\",\"default\":7}\n",
        "{\"kind\":\"tool\",\"id\":\"off_dep\",\"enabled\":false,\"cmd\":[\"true\"]}\n",
        "{\"kind\":\"tool\",\"id\":\"needs_off\",\"cmd\":[\"echo\",\"$off_dep\"]}\n",
        "{\"kind\":\"tool\",\"id\":\"cmd_bind\",\"cmd\":[\"run\",\"$arr.0\",\"$arr.1\",\"$arr.2\",\"...$scalar\"],\"stdin\":\"literal-in\"}\n",
        "{\"kind\":\"tool\",\"id\":\"cmd_miss\",\"cmd\":[\"run\",\"$no_such\",\"...$no_spread\"],\"stdin\":\"$no_stdin\"}\n",
        "{\"kind\":\"tool\",\"id\":\"op_bind\",\"op\":\"custom.op\",\"args\":[\"...$scalar\",\"$arr.0\",\"$scalar.bad\",\"...$no_spread\",\"$no_val\"]}\n",
        "{\"kind\":\"tool\",\"id\":\"op_noargs\",\"op\":\"custom.empty\"}\n"
    );
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "dag_cov.jsonl",
        root: ".",
        content: src,
    }])
    .expect("parse");

    // topo_order: unknown target, disabled target, disabled dependency
    assert_eq!(
        topo_order(&canon, &["ghost".into()]).unwrap_err()[0].code,
        "E_UNKNOWN_NODE"
    );
    assert_eq!(
        topo_order(&canon, &["off_dep".into()]).unwrap_err()[0].code,
        "E_NODE_DISABLED"
    );
    assert_eq!(
        topo_order(&canon, &["needs_off".into()]).unwrap_err()[0].code,
        "E_NODE_DISABLED"
    );

    let facts: BTreeMap<String, Value> = BTreeMap::new();
    let memo: BTreeMap<String, Value> = BTreeMap::new();

    // cmd_bind: array index, null -> "", number -> "42", ...$scalar single spread, literal stdin
    let call_ok = build_call(&canon.execs["cmd_bind"], &canon, &facts, &memo).expect("cmd_bind");
    match call_ok.handler {
        Handler::Cmd { argv, .. } => assert_eq!(argv, vec!["run", "x", "", "42", "7"]),
        _ => panic!("expected Cmd"),
    }
    assert_eq!(call_ok.stdin, Some(json!("literal-in")));

    // cmd_miss: missing $ref, ...$missing, and $stdin
    let err_cmd = build_call(&canon.execs["cmd_miss"], &canon, &facts, &memo).unwrap_err();
    assert_eq!(err_cmd.code, "E_FACT_MISSING");

    // op_bind: ...$scalar single spread, invalid path on scalar, ...$missing, $missing
    let err_op = build_call(&canon.execs["op_bind"], &canon, &facts, &memo).unwrap_err();
    assert_eq!(err_op.code, "E_FACT_MISSING");

    // op_noargs: Handler::Op with args: None
    let call_noargs =
        build_call(&canon.execs["op_noargs"], &canon, &facts, &memo).expect("op_noargs");
    match call_noargs.handler {
        Handler::Op { op, args } => {
            assert_eq!(op, "custom.empty");
            assert!(args.is_empty());
        }
        _ => panic!("expected Op"),
    }
}

#[test]
fn edge_fsa_session_all_modes_and_memo_err_coverage() {
    use exert::canon::{Canon, SourceDoc};
    use exert::fsa::Session;
    use exert::model::{Envelope, ExertError, StepOut};
    use serde_json::json;
    use std::collections::BTreeMap;

    let src = concat!(
        "{\"kind\":\"fact\",\"id\":\"req_f\"}\n",
        "{\"kind\":\"gate\",\"id\":\"g_fail\",\"cmd\":[\"false\"]}\n",
        "{\"kind\":\"gate\",\"id\":\"g_miss\",\"cmd\":[\"echo\",\"$req_f\"]}\n",
        "{\"kind\":\"tool\",\"id\":\"t_fail\",\"cmd\":[\"false\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_bad_gate\",\"from\":\"s0\",\"on\":\"go\",\"to\":\"s1\",\"priority\":30,\"gates\":[\"ghost_g\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_fail_1\",\"from\":\"s0\",\"on\":\"go\",\"to\":\"s1\",\"priority\":20,\"gates\":[\"g_fail\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_fail_2\",\"from\":\"s0\",\"on\":\"go\",\"to\":\"s2\",\"priority\":10,\"gates\":[\"g_fail\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_miss\",\"from\":\"s0\",\"on\":\"go\",\"to\":\"s3\",\"priority\":5,\"gates\":[\"g_miss\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_bad_eff\",\"from\":\"s_eff\",\"on\":\"go\",\"to\":\"s1\",\"effects\":[\"ghost_eff\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_eff_nofault\",\"from\":\"s_nf\",\"on\":\"go\",\"to\":\"s1\",\"effects\":[\"t_fail\"]}\n",
        "{\"kind\":\"edge\",\"id\":\"e_with_fault\",\"from\":\"s_flt\",\"on\":\"go\",\"to\":\"s1\",\"fault_to\":\"s_comp\"}\n"
    );
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "fsa_cov.jsonl",
        root: ".",
        content: src,
    }])
    .expect("parse");

    // 1. Session::check with invalid target + known_states()
    let mut bad_chk = Session::check(canon.clone(), vec!["ghost".into()], BTreeMap::new());
    assert!(matches!(
        bad_chk.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));
    let states = bad_chk.known_states();
    assert!(states.contains("s_comp"));

    // 2. Session::check receiving Envelope::Errors on resume
    let mut err_chk = Session::check(canon.clone(), vec!["g_fail".into()], BTreeMap::new());
    let StepOut::Call { call } = err_chk.next_action() else {
        panic!("expected call");
    };
    err_chk
        .resume(
            &call.id,
            Envelope::err(vec![ExertError::new("E_FAIL", None, "failed")]),
        )
        .unwrap();
    assert!(matches!(
        err_chk.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));

    // 3. Session::probe across bad gate plan, failing gate, cached memo_err reuse, and missing-fact build_call err
    let mut prb = Session::probe(
        canon.clone(),
        "s0".into(),
        Some("go".into()),
        BTreeMap::new(),
    );
    let StepOut::Call { call } = prb.next_action() else {
        panic!("expected g_fail call");
    };
    prb.resume(
        &call.id,
        Envelope::err(vec![ExertError::new("E_FAIL", None, "nope")]),
    )
    .unwrap();
    let StepOut::Done {
        result: Envelope::Data { data },
    } = prb.next_action()
    else {
        panic!("expected probe done");
    };
    assert_eq!(data["blocked"].as_object().unwrap().len(), 4);

    // 4. Session::step across bad gate plan, failing gate, cached memo_err, missing-fact, all blocked
    let mut stp_blk = Session::step(
        canon.clone(),
        "s0".into(),
        "go".into(),
        BTreeMap::new(),
        false,
    );
    let StepOut::Call { call } = stp_blk.next_action() else {
        panic!("expected g_fail call");
    };
    stp_blk
        .resume(
            &call.id,
            Envelope::err(vec![ExertError::new("E_FAIL", None, "nope")]),
        )
        .unwrap();
    assert!(matches!(
        stp_blk.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));

    // 5. Session::step with broken Phase-2 effect topo_order
    let mut stp_bad_eff = Session::step(
        canon.clone(),
        "s_eff".into(),
        "go".into(),
        BTreeMap::new(),
        false,
    );
    assert!(matches!(
        stp_bad_eff.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));

    // 6. Session::step Phase-2 failure with fault_to = None -> Envelope::Errors
    let mut stp_nf = Session::step(
        canon.clone(),
        "s_nf".into(),
        "go".into(),
        BTreeMap::new(),
        false,
    );
    let StepOut::Call { call } = stp_nf.next_action() else {
        panic!("expected t_fail call");
    };
    stp_nf
        .resume(
            &call.id,
            Envelope::err(vec![ExertError::new("E_EFF", None, "eff failed")]),
        )
        .unwrap();
    assert!(matches!(
        stp_nf.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));

    // 7. Session::check build_call error (missing fact)
    let mut miss_chk = Session::check(canon, vec!["g_miss".into()], BTreeMap::new());
    assert!(matches!(
        miss_chk.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));
    let _ = json!(null);
}
