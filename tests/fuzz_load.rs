//! Deterministic structure/byte fuzzers and multi-thread concurrency/CAS load tests.

use exert::bitset::FilterExpr;
use exert::canon::{Canon, SourceDoc};
#[cfg(feature = "conv")]
use exert::conv::{Format, detect_format, transduce};
use serde_json::json;

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn range(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() as usize) % n
        }
    }

    fn ascii_str(&mut self, max_len: usize) -> String {
        let len = self.range(max_len + 1);
        let alphabet = b"abcdefghijklmnopqrstuvwxyz0123456789_-.:/$[]{},\"'<>\\=\n ";
        let mut out = String::with_capacity(len);
        for _ in 0..len {
            out.push(alphabet[self.range(alphabet.len())] as char);
        }
        out
    }
}

#[test]
fn fuzz_canon_parse_and_validate_never_panics() {
    let mut rng = Rng(0x0000_0000_0060_0600_u64 ^ 0x9e37_79b9_7f4a_7c15);
    let kinds = [
        "meta", "state", "fact", "tool", "gate", "edge", "upstream", "decision", "acl", "actor",
        "bogus",
    ];
    for case in 0..400 {
        let mut doc = String::new();
        let rows = 1 + rng.range(6);
        for r in 0..rows {
            if rng.range(4) == 0 {
                doc.push_str(&rng.ascii_str(96));
                doc.push('\n');
                continue;
            }
            let kind = kinds[rng.range(kinds.len())];
            let id = format!("id_{case}_{r}");
            let tag_val = if rng.range(2) == 0 {
                json!("fast")
            } else {
                json!(["rust", "web"])
            };
            let row = json!({
                "kind": kind,
                "id": id,
                "enabled": rng.range(2) == 0,
                "from": "s0",
                "on": "ev",
                "to": "s1",
                "op": "noop",
                "gates": ["id_0_0"],
                "needs": ["id_0_1"],
                "tags": { "speed": tag_val }
            });
            doc.push_str(&row.to_string());
            doc.push('\n');
        }
        if let Ok(canon) = Canon::parse_sources(&[SourceDoc {
            name: "fuzz.jsonl",
            root: ".",
            content: &doc,
        }]) {
            let _ = canon.validate();
        }
    }
}

#[cfg(feature = "conv")]
#[test]
fn fuzz_conv_transduce_never_panics() {
    let mut rng = Rng(0xdead_beef_cafe_babe);
    let seeds = [
        "<definitions><process><startEvent id=\"a\"/><sequenceFlow sourceRef=\"a\" targetRef=\"b\"/></process></definitions>",
        "<definitions><decision><decisionTable><rule><inputEntry><text>1</text></inputEntry></rule></decisionTable></decision></definitions>",
        "{\"StartAt\":\"A\",\"States\":{\"A\":{\"Type\":\"Pass\",\"Next\":\"B\"}}}",
        "name: ci\njobs:\n  test:\n    steps:\n      - run: echo ok\n",
    ];
    let fmts = [
        Format::Exert,
        Format::Bpmn,
        Format::Dmn,
        Format::Cmmn,
        Format::Asl,
        Format::Gha,
    ];
    for _ in 0..250 {
        let mut s = seeds[rng.range(seeds.len())].to_string();
        if !s.is_empty() {
            let mut bytes = s.into_bytes();
            let mutations = 1 + rng.range(6);
            for _ in 0..mutations {
                let idx = rng.range(bytes.len());
                bytes[idx] = (rng.next_u64() & 0x7f) as u8;
            }
            s = String::from_utf8_lossy(&bytes).into_owned();
        }
        let _ = detect_format(&s);
        let to = fmts[rng.range(fmts.len())];
        let _ = transduce(&s, None, to);
    }
}

#[test]
fn fuzz_filters_and_dotenv_never_panic() {
    let mut rng = Rng(0x1234_5678_9abc_def0);
    for _ in 0..400 {
        let s = rng.ascii_str(48);
        let _ = FilterExpr::parse(&s);
        #[cfg(feature = "mcp")]
        {
            let _ = exert::serve::env_store::parse_dotenv(&s);
        }
    }
}

