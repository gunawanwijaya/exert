//! Gitignored `0600` `.exert.env` secret store with permission and `.gitignore` enforcement.

use crate::canon::Canon;
use crate::model::ExertError;
use crate::serve::auth::parse_session_key_hex;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

/// Validates an uppercase POSIX environment variable identifier (`^[A-Z_][A-Z0-9_]*$`).
pub fn is_valid_env_key(k: &str) -> bool {
    let mut chars = k.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_uppercase() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Parses a strict `KEY=VALUE` dotenv buffer, rejecting malformed lines or lowercase keys.
pub fn parse_dotenv(raw: &str) -> Result<BTreeMap<String, String>, ExertError> {
    let mut out = BTreeMap::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k_raw, v_raw)) = trimmed.split_once('=') else {
            return Err(ExertError::new(
                "E_ENV_SYNTAX",
                Some(format!("line {}", idx + 1)),
                format!("malformed dotenv line {}: missing '='", idx + 1),
            ));
        };
        let key = k_raw.trim();
        if !is_valid_env_key(key) {
            return Err(ExertError::new(
                "E_ENV_KEY",
                Some(key.to_string()),
                format!(
                    "invalid env key '{key}' on line {}: must match ^[A-Z_][A-Z0-9_]*$",
                    idx + 1
                ),
            ));
        }
        let val = unquote_env_val(v_raw.trim());
        out.insert(key.to_string(), val);
    }
    Ok(out)
}

fn unquote_env_val(raw: &str) -> String {
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        raw[1..raw.len() - 1].to_string()
    } else {
        raw.to_string()
    }
}

/// Inserts or updates `key=val` in `path`, creating parent dirs and enforcing Unix `0600` permissions.
pub fn upsert_env_file(path: &Path, key: &str, val: &str) -> Result<(), ExertError> {
    if !is_valid_env_key(key) {
        return Err(ExertError::new(
            "E_INVALID_ENV_KEY",
            Some(key.to_string()),
            format!("env key '{key}' must match ^[A-Z_][A-Z0-9_]*$"),
        ));
    }
    if val.contains('\n') || val.contains('\r') {
        return Err(ExertError::new(
            "E_ENV_VALUE",
            Some(key.to_string()),
            "env value must not contain newlines",
        ));
    }

    let mut map = if path.exists() {
        let existing = fs::read_to_string(path).map_err(|e| {
            ExertError::new(
                "E_IO",
                Some(path.display().to_string()),
                format!("cannot read env file: {e}"),
            )
        })?;
        parse_dotenv(&existing)?
    } else {
        BTreeMap::new()
    };
    map.insert(key.to_string(), val.to_string());

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| {
            ExertError::new(
                "E_IO",
                Some(parent.display().to_string()),
                format!("cannot create env dir: {e}"),
            )
        })?;
    }

    let mut buf = String::new();
    for (k, v) in &map {
        buf.push_str(k);
        buf.push('=');
        buf.push_str(v);
        buf.push('\n');
    }

    let tmp = path.with_extension("env.tmp");
    fs::write(&tmp, &buf).map_err(|e| {
        ExertError::new(
            "E_IO",
            Some(tmp.display().to_string()),
            format!("cannot write temp env file: {e}"),
        )
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).map_err(|e| {
            ExertError::new(
                "E_IO",
                Some(tmp.display().to_string()),
                format!("chmod 0600 failed: {e}"),
            )
        })?;
    }

    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        ExertError::new(
            "E_IO",
            Some(path.display().to_string()),
            format!("atomic rename failed: {e}"),
        )
    })?;

    Ok(())
}

/// Loaded secret map verified against a [`Canon`]'s active `actor` and `meta.session_env` bindings.
#[derive(Debug, Clone, Default)]
pub struct EnvStore {
    values: BTreeMap<String, String>,
    session_key: Option<[u8; 32]>,
}

