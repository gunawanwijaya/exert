//! Quarantined C ABI & `wasm32` linear-memory framing driving the JSON Sans-I/O coroutine.

use crate::canon::{Canon, SourceDoc};
use crate::fsa::Session;
use crate::model::{Envelope, ExertError};
use core::ptr::{self, NonNull};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returns the ABI version integer.
pub const OP_ABI_VERSION: u32 = 0;
/// Loads `.exert.jsonl` text into the thread-local realm.
pub const OP_LOAD: u32 = 1;
/// Validates the loaded canon statically (`exert -n`).
pub const OP_VALIDATE: u32 = 2;
/// Starts a `check` session and yields the first [`crate::StepOut`].
pub const OP_CHECK: u32 = 3;
/// Starts a `probe` session and yields the first [`crate::StepOut`].
pub const OP_PROBE: u32 = 4;
/// Starts a `step` session and yields the first [`crate::StepOut`].
pub const OP_STEP: u32 = 5;
/// Resumes the active session with `{ "id": "...", "envelope": { ... } }` and yields the next [`crate::StepOut`].
pub const OP_RESUME: u32 = 6;
/// Clears the thread-local realm.
pub const OP_CLEAR: u32 = 7;

const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
struct Realm {
    canon: Option<Canon>,
    session: Option<Session>,
}

thread_local! {
    static REALM: RefCell<Realm> = RefCell::new(Realm::default());
}

#[derive(Deserialize)]
struct CheckReq {
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct ProbeReq {
    state: String,
    event: Option<String>,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct StepReq {
    state: String,
    event: String,
    #[serde(default)]
    facts: BTreeMap<String, Value>,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct ResumeReq {
    id: String,
    envelope: Envelope,
}

fn json_bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap_or_else(|_| {
        b"{\"errors\":[{\"code\":\"E_SER\",\"msg\":[\"serialize error\"]}]}".to_vec()
    })
}

fn err_bytes(code: &str, msg: &str) -> Vec<u8> {
    json_bytes(&json!({ "errors": [ExertError::new(code, None, msg)] }))
}

fn dispatch(op: u32, input: &[u8]) -> Vec<u8> {
    if op == OP_ABI_VERSION {
        return json_bytes(&json!({ "data": { "abi": crate::WASM_ABI_VERSION } }));
    }
    if op == OP_CLEAR {
        REALM.with(|r| *r.borrow_mut() = Realm::default());
        return json_bytes(&json!({ "data": true }));
    }
    let Ok(text) = core::str::from_utf8(input) else {
        return err_bytes("E_UTF8", "input buffer is not valid UTF-8");
    };

    REALM.with(|r| {
        let mut realm = r.borrow_mut();
        match op {
            OP_LOAD => {
                let doc = SourceDoc {
                    name: "ffi.exert.jsonl",
                    root: ".",
                    content: text,
                };
                match Canon::parse_sources(&[doc]) {
                    Ok(c) => {
                        let fp = c.fingerprint.clone();
                        realm.canon = Some(c);
                        realm.session = None;
                        json_bytes(&json!({ "data": { "fingerprint": fp } }))
                    }
                    Err(errors) => json_bytes(&json!({ "errors": errors })),
                }
            }
            OP_VALIDATE => {
                let Some(c) = realm.canon.as_ref() else {
                    return err_bytes("E_NO_CANON", "call OP_LOAD before OP_VALIDATE");
                };
                match c.validate() {
                    Ok(rep) => json_bytes(&json!({ "data": rep })),
                    Err(errors) => json_bytes(&json!({ "errors": errors })),
                }
            }
            OP_CHECK => {
                let Some(c) = realm.canon.clone() else {
                    return err_bytes("E_NO_CANON", "call OP_LOAD before OP_CHECK");
                };
                let req: CheckReq =
                    match serde_json::from_str(if text.trim().is_empty() { "{}" } else { text }) {
                        Ok(v) => v,
                        Err(e) => return err_bytes("E_BAD_REQ", &e.to_string()),
                    };
                let mut sess = Session::check(c, req.targets, req.facts);
                let out = sess.next_action();
                realm.session = Some(sess);
                json_bytes(&serde_json::to_value(out).unwrap_or(Value::Null))
            }
            OP_PROBE => {
                let Some(c) = realm.canon.clone() else {
                    return err_bytes("E_NO_CANON", "call OP_LOAD before OP_PROBE");
                };
                let req: ProbeReq = match serde_json::from_str(text) {
                    Ok(v) => v,
                    Err(e) => return err_bytes("E_BAD_REQ", &e.to_string()),
                };
                let mut sess = Session::probe(c, req.state, req.event, req.facts);
                let out = sess.next_action();
                realm.session = Some(sess);
                json_bytes(&serde_json::to_value(out).unwrap_or(Value::Null))
            }
            OP_STEP => {
                let Some(c) = realm.canon.clone() else {
                    return err_bytes("E_NO_CANON", "call OP_LOAD before OP_STEP");
                };
                let req: StepReq = match serde_json::from_str(text) {
                    Ok(v) => v,
                    Err(e) => return err_bytes("E_BAD_REQ", &e.to_string()),
                };
                let mut sess = Session::step(c, req.state, req.event, req.facts, req.dry_run);
                let out = sess.next_action();
                realm.session = Some(sess);
                json_bytes(&serde_json::to_value(out).unwrap_or(Value::Null))
            }
            OP_RESUME => {
                let Some(sess) = realm.session.as_mut() else {
                    return err_bytes("E_NO_SESSION", "no active session to resume");
                };
                let req: ResumeReq = match serde_json::from_str(text) {
                    Ok(v) => v,
                    Err(e) => return err_bytes("E_BAD_REQ", &e.to_string()),
                };
                if let Err(err) = sess.resume(&req.id, req.envelope) {
                    return json_bytes(&json!({ "errors": [err] }));
                }
                let out = sess.next_action();
                json_bytes(&serde_json::to_value(out).unwrap_or(Value::Null))
            }
            _ => err_bytes("E_UNKNOWN_OP", "unknown FFI opcode"),
        }
    })
}

/// Allocates `len` bytes in guest/native memory.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_FRAME_BYTES {
        return NonNull::<u8>::dangling().as_ptr();
    }
    Box::into_raw(vec![0_u8; len].into_boxed_slice()) as *mut u8
}

