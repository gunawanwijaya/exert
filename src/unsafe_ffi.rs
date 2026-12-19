//! Quarantined FFI/WASM ABI (`exert_call`) — the sole file permitted to use `unsafe` in Exert.

use crate::WASM_ABI_VERSION;
use crate::bitset::FilterExpr;
use crate::canon::{Canon, SourceDoc};
use crate::fsa::Session;
use crate::model::{Envelope, ExertError};
use serde::Deserialize;
use serde_json::{Value, json};
use std::alloc::{Layout, alloc as std_alloc, dealloc as std_dealloc};
use std::collections::BTreeMap;
use std::slice;
use std::sync::{Mutex, OnceLock};

/// Returns `{ "data": { "abi": WASM_ABI_VERSION, "version": "..." } }`.
pub const OP_ABI_VERSION: u32 = 0;
/// Loads raw `.exert.jsonl` UTF-8 text into the active session store.
pub const OP_LOAD: u32 = 1;
/// Runs static DAG/FSA validation on the loaded canon.
pub const OP_VALIDATE: u32 = 2;
/// Starts a `Session::check_filtered` coroutine (`{ targets?, filters?, facts? }`).
pub const OP_CHECK: u32 = 3;
/// Starts a `Session::probe` coroutine (`{ state, event?, facts? }`).
pub const OP_PROBE: u32 = 4;
/// Starts a `Session::step` coroutine (`{ state, event, facts?, dry_run? }`).
pub const OP_STEP: u32 = 5;
/// Feeds `{ id, envelope, elapsed_ms? }` back into the active coroutine and advances.
pub const OP_RESUME: u32 = 6;
/// Resets the loaded canon and active coroutine state.
pub const OP_CLEAR: u32 = 7;

const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct FfiState {
    canon: Option<Canon>,
    session: Option<Session>,
}

fn state() -> &'static Mutex<FfiState> {
    static CELL: OnceLock<Mutex<FfiState>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(FfiState::default()))
}

