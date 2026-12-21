#![cfg(feature = "conv")]

use exert::canon::{Canon, SourceDoc};
use exert::conv::{Format, detect_format, transduce};

const SAMPLE_BPMN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL">
  <bpmn:process id="loan_proc" isExecutable="true">
    <bpmn:startEvent id="draft" name="Draft"/>
    <bpmn:serviceTask id="disburse" name="Disburse Funds"/>
    <bpmn:task id="manual_retry" name="Manual Retry"/>
    <bpmn:boundaryEvent id="err_bank" attachedToRef="disburse"/>
    <bpmn:sequenceFlow id="f_approve" name="approve" sourceRef="draft" targetRef="disburse">
      <bpmn:conditionExpression>amount &lt;= 5000</bpmn:conditionExpression>
    </bpmn:sequenceFlow>
    <bpmn:sequenceFlow id="f_fault" sourceRef="err_bank" targetRef="manual_retry"/>
  </bpmn:process>
</bpmn:definitions>"#;

const SAMPLE_DMN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<definitions xmlns="https://www.omg.org/spec/DMN/20191111/MODEL/">
  <decision id="credit_tier">
    <decisionTable hitPolicy="FIRST">
      <input id="i1" label="score"/>
      <output id="o1" label="tier"/>
      <rule id="r_gold">
        <inputEntry><text>&gt;= 750</text></inputEntry>
        <outputEntry><text>gold</text></outputEntry>
      </rule>
      <rule id="r_std">
        <inputEntry><text>&lt; 750</text></inputEntry>
        <outputEntry><text>standard</text></outputEntry>
      </rule>
    </decisionTable>
  </decision>
</definitions>"#;

const SAMPLE_CMMN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<definitions xmlns="http://www.omg.org/spec/CMMN/20151109/MODEL">
  <case id="claim_case">
    <casePlanModel id="plan_1">
      <planItem id="pi_review" definitionRef="review_task">
        <entryCriterion sentryRef="s_docs"/>
      </planItem>
      <sentry id="s_docs"><ifPart><condition>docs_uploaded</condition></ifPart></sentry>
      <humanTask id="review_task" name="Review Claim"/>
    </casePlanModel>
  </case>
</definitions>"#;

const SAMPLE_ASL: &str = r#"{
  "StartAt": "CheckAmount",
  "States": {
    "CheckAmount": {
      "Type": "Choice",
      "Choices": [{ "Variable": "$.ok", "BooleanEquals": true, "Next": "Pay" }],
      "Default": "Reject"
    },
    "Pay": {
      "Type": "Task",
      "Resource": "arn:aws:lambda:pay",
      "Catch": [{ "ErrorEquals": ["States.ALL"], "Next": "Refund" }],
      "Next": "Done"
    },
    "Reject": { "Type": "Succeed" },
    "Refund": { "Type": "Succeed" },
    "Done": { "Type": "Succeed" }
  }
}"#;

const SAMPLE_GHA: &str = r#"name: ci
on: [push]
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - name: Checkout
        uses: actions/checkout@v4
      - name: Test
        run: cargo test --all-features
  deploy:
    needs: [build]
    runs-on: ubuntu-latest
    steps:
      - name: Ship
        run: ./scripts/ship.sh
"#;

fn assert_valid_exert(jsonl: &str) -> Canon {
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "transduced.jsonl",
        root: ".",
        content: jsonl,
    }])
    .expect("valid exert jsonl");
    canon.validate().expect("valid exert graph");
    canon
}

#[test]
fn positive_bpmn_roundtrip_and_cross_format_to_asl() {
    assert_eq!(detect_format(SAMPLE_BPMN).unwrap(), Format::Bpmn);
    let exert_jsonl = transduce(SAMPLE_BPMN, None, Format::Exert).expect("bpmn->exert");
    let canon = assert_valid_exert(&exert_jsonl);
    assert_eq!(canon.initial.as_deref(), Some("draft"));
    assert_eq!(canon.edges[0].fault_to.as_deref(), Some("manual_retry"));

    let bpmn_back =
        transduce(&exert_jsonl, Some(Format::Exert), Format::Bpmn).expect("exert->bpmn");
    assert!(bpmn_back.contains("<startEvent id=\"draft\""));
    assert!(bpmn_back.contains("boundaryEvent"));

    // Cross-format: BPMN -> Exert -> ASL -> Exert
    let asl = transduce(&exert_jsonl, None, Format::Asl).expect("exert->asl");
    let back_exert = transduce(&asl, None, Format::Exert).expect("asl->exert");
    assert_valid_exert(&back_exert);
}

