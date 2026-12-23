use exert::bitset::{FilterExpr, NodeFlags, SmallBitSet};
use exert::canon::{Canon, SourceDoc, stage_disabled_row};
use exert::fsa::Session;
use exert::model::{BatchOut, Envelope, ExertError, Handler, NodeStatus, StepOut};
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
                sess.resume_timed(&call.id, env, Some(3)).expect("resume");
            }
            StepOut::Done { result } => return result,
        }
    }
}

#[test]
fn positive_parse_and_validate_dag_fsa() {
    let raw = r#"
{"kind":"meta","root":".","initial":"draft"}
{"kind":"state","id":"draft","tags":{"stage":"open"}}
{"kind":"fact","id":"amount","default":1000}
{"kind":"tool","id":"score","op":"risk.score","args":["$amount"],"tags":{"speed":"fast","stack":["rust"]}}
{"kind":"gate","id":"under_cap","op":"num.lte","args":["$score",50],"tags":{"speed":"fast","stack":["rust","web"]}}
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
    assert_eq!(rep.states, 1);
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
fn positive_spread_dot_path_env_and_dp_memo() {
    let raw = r#"
{"kind":"fact","id":"cfg"}
{"kind":"tool","id":"shared","op":"compute","args":["$cfg.max"]}
{"kind":"gate","id":"g1","cmd":["check","$shared","...$cfg.files"],"env":{"MAX":"$cfg.max","STATIC":"ok"}}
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
        if let Handler::Cmd { argv, cwd, env } = handler {
            assert_eq!(cwd, "apps/web");
            assert_eq!(argv[1], "4096B");
            assert_eq!(&argv[2..], &["a.js", "b.js"]);
            if id == "g1" {
                assert_eq!(env.get("MAX").map(String::as_str), Some("4096"));
                assert_eq!(env.get("STATIC").map(String::as_str), Some("ok"));
            }
        }
        Envelope::ok(json!(true))
    });
    assert!(env.is_ok());
    assert_eq!(shared_calls, 1, "shared tool must be DP-memoized");
    if let Envelope::Data { data } = env {
        assert_eq!(data["stage_ms"]["shared"], 3);
        assert!(data["stage_total_ms"].as_u64().unwrap() >= 9);
        assert!(data.get("elapsed_ms").is_none());
    }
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
fn positive_and_negative_four_state_disabled_and_state_circuit_breaker() {
    let raw = r#"
{"kind":"state","id":"frozen_target","enabled":false}
{"kind":"gate","id":"g_live","op":"ok"}
{"kind":"gate","id":"g_reject","enabled":false,"op":"ok"}
{"kind":"gate","id":"g_waived","enabled":false,"on_disabled":"pass","op":"ok"}
{"kind":"tool","id":"t_waived_prod","enabled":false,"on_disabled":"pass","op":"prod"}
{"kind":"gate","id":"g_reads_waived","op":"use","args":["$t_waived_prod"]}
{"kind":"edge","id":"e_frozen","from":"draft","on":"go","to":"frozen_target","priority":20,"gates":["g_live"]}
{"kind":"edge","id":"e_fallback","from":"draft","on":"go","to":"manual_queue","priority":10,"gates":["g_waived"]}
{"kind":"edge","id":"e_rejected","from":"draft","on":"strict","to":"approved","gates":["g_reject"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "breaker.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");

    // Static validation succeeds so toggles can be saved cleanly
    let rep = canon.validate().expect("disabled nodes saveable");
    assert_eq!(rep.disabled, 4);
    assert_eq!(canon.node_status("ghost"), NodeStatus::Undefined);
    assert_eq!(canon.node_status("g_live"), NodeStatus::Enabled);
    assert_eq!(canon.node_status("g_reject"), NodeStatus::DisabledReject);
    assert_eq!(canon.node_status("g_waived"), NodeStatus::DisabledPass);

    // State circuit-breaker blocks e_frozen (priority 20) and falls through to e_fallback (waived gate)
    let step_ok = drive(
        Session::step(
            canon.clone(),
            "draft".into(),
            "go".into(),
            BTreeMap::new(),
            true,
        ),
        |_, _, _| unreachable!("waived gate should not execute"),
    );
    let Envelope::Data { data } = step_ok else {
        panic!("expected fallback transition");
    };
    assert_eq!(data["edge"], "e_fallback");
    assert_eq!(data["to"], "manual_queue");
    assert_eq!(data["waived"], json!(["g_waived"]));

    // DisabledReject gate auto-rejects transition with E_NODE_DISABLED
    let step_rej = drive(
        Session::step(
            canon.clone(),
            "draft".into(),
            "strict".into(),
            BTreeMap::new(),
            true,
        ),
        |_, _, _| unreachable!("rejected gate must not execute"),
    );
    match step_rej {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_NODE_DISABLED"),
        Envelope::Data { .. } => panic!("expected E_NODE_DISABLED"),
    }

    // Waived data producer must NOT fabricate fake data for downstream $t_waived_prod consumer
    let no_fake = drive(
        Session::check(canon, vec!["g_reads_waived".into()], BTreeMap::new()),
        |_, _, _| unreachable!("must fail closed with E_FACT_MISSING"),
    );
    match no_fake {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_FACT_MISSING"),
        Envelope::Data { .. } => panic!("expected E_FACT_MISSING"),
    }
}

#[test]
fn positive_and_negative_smallbitset_tags_and_filters() {
    // SmallBitSet inline + heap spill >= 64
    let mut a = SmallBitSet::new();
    let mut b = SmallBitSet::new();
    a.set(3);
    a.set(70);
    b.set(70);
    b.set(130);
    assert!(a.contains(3));
    assert!(a.contains(70));
    assert!(!a.contains(130));
    assert!(a.intersects(&b));
    assert!(!a.is_superset(&b));
    a.union_with(&b);
    assert!(a.is_superset(&b));
    assert_eq!(a.count_ones(), 3);

    // NodeFlags bitmask checks
    let f = NodeFlags::new(NodeFlags::ENABLED).with(NodeFlags::IS_GATE);
    assert!(f.is_enabled());
    assert!(f.is_gate());
    assert!(!f.waives_on_disable());
    assert!(!f.without(NodeFlags::ENABLED).is_enabled());

    // Valid lowercase tags + FilterExpr filtering
    let raw = r#"
{"kind":"gate","id":"g_fast_rust","op":"ok","tags":{"speed":"fast","stack":["rust"]}}
{"kind":"gate","id":"g_slow_both","op":"ok","tags":{"speed":"slow","stack":["rust","web"]}}
{"kind":"tool","id":"t_fast_web","op":"ok","tags":{"speed":"fast","stack":["web"]}}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "tags.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");

    let filters = vec![
        FilterExpr::parse("speed=fast").expect("f1"),
        FilterExpr::parse("stack=rust,web").expect("f2"),
    ];
    let env = drive(
        Session::check_filtered(canon.clone(), vec![], &filters, BTreeMap::new()),
        |id, _, _| {
            assert_eq!(id, "g_fast_rust");
            Envelope::ok(json!(true))
        },
    );
    assert!(env.is_ok());

    // Negated filter speed!=slow with @kind=tool
    let tool_filters = vec![
        FilterExpr::parse("@kind=tool").expect("kind"),
        FilterExpr::parse("speed!=slow").expect("ne"),
    ];
    let env2 = drive(
        Session::check_filtered(canon, vec![], &tool_filters, BTreeMap::new()),
        |id, _, _| {
            assert_eq!(id, "t_fast_web");
            Envelope::ok(json!(true))
        },
    );
    assert!(env2.is_ok());

    // Negative tag cases: uppercase slug, mutex vs set conflict, empty set, duplicate value
    let bad = r#"
{"kind":"gate","id":"g1","op":"ok","tags":{"speed":"FAST"}}
{"kind":"gate","id":"g2","op":"ok","tags":{"axis":"one"}}
{"kind":"gate","id":"g3","op":"ok","tags":{"axis":["one","two"]}}
{"kind":"gate","id":"g4","op":"ok","tags":{"empty":[]}}
{"kind":"gate","id":"g5","op":"ok","tags":{"dup":["a","a"]}}
"#;
    let errs = Canon::parse_sources(&[SourceDoc {
        name: "bad_tags.jsonl",
        root: ".",
        content: bad,
    }])
    .expect_err("must reject bad tags");
    let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
    assert!(codes.contains(&"E_TAG_INVALID"));
    assert!(codes.contains(&"E_TAG_TYPE_CONFLICT"));
    assert!(codes.contains(&"E_TAG_EMPTY"));
    assert!(codes.contains(&"E_TAG_DUP"));
    assert!(FilterExpr::parse("missing_op").is_err());
    assert!(FilterExpr::parse("UPPER=fast").is_err());
}

