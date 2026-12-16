use exert::{CallReq, Canon, Envelope, ExertError, Handler, Session, SourceDoc, StepOut};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const RULES_JSONL: &str = r#"{"$schema":"../../schemas/exert.v1.json","kind":"meta","root":"."}
{"kind":"fact","id":"order","default":{"amount_cents":2500,"currency":"USD"},"desc":"Order payload"}
{"kind":"gate","id":"gate.limit","op":"check_limit","args":["$order"],"desc":"Host-evaluated amount gate"}
{"kind":"tool","id":"tool.receipt","op":"emit_receipt","args":["$order"],"desc":"Phase-2 receipt effect"}
{"kind":"edge","id":"edge.pay","from":"pending","on":"pay","to":"paid","gates":["gate.limit"],"effects":["tool.receipt"]}
"#;

fn eval_host_call(req: &CallReq) -> Envelope {
    match &req.handler {
        Handler::Op { op, args } if op == "check_limit" => {
            let amount = args
                .first()
                .and_then(|o| o.get("amount_cents"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if amount <= 10_000 {
                Envelope::ok(json!({ "ok": true, "amount_cents": amount }))
            } else {
                Envelope::err(vec![ExertError::new(
                    "E_LIMIT_EXCEEDED",
                    Some(req.id.clone()),
                    "order exceeds 10,000 cents limit",
                )])
            }
        }
        Handler::Op { op, args } if op == "emit_receipt" => {
            Envelope::ok(json!({ "paid": true, "order": args.first() }))
        }
        other => Envelope::err(vec![ExertError::new(
            "E_UNKNOWN_HANDLER",
            Some(req.id.clone()),
            format!("unhandled handler: {other:?}"),
        )]),
    }
}

fn main() {
    let docs = [SourceDoc {
        name: "order.jsonl",
        root: ".",
        content: RULES_JSONL,
    }];
    let canon = Canon::parse_sources(&docs).expect("valid canon");
    canon.validate().expect("valid DAG/FSA");

    let mut facts = BTreeMap::new();
    facts.insert(
        String::from("order"),
        json!({ "amount_cents": 2500, "currency": "USD" }),
    );

    let mut session = Session::step(
        canon,
        String::from("pending"),
        String::from("pay"),
        facts,
        false,
    );

    loop {
        match session.next_action() {
            StepOut::Call { call } => {
                let env = eval_host_call(&call);
                session.resume(&call.id, env).expect("resume succeeds");
            }
            StepOut::Done { result } => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&result).expect("serialize envelope")
                );
                break;
            }
        }
    }
}