#[test]
fn positive_dmn_roundtrip_preserves_hit_order_priority() {
    assert_eq!(detect_format(SAMPLE_DMN).unwrap(), Format::Dmn);
    let exert_jsonl = transduce(SAMPLE_DMN, None, Format::Exert).expect("dmn->exert");
    let canon = assert_valid_exert(&exert_jsonl);
    assert_eq!(canon.facts.len(), 1);
    assert_eq!(canon.edges.len(), 2);
    assert!(canon.edges[0].priority > canon.edges[1].priority);

    let dmn_back = transduce(&exert_jsonl, None, Format::Dmn).expect("exert->dmn");
    assert!(dmn_back.contains("<decision id=\"credit_tier\">"));
    assert!(dmn_back.contains("<outputEntry><text>gold</text></outputEntry>"));
}

#[test]
fn positive_cmmn_roundtrip_preserves_sentries_and_plan_items() {
    assert_eq!(detect_format(SAMPLE_CMMN).unwrap(), Format::Cmmn);
    let exert_jsonl = transduce(SAMPLE_CMMN, None, Format::Exert).expect("cmmn->exert");
    let canon = assert_valid_exert(&exert_jsonl);
    assert_eq!(canon.edges.len(), 1);
    assert_eq!(canon.edges[0].gates, vec!["sentry_s_docs"]);
    assert_eq!(canon.edges[0].effects, vec!["cmmn_review_task"]);

    let cmmn_back = transduce(&exert_jsonl, None, Format::Cmmn).expect("exert->cmmn");
    assert!(cmmn_back.contains("<case id=\"claim_case\">"));
    assert!(cmmn_back.contains("entryCriterion"));
}

#[test]
fn positive_asl_roundtrip_preserves_choice_task_and_catch() {
    assert_eq!(detect_format(SAMPLE_ASL).unwrap(), Format::Asl);
    let exert_jsonl = transduce(SAMPLE_ASL, None, Format::Exert).expect("asl->exert");
    let canon = assert_valid_exert(&exert_jsonl);
    assert_eq!(canon.initial.as_deref(), Some("CheckAmount"));
    assert!(
        canon
            .edges
            .iter()
            .any(|e| e.fault_to.as_deref() == Some("Refund"))
    );

    let asl_back = transduce(&exert_jsonl, None, Format::Asl).expect("exert->asl");
    assert!(asl_back.contains("\"StartAt\": \"CheckAmount\""));
    assert!(asl_back.contains("\"Type\": \"Choice\""));
    assert!(asl_back.contains("\"Catch\""));
}

#[test]
fn positive_gha_roundtrip_preserves_steps_and_needs() {
    assert_eq!(detect_format(SAMPLE_GHA).unwrap(), Format::Gha);
    let exert_jsonl = transduce(SAMPLE_GHA, None, Format::Exert).expect("gha->exert");
    let canon = assert_valid_exert(&exert_jsonl);
    assert!(canon.execs.contains_key("build_test"));
    assert!(canon.execs.contains_key("deploy_ship"));
    assert!(
        canon
            .edges
            .iter()
            .any(|e| e.from == "build" && e.to == "deploy")
    );

    let gha_back = transduce(&exert_jsonl, None, Format::Gha).expect("exert->gha");
    assert!(gha_back.contains("cargo test --all-features"));
    assert!(gha_back.contains("uses: actions/checkout@v4"));
}