#[test]
fn positive_needs_ordering_and_parallel_kahn_waves() {
    let raw = r#"
{"kind":"tool","id":"build","op":"build"}
{"kind":"gate","id":"g1","op":"chk1","needs":["build"]}
{"kind":"gate","id":"g2","op":"chk2","needs":["build"]}
{"kind":"gate","id":"g3","op":"chk3","needs":["g1","g2"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "waves.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");
    canon.validate().expect("valid");

    let mut sess = Session::check(canon, vec!["g3".into()], BTreeMap::new());

    // Wave 0: [build]
    let BatchOut::Calls { calls: w0 } = sess.next_ready_batch() else {
        panic!("expected wave 0");
    };
    assert_eq!(w0.len(), 1);
    assert_eq!(w0[0].id, "build");
    sess.resume_timed("build", Envelope::ok(json!(true)), Some(5))
        .unwrap();

    // Wave 1: [g1, g2] ready concurrently
    let BatchOut::Calls { calls: w1 } = sess.next_ready_batch() else {
        panic!("expected wave 1");
    };
    let w1_ids: Vec<&str> = w1.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(w1_ids, vec!["g1", "g2"]);
    sess.resume_timed("g2", Envelope::ok(json!(true)), Some(4))
        .unwrap();
    sess.resume_timed("g1", Envelope::ok(json!(true)), Some(6))
        .unwrap();

    // Wave 2: [g3]
    let BatchOut::Calls { calls: w2 } = sess.next_ready_batch() else {
        panic!("expected wave 2");
    };
    assert_eq!(w2.len(), 1);
    assert_eq!(w2[0].id, "g3");
    sess.resume_timed("g3", Envelope::ok(json!(true)), Some(2))
        .unwrap();

    let BatchOut::Done { result } = sess.next_ready_batch() else {
        panic!("expected done");
    };
    assert!(result.is_ok());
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
fn positive_stage_disabled_row_forces_enabled_false_and_strips_waiver() {
    let out = stage_disabled_row(
        r#"{"kind":"gate","id":"x","enabled":true,"on_disabled":"pass","cmd":["echo","hi"]}"#,
    )
    .expect("stage");
    let v: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["enabled"], false);
    assert!(v.get("on_disabled").is_none());
}

#[test]
fn positive_relative_meta_root_resolution() {
    let raw = r#"
{"kind":"meta","root":"../../apps/billing"}
{"kind":"gate","id":"b_check","cmd":["echo","ok"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "rules/billing.jsonl",
        root: "org/rules",
        content: raw,
    }])
    .expect("parse");
    assert_eq!(canon.execs["b_check"].root, "apps/billing");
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
    let bad = r#"
not-json
{"kind":"fact","id":""}
{"kind":"tool","id":"x03.size","cmd":["true"]}
{"kind":"fact","id":"1bad"}
{"kind":"fact","id":"-bad"}
{"kind":"fact","id":"a23456789012345678901234567890123"}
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
    assert_eq!(codes.iter().filter(|c| **c == "E_SCHEMA_ID").count(), 5);
    assert!(codes.contains(&"E_SCHEMA_HANDLER"));

    // Positive: hyphenated subIDs and 32-char boundary IDs are valid
    let ok_ids = Canon::parse_sources(&[SourceDoc {
        name: "ok_ids.jsonl",
        root: ".",
        content: "{\"kind\":\"gate\",\"id\":\"x08-living_docs\",\"cmd\":[\"true\"]}\n\
                  {\"kind\":\"fact\",\"id\":\"a2345678901234567890123456789012\"}\n",
    }])
    .expect("valid canonical IDs");
    assert!(ok_ids.execs.contains_key("x08-living_docs"));
    assert!(
        ok_ids
            .facts
            .contains_key("a2345678901234567890123456789012")
    );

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
fn positive_and_negative_runner_exec_call_and_parallel_waves() {
    use exert::model::CallReq;
    use exert::runner::{exec_call, run_session, run_session_jobs};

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

    let spawn_err = exec_call(&CallReq {
        id: "bad_bin".into(),
        handler: Handler::Cmd {
            argv: vec!["__exert_no_such_binary_xyz__".into()],
            cwd: ".".into(),
            env: BTreeMap::new(),
        },
        stdin: None,
        timeout_ms: None,
    });
    assert!(!spawn_err.is_ok());

    let mut env_map = BTreeMap::new();
    env_map.insert("EXERT_TEST_VAL".into(), "from-env".into());
    let ansi = exec_call(&CallReq {
        id: "ansi".into(),
        handler: Handler::Cmd {
            argv: vec![
                "sh".into(),
                "-c".into(),
                "printf '\\033[31m%s\\033[0m\\033(B\\n' \"$EXERT_TEST_VAL\"".into(),
            ],
            cwd: ".".into(),
            env: env_map,
        },
        stdin: None,
        timeout_ms: None,
    });
    assert_eq!(ansi, Envelope::ok(json!(["from-env"])));

    let piped = exec_call(&CallReq {
        id: "cat_json".into(),
        handler: Handler::Cmd {
            argv: vec!["cat".into()],
            cwd: ".".into(),
            env: BTreeMap::new(),
        },
        stdin: Some(json!({ "data": { "echo": 99 } })),
        timeout_ms: None,
    });
    assert_eq!(piped, Envelope::ok(json!({ "echo": 99 })));

    let timed = exec_call(&CallReq {
        id: "slow".into(),
        handler: Handler::Cmd {
            argv: vec!["sleep".into(), "2".into()],
            cwd: ".".into(),
            env: BTreeMap::new(),
        },
        stdin: None,
        timeout_ms: Some(40),
    });
    match timed {
        Envelope::Errors { errors } => assert_eq!(errors[0].code, "E_EXEC_TIMEOUT"),
        Envelope::Data { .. } => panic!("expected timeout"),
    }

    let fail = exec_call(&CallReq {
        id: "fail_cmd".into(),
        handler: Handler::Cmd {
            argv: vec!["sh".into(), "-c".into(), "echo boom >&2; exit 1".into()],
            cwd: ".".into(),
            env: BTreeMap::new(),
        },
        stdin: None,
        timeout_ms: None,
    });
    assert!(!fail.is_ok());

    let canon = Canon::parse_sources(&[SourceDoc {
        name: "run.jsonl",
        root: ".",
        content: concat!(
            "{\"kind\":\"gate\",\"id\":\"a\",\"cmd\":[\"sh\",\"-c\",\"echo '{\\\"data\\\":1}'\"]}\n",
            "{\"kind\":\"gate\",\"id\":\"b\",\"cmd\":[\"sh\",\"-c\",\"echo '{\\\"data\\\":2}'\"]}\n",
            "{\"kind\":\"gate\",\"id\":\"c\",\"needs\":[\"a\",\"b\"],\"cmd\":[\"sh\",\"-c\",\"echo '{\\\"data\\\":3}'\"]}\n"
        ),
    }])
    .expect("parse");
    let res = run_session(Session::check(canon.clone(), vec![], BTreeMap::new()));
    assert!(res.is_ok());
    let par = run_session_jobs(Session::check(canon, vec![], BTreeMap::new()), 4, None);
    assert!(par.is_ok());
}

#[cfg(feature = "otel")]
#[test]
fn positive_otel_ring_persistence_and_http_otlp_export() {
    use exert::otel::{
        InstrumentationScope, KeyValue, LogData, MetricKind, MetricPoint, MetricValue, OtelHub,
        OtelRing, ResourceInfo, SeverityNumber, SpanData, SpanKind, StatusCode, format_span_id,
        format_trace_id,
    };
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    // 1. Sans-I/O OtelRing wrap-around + OTLP JSON encoding
    let mut ring = OtelRing::with_capacity(2);
    for i in 1..=3_u64 {
        ring.push_span(SpanData {
            seq: 0,
            trace_id: format_trace_id(0, i),
            span_id: format_span_id(i),
            parent_span_id: None,
            name: format!("sp.{i}"),
            kind: SpanKind::Internal,
            start_time_unix_nano: 1_000 * i,
            end_time_unix_nano: 2_000 * i,
            status_code: StatusCode::Ok,
            status_message: String::new(),
            attributes: vec![KeyValue::int("n", i as i64)],
        });
    }
    ring.push_log(LogData {
        seq: 0,
        time_unix_nano: 5000,
        severity_number: SeverityNumber::Warn,
        severity_text: String::from("WARN"),
        body: String::from("check"),
        trace_id: Some(format_trace_id(0, 1)),
        span_id: Some(format_span_id(1)),
        attributes: vec![KeyValue::bool("ok", true)],
    });
    ring.push_metric(MetricPoint {
        seq: 0,
        name: String::from("exert.cnt"),
        unit: String::from("1"),
        kind: MetricKind::Sum,
        time_unix_nano: 6000,
        value: MetricValue::Int(42),
        attributes: vec![KeyValue::str("env", "test")],
    });
    assert_eq!(ring.stats().buffered_spans, 2);
    assert_eq!(ring.stats().spans_total, 3);
    let bundle =
        ring.encode_host_bundle_json(&ResourceInfo::default(), &InstrumentationScope::default());
    let parsed: Value = serde_json::from_str(&bundle).expect("valid host bundle JSON");
    assert!(parsed["traces"]["resourceSpans"].is_array());
    assert!(parsed["logs"]["resourceLogs"].is_array());
    assert!(parsed["metrics"]["resourceMetrics"].is_array());

    // 2. OtelHub local NDJSON file persistence + hydration + mock OTLP/HTTP collector with custom header
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock otlp");
    let port = listener.local_addr().expect("addr").port();
    let captured = Arc::new(Mutex::new(Vec::<String>::new()));
    let cap_srv = Arc::clone(&captured);

    let srv = thread::spawn(move || {
        for incoming in listener.incoming().take(3) {
            let Ok(mut s) = incoming else {
                break;
            };
            let mut buf = vec![0_u8; 8192];
            let n = s.read(&mut buf).unwrap_or(0);
            cap_srv
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        }
    });

    let tmp_dir = std::env::temp_dir().join(format!("exert_otel_unit_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    let otel_file = tmp_dir.join("otel.jsonl");

    let hub = OtelHub::with_endpoint(
        64,
        &format!("http://127.0.0.1:{port}"),
        vec![(String::from("Authorization"), String::from("Bearer secret"))],
        Some(otel_file.clone()),
    );
    hub.emit_span(
        "exec.node.demo",
        SpanKind::Internal,
        (100, 200),
        (StatusCode::Ok, ""),
        vec![KeyValue::str("k", "v")],
    );
    hub.emit_log(SeverityNumber::Info, "hello otlp", vec![]);
    hub.emit_metric(
        "exert.node.duration_ms",
        "ms",
        MetricKind::Gauge,
        MetricValue::Double(12.5),
        vec![],
    );
    hub.force_flush();
    hub.shutdown();
    let _ = srv.join();

    let reqs = captured.lock().unwrap();
    assert_eq!(reqs.len(), 3);
    assert!(
        reqs.iter()
            .any(|r| r.contains("POST /v1/traces") && r.contains("Authorization: Bearer secret"))
    );
    assert!(reqs.iter().any(|r| r.contains("POST /v1/logs")));
    assert!(reqs.iter().any(|r| r.contains("POST /v1/metrics")));

    // Hydrate a fresh hub from persisted NDJSON file
    let hydrated = OtelHub::local(64, Some(otel_file));
    assert_eq!(hydrated.stats().buffered_spans, 1);
    assert_eq!(hydrated.stats().buffered_logs, 1);
    assert_eq!(hydrated.stats().buffered_metrics, 1);

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[cfg(all(feature = "ffi", target_pointer_width = "64"))]
static FFI_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(all(feature = "ffi", target_pointer_width = "64"))]
#[test]
fn positive_and_negative_ffi_coroutine_roundtrip() {
    let _ffi_guard = FFI_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
{"kind":"gate","id":"g","op":"ok","args":["$n"],"tags":{"speed":"fast"}}
{"kind":"edge","id":"e","from":"s0","on":"go","to":"s1","gates":["g"]}
"#;
    assert!(call_ffi(OP_LOAD, rules)["data"]["fingerprint"].is_string());
    assert_eq!(call_ffi(OP_VALIDATE, "")["data"]["gates"], 1);

    let chk = call_ffi(OP_CHECK, r#"{"filters":["speed=fast"]}"#);
    assert_eq!(chk["status"], "call");
    let done = call_ffi(
        OP_RESUME,
        r#"{"id":"g","envelope":{"data":true},"elapsed_ms":7}"#,
    );
    assert_eq!(done["status"], "done");
    assert_eq!(done["result"]["data"]["stage_ms"]["g"], 7);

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
    use exert::dag::{build_call, topo_order};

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

    let call_ok = build_call(&canon.execs["cmd_bind"], &canon, &facts, &memo).expect("cmd_bind");
    match call_ok.handler {
        Handler::Cmd { argv, .. } => assert_eq!(argv, vec!["run", "x", "", "42", "7"]),
        _ => panic!("expected Cmd"),
    }
    assert_eq!(call_ok.stdin, Some(json!("literal-in")));

    let err_cmd = build_call(&canon.execs["cmd_miss"], &canon, &facts, &memo).unwrap_err();
    assert_eq!(err_cmd.code, "E_FACT_MISSING");

    let err_op = build_call(&canon.execs["op_bind"], &canon, &facts, &memo).unwrap_err();
    assert_eq!(err_op.code, "E_FACT_MISSING");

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

    let mut bad_chk = Session::check(canon.clone(), vec!["ghost".into()], BTreeMap::new());
    assert!(matches!(
        bad_chk.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));
    assert!(bad_chk.known_states().contains("s_comp"));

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

    let mut miss_chk = Session::check(canon, vec!["g_miss".into()], BTreeMap::new());
    assert!(matches!(
        miss_chk.next_action(),
        StepOut::Done {
            result: Envelope::Errors { .. }
        }
    ));
}

#[test]
fn negative_failed_needs_blocks_downstream_wave() {
    let raw = r#"
{"kind":"gate","id":"build_tool","op":"build"}
{"kind":"gate","id":"downstream","op":"check","needs":["build_tool"]}
{"kind":"gate","id":"independent","op":"ok"}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "cascade.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");

    let mut called = Vec::new();
    let res = drive(
        Session::check(canon, vec![], BTreeMap::new()),
        |id, _, _| {
            called.push(id.to_string());
            match id {
                "build_tool" => Envelope::err(vec![ExertError::new(
                    "E_BUILD_FAIL",
                    Some(id.into()),
                    "compile failed",
                )]),
                "independent" => Envelope::ok(json!(true)),
                other => {
                    unreachable!("downstream node '{other}' must not execute after needs failure")
                }
            }
        },
    );
    assert_eq!(called, vec!["build_tool", "independent"]);
    match res {
        Envelope::Errors { errors } => {
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].code, "E_BUILD_FAIL");
        }
        Envelope::Data { .. } => panic!("expected E_BUILD_FAIL"),
    }
}

#[cfg(all(feature = "query", feature = "rbac"))]
#[test]
fn positive_query_neighbors_and_bitset_edges() {
    use exert::bitset::glob_matches;
    use exert::query::{QueryOpts, neighbors_of, query_canon, read_node_resource};
    use exert::rbac::{actor_allows_probe, actor_allows_step, actor_allows_tool};

    let raw = r#"
{"kind":"meta","session_env":"Q_SESS"}
{"kind":"state","id":"draft","tags":{"tier":"core"}}
{"kind":"fact","id":"amt","default":100}
{"kind":"tool","id":"score","op":"risk","args":["$amt"],"tags":{"speed":"fast","stack":["rust"]}}
{"kind":"gate","id":"ok","op":"lte","args":["$score",500],"needs":["score"],"tags":{"speed":"fast","stack":["rust","web"]}}
{"kind":"tool","id":"pay","op":"bank","args":["$amt"]}
{"kind":"edge","id":"e1","from":"draft","on":"go","to":"done","gates":["ok"],"effects":["pay"],"fault_to":"retry"}
{"kind":"acl","id":"role_op","allow":["probe:draft","step:draft:go","mcp:call:pay"]}
{"kind":"actor","id":"bot","roles":["role_op"],"token_env":"Q_BOT"}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "q.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("parse");
    canon.validate().expect("valid");

    // RBAC bitset helpers
    assert!(actor_allows_probe(&canon, "bot", "draft"));
    assert!(!actor_allows_probe(&canon, "bot", "done"));
    assert!(actor_allows_step(&canon, "bot", "draft", "go"));
    assert!(actor_allows_tool(&canon, "bot", "pay"));
    assert!(!actor_allows_tool(&canon, "bot", "score"));

    // SmallBitSet + NodeFlags + TagInterner + glob_matches edge coverage
    let empty = SmallBitSet::default();
    assert!(empty.is_empty());
    let mut s1 = SmallBitSet::new();
    let mut s2 = SmallBitSet::new();
    s1.set(5);
    s2.set(5);
    assert_eq!(s1, s2);
    s2.set(140);
    s1.union_with(&s2);
    assert_eq!(s1, s2);
    assert_eq!(
        NodeFlags::new(NodeFlags::ENABLED).bits(),
        NodeFlags::ENABLED
    );
    assert!(canon.tag_interner.bits_for_key("stack").is_some());
    assert!(!canon.edge_effective_tag_bits(&canon.edges[0]).is_empty());
    assert!(glob_matches("*mid*", "pre_mid_post"));
    assert!(glob_matches("*_end", "item_end"));
    assert!(!glob_matches("*_end", "item_start"));

    // FilterExpr @enabled & @id
    let f_en = FilterExpr::parse("@enabled=true").unwrap();
    let f_id = FilterExpr::parse("@id=o*").unwrap();
    let q = query_canon(
        &canon,
        &QueryOpts {
            text: "",
            kinds: &[String::from("gate")],
            filters: &[f_en, f_id],
            limit: 10,
            include_neighbors: true,
        },
    );
    assert_eq!(q["total"], 1);
    assert!(q["matches"][0]["neighbors"]["incoming"].is_array());

    // 1-hop neighbors across state, edge, tool, acl, actor, and read_node_resource
    let nb_edge = neighbors_of(&canon, "e1");
    assert!(
        nb_edge
            .incoming
            .iter()
            .any(|l| l.id == "draft" && l.rel == "from")
    );
    assert!(
        nb_edge
            .outgoing
            .iter()
            .any(|l| l.id == "done" && l.rel == "to")
    );
    assert!(
        nb_edge
            .outgoing
            .iter()
            .any(|l| l.id == "retry" && l.rel == "fault_to")
    );
    assert!(
        nb_edge
            .outgoing
            .iter()
            .any(|l| l.id == "ok" && l.rel == "gate")
    );
    assert!(
        nb_edge
            .outgoing
            .iter()
            .any(|l| l.id == "pay" && l.rel == "effect")
    );

    let nb_role = neighbors_of(&canon, "role_op");
    assert!(
        nb_role
            .incoming
            .iter()
            .any(|l| l.id == "bot" && l.rel == "role")
    );
    let nb_bot = neighbors_of(&canon, "bot");
    assert!(
        nb_bot
            .outgoing
            .iter()
            .any(|l| l.id == "role_op" && l.rel == "role")
    );

    let node_res = read_node_resource(&canon, "ok").expect("ok node");
    assert_eq!(node_res["needs"], json!(["score"]));
    assert!(read_node_resource(&canon, "missing").is_none());
}

#[cfg(feature = "otel")]
#[test]
fn positive_otel_helpers_and_kv_decoding() {
    use exert::otel::otlp::parse_kv_pairs;
    use exert::otel::{KeyValue, OtelHub, OtelRing, SeverityNumber};

    for sev in [
        SeverityNumber::Trace,
        SeverityNumber::Debug,
        SeverityNumber::Info,
        SeverityNumber::Warn,
        SeverityNumber::Error,
        SeverityNumber::Fatal,
    ] {
        assert!(!sev.as_str().is_empty());
    }
    let kv_f = KeyValue::float("ratio", 0.5);
    assert_eq!(kv_f.key, "ratio");

    let pairs = parse_kv_pairs("Authorization=Bearer%20abc%2F123, x-tenant=demo");
    assert_eq!(
        pairs,
        vec![
            (
                String::from("Authorization"),
                String::from("Bearer abc/123")
            ),
            (String::from("x-tenant"), String::from("demo")),
        ]
    );

    let mut ring = OtelRing::default();
    ring.clear();
    assert_eq!(ring.stats().buffered_spans, 0);

    let hub = OtelHub::from_env();
    assert_eq!(hub.resource().service_name, "exert");
    assert_eq!(hub.scope().name, "exert.otel");
    assert!(!hub.has_exporter());
}

#[cfg(all(feature = "ffi", target_pointer_width = "64"))]
#[test]
fn negative_ffi_error_paths() {
    let _ffi_guard = FFI_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use exert::unsafe_ffi::{
        OP_CHECK, OP_CLEAR, OP_LOAD, OP_PROBE, OP_RESUME, OP_STEP, alloc, dealloc, exert_call,
    };

    fn call_raw(op: u32, bytes: &[u8]) -> Value {
        let in_ptr = alloc(bytes.len());
        if !bytes.is_empty() {
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), in_ptr, bytes.len()) };
        }
        let mut out_len = 0usize;
        let out_ptr = unsafe { exert_call(op, in_ptr, bytes.len(), &mut out_len) };
        if !bytes.is_empty() {
            unsafe { dealloc(in_ptr, bytes.len()) };
        }
        let val: Value =
            serde_json::from_slice(unsafe { std::slice::from_raw_parts(out_ptr, out_len) })
                .expect("json");
        unsafe { dealloc(out_ptr, out_len) };
        val
    }

    let _ = call_raw(OP_CLEAR, b"");
    assert_eq!(
        call_raw(OP_LOAD, &[0xff, 0xfe])["errors"][0]["code"],
        "E_FFI_UTF8"
    );
    assert_eq!(
        call_raw(OP_LOAD, b"not-json")["errors"][0]["code"],
        "E_SCHEMA_JSON"
    );
    assert_eq!(call_raw(OP_CHECK, b"{}")["errors"][0]["code"], "E_NO_CANON");
    assert_eq!(
        call_raw(OP_PROBE, br#"{"state":"a"}"#)["errors"][0]["code"],
        "E_NO_CANON"
    );
    assert_eq!(
        call_raw(OP_STEP, br#"{"state":"a","event":"e"}"#)["errors"][0]["code"],
        "E_NO_CANON"
    );
    assert_eq!(
        call_raw(OP_RESUME, br#"{"id":"x","envelope":{"data":true}}"#)["errors"][0]["code"],
        "E_NO_SESSION"
    );

    assert!(call_raw(OP_LOAD, br#"{"kind":"gate","id":"g","op":"ok"}"#)["data"].is_object());
    assert_eq!(
        call_raw(OP_CHECK, b"bad")["errors"][0]["code"],
        "E_FFI_JSON"
    );
    assert_eq!(
        call_raw(OP_CHECK, br#"{"filters":["BAD"]}"#)["errors"][0]["code"],
        "E_BAD_FILTER"
    );
    assert_eq!(
        call_raw(OP_PROBE, b"bad")["errors"][0]["code"],
        "E_FFI_JSON"
    );
    assert_eq!(call_raw(OP_STEP, b"bad")["errors"][0]["code"], "E_FFI_JSON");
    let _ = call_raw(OP_CHECK, b"");
    assert_eq!(
        call_raw(OP_RESUME, b"bad")["errors"][0]["code"],
        "E_FFI_JSON"
    );
    let _ = call_raw(OP_CLEAR, b"");
}

#[cfg(feature = "cmd")]
#[test]
fn runner_wall_clock_elapsed_vs_stage_total() {
    let raw = r#"
{"kind":"gate","id":"g1","cmd":["sh","-c","sleep 0.2 && printf '{\"data\":true}'"]}
{"kind":"gate","id":"g2","cmd":["sh","-c","sleep 0.2 && printf '{\"data\":true}'"]}
"#;
    let canon = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "wall.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("valid canon");
    let sess = exert::fsa::Session::check(
        canon,
        vec!["g1".into(), "g2".into()],
        std::collections::BTreeMap::new(),
    );
    let env = exert::runner::run_session_jobs(sess, 2, None);
    let exert::model::Envelope::Data { data } = env else {
        panic!("expected ok envelope, got {env:?}");
    };
    let s1 = data["stage_ms"]["g1"].as_u64().expect("g1 stage_ms");
    let s2 = data["stage_ms"]["g2"].as_u64().expect("g2 stage_ms");
    let stage_total = data["stage_total_ms"].as_u64().expect("stage_total_ms");
    let elapsed = data["elapsed_ms"].as_u64().expect("elapsed_ms");
    assert_eq!(stage_total, s1 + s2);
    assert!(
        s1 >= 150 && s2 >= 150,
        "expected >=150ms each, got s1={s1} s2={s2}"
    );
    assert!(
        elapsed + 80 <= stage_total,
        "expected wall elapsed_ms ({elapsed}) to overlap well below stage_total_ms ({stage_total})"
    );
}

#[cfg(feature = "cmd")]
#[test]
fn runner_work_conserving_pool_avoids_hol_blocking() {
    let sentinel = std::env::temp_dir().join(format!(
        "exert-hol-{}-{}.done",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_file(&sentinel);
    let raw = format!(
        "{}\n{}\n{}\n",
        serde_json::json!({
            "kind": "gate",
            "id": "a_slow",
            "cmd": ["sh", "-c", "sleep 0.5 && : > \"$1\" && printf '{\"data\":true}'", "--", sentinel.to_string_lossy()]
        }),
        serde_json::json!({
            "kind": "gate",
            "id": "b_fast",
            "cmd": ["sh", "-c", "sleep 0.04 && printf '{\"data\":true}'"]
        }),
        serde_json::json!({
            "kind": "gate",
            "id": "c_fast",
            "cmd": ["sh", "-c", "test ! -e \"$1\" && printf '{\"data\":true}'", "--", sentinel.to_string_lossy()]
        }),
    );
    let canon = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "hol.jsonl",
        root: ".",
        content: &raw,
    }])
    .expect("valid canon");
    let sess = exert::fsa::Session::check(
        canon,
        vec!["a_slow".into(), "b_fast".into(), "c_fast".into()],
        std::collections::BTreeMap::new(),
    );
    let env = exert::runner::run_session_jobs(sess, 2, None);
    let _ = std::fs::remove_file(&sentinel);
    assert!(
        env.is_ok(),
        "c_fast should start immediately after b_fast finishes instead of waiting behind a_slow: {env:?}"
    );
}

#[cfg(all(feature = "cmd", feature = "otel"))]
#[test]
fn runner_traced_otel_spans_overlap_real_windows() {
    let raw = r#"
{"kind":"gate","id":"g1","cmd":["sh","-c","sleep 0.5 && printf '{\"data\":true}'"]}
{"kind":"gate","id":"g2","cmd":["sh","-c","sleep 0.12 && printf '{\"data\":true}'"]}
"#;
    let canon = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "otel_overlap.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("valid canon");
    let sess = exert::fsa::Session::check(
        canon,
        vec!["g1".into(), "g2".into()],
        std::collections::BTreeMap::new(),
    );
    let otel = exert::otel::OtelHub::local(64, None);
    let env = exert::runner::run_session_traced(sess, 2, None, &otel);
    let exert::model::Envelope::Data { data } = env else {
        panic!("expected ok envelope, got {env:?}");
    };
    let elapsed = data["elapsed_ms"].as_u64().expect("elapsed_ms");
    let stage_total = data["stage_total_ms"].as_u64().expect("stage_total_ms");
    assert!(
        elapsed < stage_total,
        "expected wall elapsed_ms ({elapsed}) < stage_total_ms ({stage_total})"
    );

    let snap = otel.snapshot_json(16);
    let spans = snap["spans"].as_array().expect("spans array");
    let find_span = |name: &str| {
        spans
            .iter()
            .find(|s| s["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("missing span {name} in {spans:?}"))
    };
    let s1 = find_span("exec.node.g1");
    let s2 = find_span("exec.node.g2");
    let s1_start = s1["start_time_unix_nano"].as_u64().expect("s1 start");
    let s1_end = s1["end_time_unix_nano"].as_u64().expect("s1 end");
    let s2_start = s2["start_time_unix_nano"].as_u64().expect("s2 start");
    let s2_end = s2["end_time_unix_nano"].as_u64().expect("s2 end");

    assert!(
        s1_start < s2_end && s2_start < s1_end,
        "parallel spans must overlap: g1=[{s1_start},{s1_end}] g2=[{s2_start},{s2_end}]"
    );
    assert!(
        s2_end.saturating_add(150_000_000) <= s1_end,
        "g2 end_ns must reflect real finish rather than g1 tail: g1_end={s1_end} g2_end={s2_end}"
    );
}

#[test]
fn strict_unknown_field_fails_with_hint() {
    let raw = r#"
{"kind":"meta","bogus":true}
{"kind":"gate","id":"g1","pool":"heavy","op":"check"}
"#;
    let errs = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "strict.jsonl",
        root: ".",
        content: raw,
    }])
    .expect_err("unknown fields must fail closed");
    assert_eq!(errs.len(), 2);
    for err in errs {
        assert_eq!(err.code, "E_UNKNOWN_FIELD");
        assert!(err.hint.as_deref().is_some_and(|h| !h.is_empty()));
    }
}

#[test]
fn strict_tag_limits_validation_cases() {
    let cases = [
        r#"{"kind":"meta","tag_limits":{"speed":1}}"#,
        r#"{"kind":"meta","tag_limits":{"Speed=slow":1}}"#,
        r#"{"kind":"meta","tag_limits":{"speed=slow":0}}"#,
        r#"{"kind":"meta","tag_limits":{"speed=slow":33}}"#,
        "{\"kind\":\"meta\",\"tag_limits\":{\"speed=slow\":1}}\n{\"kind\":\"meta\",\"tag_limits\":{\"speed=slow\":2}}\n{\"kind\":\"gate\",\"id\":\"g\",\"tags\":{\"speed\":\"slow\"},\"op\":\"ok\"}",
        "{\"kind\":\"meta\",\"tag_limits\":{\"speed=missing\":1}}\n{\"kind\":\"gate\",\"id\":\"g\",\"tags\":{\"speed\":\"slow\"},\"op\":\"ok\"}",
    ];
    for (idx, raw) in cases.iter().enumerate() {
        let errs = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
            name: "lim.jsonl",
            root: ".",
            content: raw,
        }])
        .expect_err(&format!("case {idx} must fail"));
        assert!(!errs.is_empty(), "case {idx} must fail");
        assert_eq!(errs[0].code, "E_TAG_LIMIT", "case {idx}: {:?}", errs[0]);
        assert!(
            errs[0].hint.as_deref().is_some_and(|h| !h.is_empty()),
            "case {idx} missing hint: {:?}",
            errs[0]
        );
    }
}