#[cfg(feature = "mcp")]
#[test]
fn load_bounded_http_limits_and_concurrent_cas_race() {
    use exert::serve::http::{bind_http_listener, serve_http_loop};
    use exert::serve::session::SessionHub;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Duration;

    fn raw_req(addr: SocketAddr, req: &str) -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        s.write_all(req.as_bytes()).expect("write");
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    let tmp = std::env::temp_dir().join(format!("exert_load_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let f1 = tmp.join("01-base.jsonl");
    let f2 = tmp.join("02-extra.jsonl");
    fs::write(
        &f1,
        "{\"kind\":\"gate\",\"id\":\"g1\",\"tags\":{\"speed\":\"fast\"},\"cmd\":[\"true\"]}\n",
    )
    .unwrap();
    fs::write(
        &f2,
        "{\"kind\":\"gate\",\"id\":\"g2\",\"tags\":{\"speed\":\"fast\"},\"cmd\":[\"true\"]}\n",
    )
    .unwrap();

    let hub = SessionHub::open(vec![tmp.display().to_string()]).expect("open dir");
    let csrf = hub.csrf_token.clone();
    let initial_fp = hub.canon_snapshot().fingerprint.clone();

    let (listener, addr) = bind_http_listener(Some(0)).expect("bind");
    let hub_srv = Arc::clone(&hub);
    thread::spawn(move || serve_http_loop(hub_srv, listener));

    // 1. Header > 16 KiB -> 431; Body Content-Length > 8 MiB -> 413; Evil Origin -> 403
    let huge_hdr = format!(
        "GET /admin/canon HTTP/1.1\r\nHost: localhost\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(17 * 1024)
    );
    assert!(raw_req(addr, &huge_hdr).starts_with("HTTP/1.1 431"));

    let huge_body =
        "POST /admin/check HTTP/1.1\r\nHost: localhost\r\nContent-Length: 9000000\r\n\r\n";
    assert!(raw_req(addr, huge_body).starts_with("HTTP/1.1 413"));

    let bad_origin = format!(
        "POST /admin/check HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\nX-Exert-Csrf: {csrf}\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    assert!(raw_req(addr, &bad_origin).starts_with("HTTP/1.1 403"));

    // 2. Concurrent multi-file CAS race on f2: 8 writers with same fingerprint -> exactly 1 wins (200), 7 get 409
    let f2_path = f2.display().to_string();
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let csrf_c = csrf.clone();
            let fp_c = initial_fp.clone();
            let f2_c = f2_path.clone();
            thread::spawn(move || {
                let body = json!({
                    "fingerprint": fp_c,
                    "file": f2_c,
                    "content": format!("{{\"kind\":\"gate\",\"id\":\"g2\",\"tags\":{{\"speed\":\"fast\"}},\"desc\":\"w{i}\",\"cmd\":[\"true\"]}}\n")
                })
                .to_string();
                let req = format!(
                    "POST /admin/save HTTP/1.1\r\nHost: localhost\r\nX-Exert-Csrf: {csrf_c}\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let resp = raw_req(addr, &req);
                resp.lines().next().unwrap_or("").to_string()
            })
        })
        .collect();
    let statuses: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let wins = statuses
        .iter()
        .filter(|s| s.starts_with("HTTP/1.1 200"))
        .count();
    let conflicts = statuses
        .iter()
        .filter(|s| s.starts_with("HTTP/1.1 409"))
        .count();
    assert_eq!(wins, 1, "exactly one CAS writer must succeed: {statuses:?}");
    assert_eq!(
        conflicts, 7,
        "all other CAS writers must get 409: {statuses:?}"
    );

    // 3. Concurrent read/check burst (12 parallel clients)
    let readers: Vec<_> = (0..12)
        .map(|i| {
            let csrf_c = csrf.clone();
            thread::spawn(move || {
                if i % 2 == 0 {
                    let r = raw_req(addr, "GET /admin/otel/buffer?limit=20 HTTP/1.1\r\nHost: localhost\r\n\r\n");
                    assert!(r.starts_with("HTTP/1.1 200"));
                } else {
                    let body = r#"{"filters":["speed=fast"],"jobs":2}"#;
                    let req = format!(
                        "POST /admin/check HTTP/1.1\r\nHost: localhost\r\nX-Exert-Csrf: {csrf_c}\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let r = raw_req(addr, &req);
                    assert!(r.starts_with("HTTP/1.1 200"));
                }
            })
        })
        .collect();
    for h in readers {
        h.join().unwrap();
    }

    thread::sleep(Duration::from_millis(50));
    assert_eq!(hub.active_conns.load(Ordering::Relaxed), 0);
    let _ = fs::remove_dir_all(&tmp);
}