#[test]
fn negative_conv_malformed_inputs_and_unknown_formats() {
    assert!(Format::parse("nope").is_none());
    assert!(detect_format("plain unformatted text").is_err());
    assert!(transduce("<unclosed", Some(Format::Bpmn), Format::Exert).is_err());
    assert!(transduce("<a></b>", Some(Format::Bpmn), Format::Exert).is_err());
    assert!(transduce("<definitions/>", Some(Format::Dmn), Format::Exert).is_err());
    assert!(transduce("{bad json", Some(Format::Asl), Format::Exert).is_err());
    assert!(transduce("name: empty\n", Some(Format::Gha), Format::Exert).is_err());
}

#[test]
fn positive_conv_format_aliases_and_xml_edge_cases() {
    for (alias, expected) in [
        ("exert", Format::Exert),
        ("jsonl", Format::Exert),
        ("bpmn", Format::Bpmn),
        ("dmn", Format::Dmn),
        ("cmmn", Format::Cmmn),
        ("asl", Format::Asl),
        ("gha", Format::Gha),
        ("yml", Format::Gha),
    ] {
        assert_eq!(Format::parse(alias), Some(expected));
    }

    let xml_with_extras = r#"<?xml version="1.0"?>
<!-- header comment -->
<definitions>
  <process id="p1">
    <startEvent id="s1"/>
    <task id="t1"/>
    <sequenceFlow id="f1" name="a &amp; b" sourceRef="s1" targetRef="t1">
      <conditionExpression><![CDATA[x > 1 && y < 2]]></conditionExpression>
    </sequenceFlow>
  </process>
</definitions>"#;
    let exert_jsonl =
        transduce(xml_with_extras, Some(Format::Bpmn), Format::Exert).expect("parse cdata");
    assert!(exert_jsonl.contains("x > 1 && y < 2"));
    let back = transduce(&exert_jsonl, Some(Format::Exert), Format::Bpmn).expect("escape back");
    assert!(back.contains("&amp;"));
    assert!(back.contains("&lt;"));
    assert!(back.contains("&gt;"));
}

#[test]
fn positive_conv_aliases_cdata_and_asl_pass() {
    for (alias, expected) in [
        ("exert", Format::Exert),
        ("jsonl", Format::Exert),
        ("bpmn", Format::Bpmn),
        ("dmn", Format::Dmn),
        ("cmmn", Format::Cmmn),
        ("asl", Format::Asl),
        ("gha", Format::Gha),
        ("yaml", Format::Gha),
        ("yml", Format::Gha),
    ] {
        assert_eq!(Format::parse(alias), Some(expected));
    }

    // CDATA, comments, and XML special-character escaping (& < > " ')
    let xml = r#"<?xml version="1.0"?>
<!-- comment -->
<definitions>
  <process id="p1">
    <startEvent id="s1"/>
    <task id="t1"/>
    <sequenceFlow id="f1" name="a &amp; &apos;b&apos;" sourceRef="s1" targetRef="t1">
      <conditionExpression><![CDATA[x > 1 && y < 2 && z == "ok"]]></conditionExpression>
    </sequenceFlow>
  </process>
</definitions>"#;
    let jsonl = transduce(xml, Some(Format::Bpmn), Format::Exert).expect("bpmn cdata");
    let back = transduce(&jsonl, Some(Format::Exert), Format::Bpmn).expect("escape back");
    assert!(back.contains("&amp;"));
    assert!(back.contains("&lt;"));
    assert!(back.contains("&gt;"));
    assert!(back.contains("&quot;"));
    assert!(back.contains("&apos;"));

    // ASL Pass + terminal END roundtrip and invalid Exert input error path
    let asl_pass = r#"{"StartAt":"Init","States":{"Init":{"Type":"Pass","Next":"Work"},"Work":{"Type":"Task","Resource":"op.work","End":true}}}"#;
    let pass_jsonl = transduce(asl_pass, Some(Format::Asl), Format::Exert).expect("asl pass");
    let pass_back = transduce(&pass_jsonl, Some(Format::Exert), Format::Asl).expect("to asl");
    assert!(pass_back.contains("\"End\": true"));

    assert!(transduce("not-valid-jsonl\n", Some(Format::Exert), Format::Bpmn).is_err());
}