#[cfg(feature = "cmd")]
#[test]
fn strict_resolve_jobs_and_parse_tag_limit_arg() {
    let auto = exert::runner::resolve_jobs(0).expect("0 auto-sizes");
    assert!((1..=exert::runner::MAX_JOBS).contains(&auto));
    assert_eq!(exert::runner::resolve_jobs(1).unwrap(), 1);
    assert_eq!(
        exert::runner::resolve_jobs(exert::runner::MAX_JOBS).unwrap(),
        exert::runner::MAX_JOBS
    );
    let err = exert::runner::resolve_jobs(exert::runner::MAX_JOBS + 1)
        .expect_err("must reject > MAX_JOBS");
    assert_eq!(err.code, "E_JOBS");
    assert!(err.hint.is_some());

    assert_eq!(
        exert::runner::parse_tag_limit_arg("speed=slow:2").unwrap(),
        ("speed=slow".to_string(), 2)
    );
    for bad in [
        "speed=slow",
        "speed=slow:0",
        "speed=slow:33",
        "speed:1",
        "speed=slow:abc",
    ] {
        let e = exert::runner::parse_tag_limit_arg(bad).expect_err(bad);
        assert_eq!(e.code, "E_TAG_LIMIT");
        assert!(e.hint.is_some());
    }
}

