use exert::bitset::FilterExpr;
use exert::canon::{Canon, SourceDoc};
use exert::fsa::Session;
use exert::model::{Envelope, StepOut};
use exert::query::{QueryOpts, query_canon};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[test]
fn bench_core_workloads() {
    // 1. Parse + tag-intern + Kahn validate 401-node DAG
    let mut big =
        String::from("{\"kind\":\"meta\"}\n{\"kind\":\"fact\",\"id\":\"f0\",\"default\":1}\n");
    for i in 0..200 {
        let speed = if i % 2 == 0 { "fast" } else { "slow" };
        big.push_str(&format!(
            "{{\"kind\":\"tool\",\"id\":\"t{i}\",\"op\":\"noop\",\"args\":[\"$f0\"],\"tags\":{{\"speed\":\"{speed}\",\"stack\":[\"rust\"]}}}}\n"
        ));
    }
    for i in 0..200 {
        let speed = if i % 2 == 0 { "fast" } else { "slow" };
        big.push_str(&format!(
            "{{\"kind\":\"gate\",\"id\":\"g{i}\",\"op\":\"ok\",\"args\":[\"$t{i}\"],\"tags\":{{\"speed\":\"{speed}\",\"stack\":[\"rust\",\"web\"]}}}}\n"
        ));
    }

    let t0 = Instant::now();
    let parse_iters = 50_u64;
    let mut parsed_fp = String::new();
    let mut last_canon = None;
    for _ in 0..parse_iters {
        let c = Canon::parse_sources(&[SourceDoc {
            name: "bench.jsonl",
            root: ".",
            content: &big,
        }])
        .expect("parse");
        parsed_fp = c.validate().expect("validate").fingerprint;
        last_canon = Some(c);
    }
    let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let parse_ops = (parse_iters as f64 / (parse_ms / 1000.0)).round() as u64;

    // 2. FSA probe + step throughput (2,000 transitions)
    let fsa_raw = r#"
{"kind":"fact","id":"amt"}
{"kind":"gate","id":"ok","op":"lte","args":["$amt",5000]}
{"kind":"tool","id":"eff","op":"pay","args":["$amt"]}
{"kind":"edge","id":"e1","from":"review","on":"submit","to":"done","gates":["ok"],"effects":["eff"]}
"#;
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "fsa.jsonl",
        root: ".",
        content: fsa_raw,
    }])
    .expect("parse");
    let mut facts = BTreeMap::new();
    facts.insert("amt".into(), json!(1000));

    let t1 = Instant::now();
    let step_iters = 2_000_u64;
    for _ in 0..step_iters {
        let mut s = Session::step(
            canon.clone(),
            "review".into(),
            "submit".into(),
            facts.clone(),
            false,
        );
        loop {
            match s.next_action() {
                StepOut::Call { call } => {
                    s.resume(&call.id, Envelope::ok(json!(true)))
                        .expect("resume");
                }
                StepOut::Done { result } => {
                    assert!(result.is_ok());
                    break;
                }
            }
        }
    }
    let step_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let step_ops = (step_iters as f64 / (step_ms / 1000.0)).round() as u64;

    // 3. Bitset tag-filter + 1-hop query throughput (200 queries over 401 nodes)
    let big_canon = last_canon.expect("canon");
    let filters = vec![
        FilterExpr::parse("speed=fast").expect("f1"),
        FilterExpr::parse("stack=web").expect("f2"),
    ];
    let t2 = Instant::now();
    let query_iters = 200_u64;
    for _ in 0..query_iters {
        let q = query_canon(
            &big_canon,
            &QueryOpts {
                text: "g1",
                kinds: &[String::from("gate")],
                filters: &filters,
                limit: 10,
                include_neighbors: true,
            },
        );
        assert!(q["total"].as_u64().unwrap() >= 1);
    }
    let query_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let query_ops = (query_iters as f64 / (query_ms / 1000.0)).round() as u64;

    let frag_dir = Path::new("target/.cache/exert/fragments");
    fs::create_dir_all(frag_dir).expect("mkdir fragments");
    let md = format!(
        "| Workload | Throughput | Elapsed | Detail |\n\
         | :--- | ---: | ---: | :--- |\n\
         | 1. Parse + tag-bitset + Kahn validate (401 nodes x {parse_iters}) | `{} runs/s` | `{parse_ms:.2} ms` | `fp={}` |\n\
         | 2. Two-phase FSA step ({step_iters} transitions) | `{} steps/s` | `{step_ms:.2} ms` | `gates+effects=2` |\n\
         | 3. Tag-bitset + 1-hop query ({query_iters} queries / 401 nodes) | `{} queries/s` | `{query_ms:.2} ms` | `SmallBitSet` |\n",
        fmt_num(parse_ops),
        &parsed_fp[..8],
        fmt_num(step_ops),
        fmt_num(query_ops),
    );
    fs::write(frag_dir.join("bench-exert-core.md"), md).expect("write bench fragment");
}