#[test]
fn edge_conv_fallbacks_for_asl_dmn_and_bpmn() {
    // ASL: missing StartAt / States errors
    assert!(transduce(r#"{"States":{}}"#, Some(Format::Asl), Format::Exert).is_err());
    assert!(transduce(r#"{"StartAt":"A"}"#, Some(Format::Asl), Format::Exert).is_err());

    // ASL: Task without Resource/Next, Choice without Next, and to_asl with cmd tool + empty records
    let minimal_asl =
        r#"{"StartAt":"T","States":{"T":{"Type":"Task"},"C":{"Type":"Choice","Choices":[{}]}}}"#;
    let asl_jsonl = transduce(minimal_asl, Some(Format::Asl), Format::Exert).expect("minimal asl");
    assert!(asl_jsonl.contains("\"to\":\"END\""));

    let cmd_exert = "{\"kind\":\"tool\",\"id\":\"t_cmd\",\"cmd\":[\"echo\",\"hi\"]}\n\
                     {\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"A\",\"on\":\"go\",\"to\":\"B\",\"effects\":[\"t_cmd\"]}\n";
    let asl_from_cmd = transduce(cmd_exert, Some(Format::Exert), Format::Asl).expect("cmd to asl");
    assert!(asl_from_cmd.contains("\"Resource\": \"echo hi\""));

    let empty_asl =
        transduce("{\"kind\":\"meta\"}\n", Some(Format::Exert), Format::Asl).expect("empty asl");
    assert!(empty_asl.contains("\"StartAt\": \"Start\""));

    // DMN: anonymous input/rule, bare inputEntry without <text>, empty outputEntry
    let sparse_dmn = r#"<definitions><decision><decisionTable>
      <input/>
      <rule><inputEntry>x &gt; 0</inputEntry><outputEntry/></rule>
    </decisionTable></decision></definitions>"#;
    let dmn_jsonl = transduce(sparse_dmn, Some(Format::Dmn), Format::Exert).expect("sparse dmn");
    assert!(dmn_jsonl.contains("\"id\":\"in_0\""));
    assert!(dmn_jsonl.contains("\"id\":\"rule_0\""));
    assert!(dmn_jsonl.contains("\"to\":\"out_0\""));

    // DMN: to_dmn with no Fact, numeric gate arg, and edge referencing unmapped gate
    let no_fact_exert = "{\"kind\":\"gate\",\"id\":\"g_num\",\"op\":\"lte\",\"args\":[5000]}\n\
                         {\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"d\",\"on\":\"ev\",\"to\":\"ok\",\"gates\":[\"g_num\"]}\n\
                         {\"kind\":\"edge\",\"id\":\"e2\",\"from\":\"d\",\"on\":\"ev\",\"to\":\"fb\",\"gates\":[\"unmapped\"]}\n";
    let dmn_out =
        transduce(no_fact_exert, Some(Format::Exert), Format::Dmn).expect("to_dmn fallback");
    assert!(dmn_out.contains("label=\"guard\""));
    assert!(dmn_out.contains("<text>5000</text>"));
    assert!(dmn_out.contains("<text>unmapped</text>"));

    // BPMN: anonymous sequenceFlow + to_bpmn without Meta initial or gate_expr
    let anon_bpmn = r#"<definitions><process>
      <sequenceFlow sourceRef="a" targetRef="b"/>
      <sequenceFlow id="ignored_no_refs"/>
    </process></definitions>"#;
    let bpmn_jsonl = transduce(anon_bpmn, Some(Format::Bpmn), Format::Exert).expect("anon bpmn");
    assert!(bpmn_jsonl.contains("\"id\":\"flow_0\""));

    let bpmn_out = transduce(
        "{\"kind\":\"edge\",\"id\":\"e1\",\"from\":\"s0\",\"on\":\"go\",\"to\":\"s1\",\"gates\":[\"raw_g\"]}\n",
        Some(Format::Exert),
        Format::Bpmn,
    )
    .expect("to_bpmn fallback");
    assert!(bpmn_out.contains("<startEvent id=\"s0\""));
    assert!(bpmn_out.contains("<conditionExpression>raw_g</conditionExpression>"));
}