#[cfg(feature = "cmd")]
#[test]
fn runner_tag_limits_cap_slow_nodes_while_fast_overlaps() {
    let raw = r#"
{"kind":"meta","tag_limits":{"speed=slow":1}}
{"kind":"gate","id":"s1","tags":{"speed":"slow"},"cmd":["sh","-c","sleep 0.2 && printf '{\"data\":true}'"]}
{"kind":"gate","id":"s2","tags":{"speed":"slow"},"cmd":["sh","-c","sleep 0.2 && printf '{\"data\":true}'"]}
{"kind":"gate","id":"f1","tags":{"speed":"fast"},"cmd":["sh","-c","sleep 0.15 && printf '{\"data\":true}'"]}
"#;
    let canon = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "cap.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("valid canon");
    let sess = exert::fsa::Session::check(
        canon,
        vec!["s1".into(), "s2".into(), "f1".into()],
        std::collections::BTreeMap::new(),
    );
    let env = exert::runner::run_session_jobs(sess, 3, None);
    let exert::model::Envelope::Data { data } = env else {
        panic!("expected ok envelope, got {env:?}");
    };
    let s1 = data["stage_ms"]["s1"].as_u64().unwrap();
    let s2 = data["stage_ms"]["s2"].as_u64().unwrap();
    let stage_total = data["stage_total_ms"].as_u64().unwrap();
    let elapsed = data["elapsed_ms"].as_u64().unwrap();
    assert!(
        elapsed + 40 >= s1 + s2,
        "speed=slow:1 must serialize s1 ({s1}) and s2 ({s2}), got elapsed={elapsed}"
    );
    assert!(
        elapsed + 60 < stage_total,
        "fast gate must overlap slow gate: elapsed={elapsed} stage_total={stage_total}"
    );
}