impl EnvStore {
    /// Loads and verifies all secrets required by active `actor` rows in `canon`.
    pub fn load_for_canon(env_path: &Path, canon: &Canon) -> Result<Self, Vec<ExertError>> {
        if canon.actors.is_empty() {
            return Ok(Self::default());
        }

        let mut errors = Vec::new();
        let mut file_map = BTreeMap::new();

        if env_path.exists() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = fs::metadata(env_path) {
                    let mode = meta.permissions().mode() & 0o777;
                    if (mode & 0o077) != 0 {
                        errors.push(ExertError::new(
                            "E_AUTH_ENV_INSECURE",
                            Some(env_path.display().to_string()),
                            format!(
                                "env file '{}' has insecure mode {mode:04o}; run chmod 0600",
                                env_path.display()
                            ),
                        ));
                    }
                }
            }

            if is_unignored_in_git(env_path) {
                errors.push(ExertError::new(
                    "E_AUTH_ENV_PUBLIC",
                    Some(env_path.display().to_string()),
                    format!(
                        "env file '{}' is inside a git repo and not matched by .gitignore",
                        env_path.display()
                    ),
                ));
            }

            match fs::read_to_string(env_path) {
                Ok(raw) => match parse_dotenv(&raw) {
                    Ok(m) => file_map = m,
                    Err(e) => errors.push(e),
                },
                Err(e) => errors.push(ExertError::new(
                    "E_AUTH_INIT",
                    Some(env_path.display().to_string()),
                    format!("failed reading '{}': {e}", env_path.display()),
                )),
            }
        }

        let mut resolved = BTreeMap::new();
        let lookup = |key: &str| -> Option<String> {
            file_map
                .get(key)
                .cloned()
                .or_else(|| std::env::var(key).ok())
                .filter(|v| !v.is_empty())
        };

        let mut session_key = None;
        let has_kdf_actor = canon.actors.values().any(|a| a.kdf_env.is_some());
        if let Some(ref skey_name) = canon.session_env {
            match lookup(skey_name) {
                Some(raw_hex) => match parse_session_key_hex(&raw_hex) {
                    Some(parsed) => {
                        resolved.insert(skey_name.clone(), raw_hex);
                        session_key = Some(parsed);
                    }
                    None => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(skey_name.clone()),
                        format!("env key '{skey_name}' must be a 64-character hex secret"),
                    )),
                },
                None if has_kdf_actor => errors.push(ExertError::new(
                    "E_AUTH_INIT",
                    Some(skey_name.clone()),
                    format!(
                        "missing session secret '{skey_name}' in '{}' or process env",
                        env_path.display()
                    ),
                )),
                None => {}
            }
        }

        for actor in canon.actors.values() {
            if let Some(ref k) = actor.kdf_env {
                match lookup(k) {
                    Some(v) => {
                        resolved.insert(k.clone(), v);
                    }
                    None => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(actor.id.clone()),
                        format!(
                            "missing kdf_env '{k}' for actor '{}' in '{}' or process env",
                            actor.id,
                            env_path.display()
                        ),
                    )),
                }
            }
            if let Some(ref t) = actor.token_env {
                match lookup(t) {
                    Some(v) => {
                        resolved.insert(t.clone(), v);
                    }
                    None => errors.push(ExertError::new(
                        "E_AUTH_INIT",
                        Some(actor.id.clone()),
                        format!(
                            "missing token_env '{t}' for actor '{}' in '{}' or process env",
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
            values: resolved,
            session_key,
        })
    }

    /// Returns the secret value bound to `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Returns the 32-byte HMAC session signing key if configured.
    pub fn session_key(&self) -> Option<&[u8; 32]> {
        self.session_key.as_ref()
    }
}

fn is_unignored_in_git(path: &Path) -> bool {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let inside = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(dir)
        .output()
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true");
    if !inside {
        return false;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(".exert.env");
    !Command::new("git")
        .args(["check-ignore", "-q", name])
        .current_dir(dir)
        .status()
        .is_ok_and(|s| s.success())
}