#[derive(Deserialize, Default)]
struct CheckIn {
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    filters: Vec<String>,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct ProbeIn {
    state: String,
    #[serde(default)]
    event: Option<String>,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct StepIn {
    state: String,
    event: String,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct ResumeIn {
    id: String,
    envelope: Envelope,
    #[serde(default)]
    elapsed_ms: Option<u64>,
}

fn dispatch(op: u32, payload: &[u8]) -> Vec<u8> {
    if payload.len() > MAX_FRAME_BYTES {
        return serde_json::to_vec(&Envelope::err(vec![ExertError::new(
            "E_FFI_FRAME_TOO_LARGE",
            None,
            format!("payload exceeds {MAX_FRAME_BYTES} byte limit"),
        )]))
        .unwrap_or_default();
    }

    let Ok(mut st) = state().lock() else {
        return serde_json::to_vec(&Envelope::err(vec![ExertError::new(
            "E_FFI_LOCK",
            None,
            "state mutex poisoned",
        )]))
        .unwrap_or_default();
    };

    let out_val: Value = match op {
        OP_ABI_VERSION => json!({
            "data": {
                "abi": WASM_ABI_VERSION,
                "version": env!("CARGO_PKG_VERSION")
            }
        }),
        OP_CLEAR => {
            st.canon = None;
            st.session = None;
            json!({ "data": true })
        }
        OP_LOAD => match core::str::from_utf8(payload) {
            Ok(txt) => match Canon::parse_sources(&[SourceDoc {
                name: "ffi.jsonl",
                root: ".",
                content: txt,
            }]) {
                Ok(c) => {
                    let fp = c.fingerprint.clone();
                    st.canon = Some(c);
                    st.session = None;
                    json!({ "data": { "fingerprint": fp } })
                }
                Err(errs) => json!(Envelope::err(errs)),
            },
            Err(e) => json!(Envelope::err(vec![ExertError::new(
                "E_FFI_UTF8",
                None,
                format!("invalid utf-8: {e}"),
            )])),
        },
        OP_VALIDATE => match &st.canon {
            Some(c) => match c.validate() {
                Ok(rep) => json!({ "data": rep }),
                Err(errs) => json!(Envelope::err(errs)),
            },
            None => json!(Envelope::err(vec![ExertError::new(
                "E_NO_CANON",
                None,
                "call OP_LOAD first",
            )])),
        },
        OP_CHECK => match &st.canon {
            Some(c) => {
                let req: CheckIn = if payload.is_empty() {
                    CheckIn::default()
                } else {
                    match serde_json::from_slice(payload) {
                        Ok(r) => r,
                        Err(e) => {
                            return serde_json::to_vec(&Envelope::err(vec![ExertError::new(
                                "E_FFI_JSON",
                                None,
                                format!("invalid check payload: {e}"),
                            )]))
                            .unwrap_or_default();
                        }
                    }
                };
                let mut parsed_filters = Vec::new();
                for raw_f in &req.filters {
                    match FilterExpr::parse(raw_f) {
                        Ok(f) => parsed_filters.push(f),
                        Err(e) => {
                            return serde_json::to_vec(&Envelope::err(vec![e])).unwrap_or_default();
                        }
                    }
                }
                let mut s =
                    Session::check_filtered(c.clone(), req.targets, &parsed_filters, req.facts);
                let step = s.next_action();
                st.session = Some(s);
                json!(step)
            }
            None => json!(Envelope::err(vec![ExertError::new(
                "E_NO_CANON",
                None,
                "call OP_LOAD first",
            )])),
        },
        OP_PROBE => match (&st.canon, serde_json::from_slice::<ProbeIn>(payload)) {
            (Some(c), Ok(req)) => {
                let mut s = Session::probe(c.clone(), req.state, req.event, req.facts);
                let step = s.next_action();
                st.session = Some(s);
                json!(step)
            }
            (None, _) => json!(Envelope::err(vec![ExertError::new(
                "E_NO_CANON",
                None,
                "call OP_LOAD first",
            )])),
            (_, Err(e)) => json!(Envelope::err(vec![ExertError::new(
                "E_FFI_JSON",
                None,
                format!("invalid probe payload: {e}"),
            )])),
        },
        OP_STEP => match (&st.canon, serde_json::from_slice::<StepIn>(payload)) {
            (Some(c), Ok(req)) => {
                let mut s = Session::step(c.clone(), req.state, req.event, req.facts, req.dry_run);
                let step = s.next_action();
                st.session = Some(s);
                json!(step)
            }
            (None, _) => json!(Envelope::err(vec![ExertError::new(
                "E_NO_CANON",
                None,
                "call OP_LOAD first",
            )])),
            (_, Err(e)) => json!(Envelope::err(vec![ExertError::new(
                "E_FFI_JSON",
                None,
                format!("invalid step payload: {e}"),
            )])),
        },
        OP_RESUME => match (&mut st.session, serde_json::from_slice::<ResumeIn>(payload)) {
            (Some(s), Ok(req)) => match s.resume_timed(&req.id, req.envelope, req.elapsed_ms) {
                Ok(()) => json!(s.next_action()),
                Err(e) => json!(Envelope::err(vec![e])),
            },
            (None, _) => json!(Envelope::err(vec![ExertError::new(
                "E_NO_SESSION",
                None,
                "no active coroutine session",
            )])),
            (_, Err(e)) => json!(Envelope::err(vec![ExertError::new(
                "E_FFI_JSON",
                None,
                format!("invalid resume payload: {e}"),
            )])),
        },
        _ => json!(Envelope::err(vec![ExertError::new(
            "E_FFI_OP",
            None,
            format!("unknown opcode {op}"),
        )])),
    };

    serde_json::to_vec(&out_val).unwrap_or_default()
}

/// Allocates `len` bytes in guest linear memory for FFI/WASM hosts.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_FRAME_BYTES {
        return core::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(len, 1) else {
        return core::ptr::null_mut();
    };
    unsafe { std_alloc(layout) }
}

/// Releases `len` bytes previously allocated by [`alloc()`] or returned by [`exert_call`].
///
/// # Safety
/// `ptr` must have been returned by [`alloc()`] or [`exert_call`] with the exact same `len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        unsafe { std_dealloc(ptr, layout) };
    }
}

/// 32-bit WASM dispatcher packing `(ptr << 32) | len` into a single `u64` return value.
///
/// # Safety
/// `ptr` must point to `len` readable bytes allocated in guest linear memory (or be null when `len == 0`).
#[cfg(target_pointer_width = "32")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exert_call(op: u32, ptr: *const u8, len: usize) -> u64 {
    let input = if ptr.is_null() || len == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(ptr, len) }
    };
    let out = dispatch(op, input);
    let out_len = out.len();
    let out_ptr = alloc(out_len);
    if !out_ptr.is_null() && out_len > 0 {
        unsafe { core::ptr::copy_nonoverlapping(out.as_ptr(), out_ptr, out_len) };
    }
    ((out_ptr as usize as u64) << 32) | (out_len as u64)
}

/// 64-bit native C-ABI dispatcher writing the output byte length into `out_len`.
///
/// # Safety
/// `ptr` must point to `len` readable bytes (or be null when `len == 0`), and `out_len` must be a valid writable pointer.
#[cfg(target_pointer_width = "64")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exert_call(
    op: u32,
    ptr: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let input = if ptr.is_null() || len == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(ptr, len) }
    };
    let out = dispatch(op, input);
    let n = out.len();
    let out_ptr = alloc(n);
    if !out_ptr.is_null() && n > 0 {
        unsafe { core::ptr::copy_nonoverlapping(out.as_ptr(), out_ptr, n) };
    }
    if !out_len.is_null() {
        unsafe { *out_len = n };
    }
    out_ptr
}
