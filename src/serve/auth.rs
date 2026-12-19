//! Argon2id password hashing, constant-time SHA-256 bearer tokens, HMAC-SHA256 sessions, and O(1) bitset RBAC.

use crate::model::ExertError;
pub use crate::rbac::{
    acl_matches, actor_allows, actor_allows_probe, actor_allows_step, actor_allows_tool,
};
use argon2::Argon2;
use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

/// Constant-time byte slice equality.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Returns current Unix timestamp in seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Encodes raw bytes as lowercase hex.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Decodes an even-length hex string into raw bytes.
pub fn from_hex(raw: &str) -> Option<Vec<u8>> {
    let (pairs, rem) = raw.as_bytes().as_chunks::<2>();
    if !rem.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(pairs.len());
    for &[hi_b, lo_b] in pairs {
        let hi = hex_nibble(hi_b)?;
        let lo = hex_nibble(lo_b)?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Generates a random 32-byte key from the OS CSPRNG.
pub fn generate_session_key() -> [u8; 32] {
    let mut key = [0_u8; 32];
    OsRng.fill_bytes(&mut key);
    key
}

/// Parses a 64-hex-char session key into `[u8; 32]`.
pub fn parse_session_key_hex(raw: &str) -> Option<[u8; 32]> {
    let bytes = from_hex(raw.trim())?;
    if bytes.len() != 32 {
        return None;
    }
    let mut key = [0_u8; 32];
    key.copy_from_slice(&bytes);
    Some(key)
}

/// Computes lowercase hex SHA-256 digest of `input`.
pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    to_hex(&digest)
}

/// Hashes a plaintext password using Argon2id PHC format.
pub fn hash_password(password: &str) -> Result<String, ExertError> {
    if password.is_empty() {
        return Err(ExertError::new(
            "E_AUTH_PASSWORD",
            None,
            "password must not be empty",
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ExertError::new("E_AUTH_HASH", None, format!("argon2 hash failed: {e}")))
}

/// Verifies a plaintext password against a stored Argon2id PHC string.
pub fn verify_password(password: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Generates a fresh agent bearer token (`exert_tok_<64hex>`) and its SHA-256 hex digest.
pub fn generate_agent_token() -> (String, String) {
    let mut raw = [0_u8; 32];
    OsRng.fill_bytes(&mut raw);
    let tok = format!("exert_tok_{}", to_hex(&raw));
    let digest = sha256_hex(&tok);
    (tok, digest)
}

/// Constant-time verification of a bearer token against its stored 64-hex-char SHA-256 digest.
pub fn verify_token(token: &str, expected_sha256_hex: &str) -> bool {
    let expected = expected_sha256_hex.trim();
    if expected.len() != 64 {
        return false;
    }
    let actual = sha256_hex(token);
    constant_time_eq(actual.as_bytes(), expected.as_bytes())
}

/// Signs an HMAC-SHA256 session token (`<actor>.<exp_unix>.<sig_hex>`).
pub fn sign_session(key: &[u8; 32], actor_id: &str, exp_unix_secs: u64) -> String {
    let payload = format!("{actor_id}.{exp_unix_secs}");
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac accepts any key size");
    mac.update(payload.as_bytes());
    let sig = to_hex(&mac.finalize().into_bytes());
    format!("{payload}.{sig}")
}

/// Verifies an HMAC-SHA256 session token and expiry, returning the authenticated `actor_id`.
pub fn verify_session(key: &[u8; 32], token: &str, now_secs: u64) -> Option<String> {
    let (payload, sig_hex) = token.rsplit_once('.')?;
    let (actor_id, exp_str) = payload.rsplit_once('.')?;
    if actor_id.is_empty() {
        return None;
    }
    let exp: u64 = exp_str.parse().ok()?;
    if now_secs > exp {
        return None;
    }
    let sig_bytes = from_hex(sig_hex)?;
    let mut mac = HmacSha256::new_from_slice(key).ok()?;
    mac.update(payload.as_bytes());
    let expected = mac.finalize().into_bytes();
    if constant_time_eq(&sig_bytes, &expected) {
        Some(actor_id.to_string())
    } else {
        None
    }
}