#[cfg(all(feature = "cmd", feature = "otel"))]
#[test]
fn runner_continuous_dispatch_and_live_otel_observer() {
    let raw = r#"
{"kind":"gate","id":"a","cmd":["sh","-c","sleep 0.15 && printf '{\"data\":true}'"]}
{"kind":"gate","id":"b","needs":["a"],"cmd":["sh","-c","sleep 0.15 && printf '{\"data\":true}'"]}
{"kind":"gate","id":"x","cmd":["sh","-c","sleep 0.55 && printf '{\"data\":true}'"]}
"#;
    let canon = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "cont.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("valid canon");
    let sess = exert::fsa::Session::check(
        canon,
        vec!["a".into(), "b".into(), "x".into()],
        std::collections::BTreeMap::new(),
    );
    let otel = exert::otel::OtelHub::local(64, None);
    let mut events: Vec<String> = Vec::new();
    let mut mid_run_span_seen = false;
    let mut obs = |ev: exert::runner::RunEvent| match ev {
        exert::runner::RunEvent::RunStart { total, .. } => {
            assert_eq!(total, Some(3));
            events.push("start".to_string());
        }
        exert::runner::RunEvent::NodeDone {
            id, done, total, ..
        } => {
            assert_eq!(total, Some(3));
            let snap = otel.snapshot_json(16);
            let spans = snap["spans"].as_array().expect("spans");
            if id == "a"
                && spans.iter().any(|s| s["name"] == "exec.node.a")
                && !spans.iter().any(|s| s["name"] == "exec.node.x")
            {
                mid_run_span_seen = true;
            }
            events.push(format!("done:{id}:{done}"));
        }
        exert::runner::RunEvent::RunDone { ok, done, .. } => {
            assert!(ok);
            assert_eq!(done, 3);
            events.push("end".to_string());
        }
        _ => {}
    };
    let env = exert::runner::run_session_traced_observed(
        sess,
        2,
        &std::collections::BTreeMap::new(),
        None,
        &otel,
        Some(&mut obs),
    );
    let exert::model::Envelope::Data { data } = env else {
        panic!("expected ok envelope, got {env:?}");
    };
    let elapsed = data["elapsed_ms"].as_u64().expect("elapsed_ms");
    assert!(
        elapsed < 650,
        "continuous dispatch must launch b before x finishes (wave barrier ~700ms): elapsed={elapsed}"
    );
    assert!(
        mid_run_span_seen,
        "span exec.node.a must emit before exec.node.x finishes"
    );
    assert_eq!(events.first().map(String::as_str), Some("start"));
    assert_eq!(events.last().map(String::as_str), Some("end"));
    assert!(events.iter().any(|e| e == "done:a:1"));
}

