//! Argon2id human password verification, SHA-256 agent bearer tokens, HMAC-SHA256 cookies, and ACL checks.

use crate::canon::Canon;
use argon2::password_hash::SaltString;
use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// Hashes a human password into a PHC `$argon2id$...` string safe for `.exert.jsonl`.
pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("argon2 hash failed: {e}"))
}

/// Verifies a plaintext password against a stored PHC `$argon2id$...` string.
pub fn verify_password(password: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Generates a 256-bit random agent bearer token (`exert_tok_<hex>`) and its lowercase hex SHA-256 digest.
pub fn generate_agent_token() -> (String, String) {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let token = format!("exert_tok_{}", to_hex(&raw));
    let digest = sha256_hex(&token);
    (token, digest)
}

/// Returns lowercase hex SHA-256 of `input`.
pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    to_hex(&digest)
}

/// Constant-time verification of a bearer token against a stored hex SHA-256 digest.
pub fn verify_token(token: &str, expected_hex: &str) -> bool {
    let actual = sha256_hex(token);
    ct_eq(actual.as_bytes(), expected_hex.as_bytes())
}

/// Generates a random 32-byte server-ephemeral HMAC key for signing `HttpOnly` session cookies.
pub fn generate_session_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    key
}

/// Signs `<actor_id>.<exp_unix>` into `<actor_id>.<exp_unix>.<sig_hex>`.
pub fn sign_session(key: &[u8; 32], actor_id: &str, exp_unix: u64) -> String {
    let payload = format!("{actor_id}.{exp_unix}");
    let mut mac = HmacSha256::new_from_slice(key).expect("32-byte key");
    mac.update(payload.as_bytes());
    let sig = to_hex(&mac.finalize().into_bytes());
    format!("{payload}.{sig}")
}

/// Verifies a signed session cookie and returns `Some(actor_id)` if valid and unexpired.
pub fn verify_session(key: &[u8; 32], cookie: &str, now_unix: u64) -> Option<String> {
    let (payload, sig_hex) = cookie.rsplit_once('.')?;
    let (actor_id, exp_str) = payload.rsplit_once('.')?;
    let exp = exp_str.parse::<u64>().ok()?;
    if now_unix > exp {
        return None;
    }
    let sig_bytes = from_hex(sig_hex)?;
    let mut mac = HmacSha256::new_from_slice(key).ok()?;
    mac.update(payload.as_bytes());
    mac.verify_slice(&sig_bytes).ok()?;
    Some(actor_id.to_string())
}

/// Returns `true` if `action` (e.g. `"admin:save"`, `"step:pending:approve"`) matches any pattern in `allow`.
pub fn acl_matches(allow: &[String], action: &str) -> bool {
    allow.iter().any(|pat| {
        if pat == "*" {
            true
        } else if let Some(prefix) = pat.strip_suffix('*') {
            action.starts_with(prefix)
        } else {
            pat == action
        }
    })
}

/// Checks whether `actor_id` is permitted to perform `action` under `canon`'s active `acl` roles.
pub fn actor_allows(canon: &Canon, actor_id: &str, action: &str) -> bool {
    let Some(actor) = canon.actors.get(actor_id) else {
        return false;
    };
    actor.roles.iter().any(|role| {
        canon
            .acls
            .get(role)
            .is_some_and(|allow| acl_matches(allow, action))
    })
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.as_chunks::<2>().0 {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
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
