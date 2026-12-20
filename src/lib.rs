//! Exert v0.7.0-rc.1 — deterministic DAG rule engine, two-phase FSA orchestrator, OTLP tee, and MCP gateway.

#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(not(feature = "ffi"), forbid(unsafe_code))]
#![cfg_attr(feature = "ffi", deny(unsafe_code))]

extern crate alloc;

/// Wire ABI version for `exert_call` (JSON Sans-I/O coroutine framing).
#[cfg(feature = "lite")]
pub const WASM_ABI_VERSION: u32 = 2;

/// Built-in Draft 2020-12 JSON Schema for `.exert.jsonl` v0.7 records.
#[cfg(feature = "lite")]
pub const BUILTIN_SCHEMA_V1: &str = include_str!("../schemas/exert.v1.json");

#[cfg(feature = "lite")]
pub mod bitset;
#[cfg(feature = "lite")]
pub mod canon;
#[cfg(feature = "lite")]
pub mod dag;
#[cfg(feature = "lite")]
pub mod fsa;
#[cfg(feature = "lite")]
pub mod model;

#[cfg(feature = "rbac")]
pub mod rbac;

#[cfg(feature = "query")]
pub mod query;

#[cfg(feature = "otel-core")]
pub mod otel;

#[cfg(feature = "cmd")]
pub mod runner;

#[cfg(feature = "mcp")]
pub mod serve;

#[cfg(feature = "conv")]
pub mod conv;

#[cfg(feature = "ffi")]
#[allow(unsafe_code)]
pub mod unsafe_ffi;

#[cfg(feature = "lite")]
pub use bitset::{
    FilterExpr, FilterOp, NodeFlags, SmallBitSet, TagAxisKind, TagAxisMeta, TagInterner,
};
#[cfg(feature = "lite")]
pub use canon::{Canon, SourceDoc, stage_disabled_row};
#[cfg(feature = "lite")]
pub use fsa::{Session, ValidationReport};
#[cfg(feature = "lite")]
pub use model::{
    BatchOut, CallReq, Envelope, ExertError, Handler, NodeStatus, OnDisabled, Record, StepOut,
    TagMap, TagValue,
};
