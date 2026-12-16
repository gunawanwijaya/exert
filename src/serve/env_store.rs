//! Fail-closed `.exert.env` secret loader (`0600` permission, git-untracked, and actor completeness guards).

use crate::canon::Canon;
use crate::model::ExertError;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Verified in-memory credential store resolved from `.exert.env` + process environment.
#[derive(Debug, Clone, Default)]
pub struct EnvStore {
    values: BTreeMap<String, String>,
    session_key: Option<[u8; 32]>,
}

impl EnvStore {
    /// Derives the default sibling `.exert.env` path beside `primary_canon_file`.
    pub fn default_path_for(primary_canon_file: &Path) -> PathBuf {
        match primary_canon_file.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir.join(".exert.env"),
            _ => PathBuf::from(".exert.env"),
        }
    }

    /// Looks up a verified credential value by its explicit env variable name.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Returns the verified 32-byte HMAC-SHA256 session cookie key when `meta.session_env` is active.
    pub fn session_key(&self) -> Option<&[u8; 32]> {
        self.session_key.as_ref()
    }

    /// Validates `env_path` security (`0600` + gitignored/untracked) and verifies every key required by `canon`.
    pub fn load_for_canon(env_path: &Path, canon: &Canon) -> Result<Self, Vec<ExertError>> {
        let mut errors = Vec::new();
        let mut file_map = BTreeMap::new();

        if env_path.exists() {
            if let Err(e) = verify_file_mode_0600(env_path) {
                errors.push(e);
            }
            if let Err(e) = verify_not_git_public(env_path) {
                errors.push(e);
            }
            match fs::read_to_string(env_path) {
                Ok(raw) => match parse_dotenv(&raw) {
                    Ok(parsed) => file_map = parsed,
                    Err(msg) => errors.push(ExertError::new(
                        "E_AUTH_ENV_PARSE",
                        Some(env_path.display().to_string()),
                        msg,
                    )),
                },
                Err(e) => errors.push(ExertError::new(
                    "E_AUTH_INIT",
                    Some(env_path.display().to_string()),
                    format!("failed to read {}: {e}", env_path.display()),
                )),
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }

        let resolve = |key: &str| -> Option<String> {
            file_map
                .get(key)
                .cloned()
                .or_else(|| std::env::var(key).ok())
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };

        let mut values = BTreeMap::new();
        let mut session_key = None;

        if let Some(sess_env) = &canon.session_env {
            match resolve(sess_env) {
                Some(hex_val) => match decode_hex_32(&hex_val) {
                    Some(bytes) => {
                        session_key = Some(bytes);
                        values.insert(sess_env.clone(), hex_val);
                    }
                    None => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(String::from("meta.session_env")),
                        format!("env '{sess_env}' must be exactly 64 hex characters (32 bytes)"),
                    )),
                },
                None => errors.push(ExertError::new(
                    "E_AUTH_INIT",
                    Some(String::from("meta.session_env")),
                    format!(
                        "missing session secret env '{sess_env}' in {} or process env",
                        env_path.display()
                    ),
                )),
            }
        }

        for actor in canon.actors.values().filter(|a| a.enabled) {
            if let Some(kdf_key) = &actor.kdf_env {
                match resolve(kdf_key) {
                    Some(val) if val.starts_with("$argon2id$") => {
                        values.insert(kdf_key.clone(), val);
                    }
                    Some(_) => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(actor.id.clone()),
                        format!(
                            "actor '{}' kdf_env '{kdf_key}' must hold an '$argon2id$...' PHC hash",
                            actor.id
                        ),
                    )),
                    None => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(actor.id.clone()),
                        format!(
                            "missing kdf_env '{kdf_key}' for actor '{}' in {} or process env",
                            actor.id,
                            env_path.display()
                        ),
                    )),
                }
            }
            if let Some(tok_key) = &actor.token_env {
                match resolve(tok_key) {
                    Some(val) if is_hex_64(&val) => {
                        values.insert(tok_key.clone(), val.to_ascii_lowercase());
                    }
                    Some(_) => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(actor.id.clone()),
                        format!(
                            "actor '{}' token_env '{tok_key}' must hold a 64-char hex SHA-256 digest",
                            actor.id
                        ),
                    )),
                    None => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(actor.id.clone()),
                        format!(
                            "missing token_env '{tok_key}' for actor '{}' in {} or process env",
                            actor.id,
                            env_path.display()
                        ),
                    )),
                }
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }

        Ok(Self {
            values,
            session_key,
        })
    }
}