/// Frees memory previously returned by [`alloc`] or [`exert_call`].
///
/// # Safety
/// `ptr` must have been allocated with exact byte length `len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    if len > 0 && len <= MAX_FRAME_BYTES && !ptr.is_null() {
        unsafe {
            drop(Box::from_raw(ptr::slice_from_raw_parts_mut(ptr, len)));
        }
    }
}

fn into_raw_buf(bytes: Vec<u8>) -> (*mut u8, usize) {
    if bytes.is_empty() {
        return (ptr::null_mut(), 0);
    }
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len();
    (Box::into_raw(boxed) as *mut u8, len)
}

/// Invokes an `exert` opcode on `wasm32` (`(ptr << 32) | len` packed return).
///
/// # Safety
/// `ptr..ptr + len` must be readable WASM linear memory.
#[cfg(target_pointer_width = "32")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exert_call(op: u32, ptr: *const u8, len: usize) -> u64 {
    let out = if len > MAX_FRAME_BYTES {
        err_bytes("E_FRAME_TOO_LARGE", "input exceeds 16 MiB limit")
    } else {
        let input = if len == 0 || ptr.is_null() {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(ptr, len) }
        };
        catch_unwind(AssertUnwindSafe(|| dispatch(op, input)))
            .unwrap_or_else(|_| err_bytes("E_PANIC", "internal panic"))
    };
    let (out_ptr, out_len) = into_raw_buf(out);
    ((out_ptr as usize as u64) << 32) | (out_len as u64)
}

/// Invokes an `exert` opcode on 64-bit native FFI hosts.
///
/// # Safety
/// `ptr..ptr + len` must be readable and `out_len` must be a valid writable pointer.
#[cfg(target_pointer_width = "64")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exert_call(
    op: u32,
    ptr: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let out = if len > MAX_FRAME_BYTES {
        err_bytes("E_FRAME_TOO_LARGE", "input exceeds 16 MiB limit")
    } else {
        let input = if len == 0 || ptr.is_null() {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(ptr, len) }
        };
        catch_unwind(AssertUnwindSafe(|| dispatch(op, input)))
            .unwrap_or_else(|_| err_bytes("E_PANIC", "internal panic"))
    };
    let (out_ptr, out_sz) = into_raw_buf(out);
    if !out_len.is_null() {
        unsafe {
            *out_len = out_sz;
        }
    }
    out_ptr
}
