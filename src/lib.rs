//! Exert v0.5.0 — deterministic DAG rule engine and two-phase FSA orchestrator.

#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(not(feature = "ffi"), forbid(unsafe_code))]
#![cfg_attr(feature = "ffi", deny(unsafe_code))]

extern crate alloc;

/// Wire ABI version for `exert_call` (JSON Sans-I/O coroutine framing).
pub const WASM_ABI_VERSION: u32 = 2;

/// Built-in Draft 2020-12 JSON Schema for `.exert.jsonl` v0.5 records.
pub const BUILTIN_SCHEMA_V1: &str = include_str!("../schemas/exert.v1.json");

pub mod canon;
pub mod dag;
pub mod fsa;
pub mod model;

#[cfg(feature = "cmd")]
pub mod runner;

#[cfg(feature = "mcp")]
pub mod serve;

#[cfg(feature = "std")]
pub mod telemetry;

#[cfg(feature = "conv")]
pub mod conv;

#[cfg(feature = "ffi")]
#[allow(unsafe_code)]
pub mod unsafe_ffi;

pub use canon::{Canon, SourceDoc, stage_disabled_row};
pub use fsa::{Session, ValidationReport};
pub use model::{CallReq, Envelope, ExertError, Handler, Record, StepOut};