#[test]
fn fsa_next_ready_calls_orders_errors_deterministically() {
    let raw = r#"
{"kind":"gate","id":"g1","op":"fail_1"}
{"kind":"gate","id":"g2","needs":["g1"],"op":"skip_2"}
{"kind":"gate","id":"g3","op":"fail_3"}
"#;
    let canon = exert::canon::Canon::parse_sources(&[exert::canon::SourceDoc {
        name: "det.jsonl",
        root: ".",
        content: raw,
    }])
    .expect("valid canon");
    let mut sess = exert::fsa::Session::check(
        canon,
        vec!["g1".into(), "g2".into(), "g3".into()],
        std::collections::BTreeMap::new(),
    );
    assert_eq!(sess.check_total_nodes(), Some(3));
    let exert::model::BatchOut::Calls { calls } = sess.next_ready_calls() else {
        panic!("expected calls");
    };
    let ids: Vec<&str> = calls.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, vec!["g1", "g3"]);
    sess.resume(
        "g3",
        exert::model::Envelope::err(vec![exert::model::ExertError::new(
            "E_FAIL",
            Some("g3".into()),
            "boom 3",
        )]),
    )
    .unwrap();
    sess.resume(
        "g1",
        exert::model::Envelope::err(vec![exert::model::ExertError::new(
            "E_FAIL",
            Some("g1".into()),
            "boom 1",
        )]),
    )
    .unwrap();
    let exert::model::BatchOut::Done { result } = sess.next_ready_calls() else {
        panic!("expected done");
    };
    let exert::model::Envelope::Errors { errors } = result else {
        panic!("expected errors");
    };
    let err_ids: Vec<Option<&str>> = errors.iter().map(|e| e.id.as_deref()).collect();
    assert_eq!(err_ids, vec![Some("g1"), Some("g3")]);
}

