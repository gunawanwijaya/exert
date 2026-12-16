//! Zero-dependency workflow format transducers (`exert`, `bpmn`, `dmn`, `cmmn`, `asl`, `gha`).

pub mod asl;
pub mod bpmn;
pub mod cmmn;
pub mod dmn;
pub mod gha;
pub mod xml;

use crate::canon::{Canon, SourceDoc};
use crate::model::{ExertError, Record};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Supported workflow and rule formats for `exert conv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Canonical `.exert.jsonl` record stream.
    Exert,
    /// OMG BPMN 2.0 XML process model.
    Bpmn,
    /// OMG DMN 1.3 XML decision table.
    Dmn,
    /// OMG CMMN 1.1 XML case plan model.
    Cmmn,
    /// Amazon States Language (AWS Step Functions) JSON.
    Asl,
    /// GitHub Actions workflow YAML.
    Gha,
}

impl Format {
    /// Parses a CLI format string (`exert | bpmn | dmn | cmmn | asl | gha`).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "exert" | "jsonl" => Some(Self::Exert),
            "bpmn" => Some(Self::Bpmn),
            "dmn" => Some(Self::Dmn),
            "cmmn" => Some(Self::Cmmn),
            "asl" => Some(Self::Asl),
            "gha" | "yaml" | "yml" => Some(Self::Gha),
            _ => None,
        }
    }
}

/// Auto-detects the input workflow format from its content prefix and structural markers.
pub fn detect_format(input: &str) -> Result<Format, ExertError> {
    let trimmed = input.strip_prefix('\u{feff}').unwrap_or(input).trim_start();
    if trimmed.starts_with('<') {
        if trimmed.contains("decisionTable")
            || trimmed.contains("/DMN/")
            || trimmed.contains("<decision")
        {
            return Ok(Format::Dmn);
        }
        if trimmed.contains("casePlanModel")
            || trimmed.contains("/CMMN/")
            || trimmed.contains("<planItem")
        {
            return Ok(Format::Cmmn);
        }
        return Ok(Format::Bpmn);
    }
    if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
            && val.get("StartAt").is_some()
            && val.get("States").is_some()
        {
            return Ok(Format::Asl);
        }
        return Ok(Format::Exert);
    }
    if trimmed.contains("jobs:") {
        return Ok(Format::Gha);
    }
    Err(ExertError::new(
        "E_CONV_DETECT",
        None,
        "could not auto-detect input format; pass --from <exert|bpmn|dmn|cmmn|asl|gha>",
    ))
}

fn from_exert(input: &str) -> Result<Vec<Record>, ExertError> {
    let canon = Canon::parse_sources(&[SourceDoc {
        name: "conv.jsonl",
        root: ".",
        content: input,
    }])
    .map_err(|mut errs| {
        errs.drain(..)
            .next()
            .unwrap_or_else(|| ExertError::new("E_CONV_EXERT", None, "parse failed"))
    })?;
    Ok(canon.records.into_iter().map(|(_, _, r)| r).collect())
}

fn to_exert(records: &[Record]) -> Result<String, ExertError> {
    let mut lines = Vec::with_capacity(records.len());
    for rec in records {
        let s = serde_json::to_string(rec)
            .map_err(|e| ExertError::new("E_CONV_SER", None, format!("serialize record: {e}")))?;
        lines.push(s);
    }
    Ok(format!("{}\n", lines.join("\n")))
}

/// Transduces `input` from `from` (or auto-detected format) into `to`.
pub fn transduce(input: &str, from: Option<Format>, to: Format) -> Result<String, ExertError> {
    let src = match from {
        Some(f) => f,
        None => detect_format(input)?,
    };
    let records = match src {
        Format::Exert => from_exert(input)?,
        Format::Bpmn => bpmn::from_bpmn(input)?,
        Format::Dmn => dmn::from_dmn(input)?,
        Format::Cmmn => cmmn::from_cmmn(input)?,
        Format::Asl => asl::from_asl(input)?,
        Format::Gha => gha::from_gha(input)?,
    };
    match to {
        Format::Exert => to_exert(&records),
        Format::Bpmn => bpmn::to_bpmn(&records),
        Format::Dmn => dmn::to_dmn(&records),
        Format::Cmmn => cmmn::to_cmmn(&records),
        Format::Asl => asl::to_asl(&records),
        Format::Gha => gha::to_gha(&records),
    }
}