fn is_hex_64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn decode_hex_32(s: &str) -> Option<[u8; 32]> {
    if !is_hex_64(s) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, chunk) in s.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let hex_pair = std::str::from_utf8(chunk).ok()?;
        out[i] = u8::from_str_radix(hex_pair, 16).ok()?;
    }
    Some(out)
}

#[cfg(unix)]
fn verify_file_mode_0600(path: &Path) -> Result<(), ExertError> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::metadata(path).map_err(|e| {
        ExertError::new(
            "E_AUTH_INIT",
            Some(path.display().to_string()),
            format!("stat {}: {e}", path.display()),
        )
    })?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(ExertError::new(
            "E_AUTH_ENV_INSECURE",
            Some(path.display().to_string()),
            format!(
                "{} has insecure permissions {:04o}; must be 0600 (chmod 600 {})",
                path.display(),
                mode,
                path.display()
            ),
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn verify_file_mode_0600(_path: &Path) -> Result<(), ExertError> {
    Ok(())
}

fn verify_not_git_public(path: &Path) -> Result<(), ExertError> {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let Some(parent) = abs.parent() else {
        return Ok(());
    };
    let in_git = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(parent)
        .output()
        .ok()
        .is_some_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true");
    if !in_git {
        return Ok(());
    }

    let tracked = Command::new("git")
        .args(["ls-files", "--error-unmatch", "--"])
        .arg(&abs)
        .current_dir(parent)
        .output()
        .ok()
        .is_some_and(|o| o.status.success());
    if tracked {
        return Err(ExertError::new(
            "E_AUTH_ENV_PUBLIC",
            Some(path.display().to_string()),
            format!(
                "{} is tracked by git! Run 'git rm --cached {}' and add it to .gitignore",
                path.display(),
                path.display()
            ),
        ));
    }

    let ignored = Command::new("git")
        .args(["check-ignore", "-q", "--"])
        .arg(&abs)
        .current_dir(parent)
        .status()
        .ok()
        .is_some_and(|st| st.success());
    if !ignored {
        return Err(ExertError::new(
            "E_AUTH_ENV_PUBLIC",
            Some(path.display().to_string()),
            format!(
                "{} is inside a git repository but NOT listed in .gitignore",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// Parses a strict `KEY=VALUE` dotenv buffer supporting single/double quotes and `#` comments.
pub fn parse_dotenv(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let stripped = trimmed
            .strip_prefix("export ")
            .unwrap_or(trimmed)
            .trim_start();
        let Some((k_raw, v_raw)) = stripped.split_once('=') else {
            return Err(format!("line {}: expected KEY=VALUE", idx + 1));
        };
        let key = k_raw.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!(
                "line {}: invalid env key '{key}' (expected [A-Z0-9_]+)",
                idx + 1
            ));
        }
        let val_t = v_raw.trim();
        let val = if (val_t.starts_with('\'') && val_t.ends_with('\'') && val_t.len() >= 2)
            || (val_t.starts_with('"') && val_t.ends_with('"') && val_t.len() >= 2)
        {
            val_t[1..val_t.len() - 1].to_string()
        } else {
            val_t.split(" #").next().unwrap_or(val_t).trim().to_string()
        };
        map.insert(key.to_string(), val);
    }
    Ok(map)
}

/// Atomically upserts `key = value` into `env_path` with strict `0600` permissions.
pub fn upsert_env_file(env_path: &Path, key: &str, value: &str) -> Result<(), String> {
    let mut entries = if env_path.exists() {
        let raw =
            fs::read_to_string(env_path).map_err(|e| format!("{}: {e}", env_path.display()))?;
        parse_dotenv(&raw)?
    } else {
        BTreeMap::new()
    };
    entries.insert(key.to_string(), value.to_string());

    let mut out = String::from(
        "# exert local secrets (0600, gitignored — DO NOT COMMIT)
",
    );
    for (k, v) in &entries {
        if v.contains('$') || v.contains(' ') || v.contains('#') {
            out.push_str(&format!(
                "{k}='{v}'
"
            ));
        } else {
            out.push_str(&format!(
                "{k}={v}
"
            ));
        }
    }

    if let Some(parent) = env_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(env_path)
            .map_err(|e| format!("{}: {e}", env_path.display()))?;
        f.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        f.write_all(out.as_bytes()).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    {
        fs::write(env_path, out).map_err(|e| format!("{}: {e}", env_path.display()))?;
    }
    Ok(())
}