#[test]
fn negative_cross_kind_override_rejected() {
    let base = format!(
        "{}\n{}\n",
        serde_json::json!({"kind": "fact", "id": "shared_id", "default": 1}),
        serde_json::json!({"kind": "tool", "id": "exec_id", "op": "host_tool"}),
    );
    let patch = format!(
        "{}\n{}\n",
        serde_json::json!({"kind": "gate", "id": "shared_id", "override": true, "op": "host_gate"}),
        serde_json::json!({"kind": "gate", "id": "exec_id", "override": true, "op": "host_gate"}),
    );
    let errs = Canon::parse_sources(&[
        SourceDoc {
            name: "base.jsonl",
            root: ".",
            content: &base,
        },
        SourceDoc {
            name: "patch.jsonl",
            root: ".",
            content: &patch,
        },
    ])
    .expect_err("cross-kind overrides must fail closed");
    assert_eq!(errs.len(), 2);
    assert_eq!(errs[0].code, "E_OVERLAY_KIND");
    assert_eq!(errs[0].id.as_deref(), Some("shared_id"));
    assert!(errs[0].hint.as_deref().unwrap_or("").contains("fact"));
    assert_eq!(errs[1].code, "E_OVERLAY_KIND");
    assert_eq!(errs[1].id.as_deref(), Some("exec_id"));
    assert!(errs[1].hint.as_deref().unwrap_or("").contains("tool"));
}

#[cfg(feature = "otel-core")]
#[test]
fn positive_and_negative_w3c_traceparent_parsing() {
    use exert::otel::{TraceContext, format_traceparent, parse_traceparent};

    let raw = "  00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01  ";
    let parsed = parse_traceparent(raw).expect("valid traceparent");
    assert_eq!(
        parsed,
        TraceContext {
            trace_id: String::from("4bf92f3577b34da6a3ce929d0e0e4736"),
            span_id: String::from("00f067aa0ba902b7"),
            trace_flags: 0x01,
        }
    );
    assert_eq!(
        parsed.to_traceparent(),
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
    );
    assert_eq!(
        format_traceparent(&parsed.trace_id, &parsed.span_id, 0x00),
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-00"
    );

    for bad in [
        "",
        "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
        "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
        "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
        "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
        "00-4bf92f3577b34da6a3ce929d0e0e473-00f067aa0ba902b7-01",
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b-01",
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-1",
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-extra",
        "00-4bf92f3577b34da6a3ce929d0e0e473g-00f067aa0ba902b7-01",
    ] {
        assert!(
            parse_traceparent(bad).is_none(),
            "expected invalid traceparent '{bad}' to be rejected"
        );
    }
}

#[cfg(all(feature = "cmd", feature = "otel", unix))]
#[test]
fn positive_runner_propagates_traceparent_to_span_and_subprocess() {
    use exert::otel::{OtelHub, TraceContext, parse_traceparent};
    use std::collections::BTreeMap;

    let src = format!(
        "{}\n{}\n",
        serde_json::json!({
            "kind": "gate",
            "id": "tp_auto",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
        }),
        serde_json::json!({
            "kind": "gate",
            "id": "tp_explicit",
            "cmd": ["sh", "-c", r#"printf '{"tp":"%s"}' "$TRACEPARENT""#],
            "env": {
                "TRACEPARENT": "00-ffffffffffffffffffffffffffffffff-eeeeeeeeeeeeeeee-00"
            },
        }),
    );
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "tp.jsonl",
        root: ".",
        content: &src,
    }])
    .expect("parse");
    let sess = Session::check(
        canon,
        vec![String::from("tp_auto"), String::from("tp_explicit")],
        BTreeMap::new(),
    );
    let parent = TraceContext {
        trace_id: String::from("4bf92f3577b34da6a3ce929d0e0e4736"),
        span_id: String::from("00f067aa0ba902b7"),
        trace_flags: 0x01,
    };
    let otel = OtelHub::local(64, None);
    let env = exert::runner::run_session_traced_with_parent(
        sess,
        2,
        &BTreeMap::new(),
        None,
        (&otel, Some(&parent)),
        None,
    );
    let exert::model::Envelope::Data { data } = env else {
        panic!("expected ok envelope, got {env:?}");
    };

    let auto_tp = data["results"]["tp_auto"]["tp"]
        .as_str()
        .expect("tp_auto stdout tp");
    let explicit_tp = data["results"]["tp_explicit"]["tp"]
        .as_str()
        .expect("tp_explicit stdout tp");
    assert_eq!(
        explicit_tp,
        "00-ffffffffffffffffffffffffffffffff-eeeeeeeeeeeeeeee-00"
    );

    let child_ctx = parse_traceparent(auto_tp).expect("valid child TRACEPARENT");
    assert_eq!(child_ctx.trace_id, parent.trace_id);
    assert_eq!(child_ctx.trace_flags, 0x01);
    assert_ne!(child_ctx.span_id, parent.span_id);

    let snap = otel.snapshot_json(16);
    let spans = snap["spans"].as_array().expect("spans");
    let s_auto = spans
        .iter()
        .find(|s| s["name"].as_str() == Some("exec.node.tp_auto"))
        .expect("exec.node.tp_auto span");
    assert_eq!(s_auto["trace_id"].as_str(), Some(parent.trace_id.as_str()));
    assert_eq!(
        s_auto["parent_span_id"].as_str(),
        Some(parent.span_id.as_str())
    );
    assert_eq!(s_auto["span_id"].as_str(), Some(child_ctx.span_id.as_str()));
}
