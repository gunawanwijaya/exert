//! GitHub Actions 40-char SHA pinning verifier and updater (`X06`).

use crate::util::exec_output;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub(crate) fn is_sha40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn parse_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let clean = tag.strip_prefix('v').unwrap_or(tag);
    if clean.contains('-') {
        return None;
    }
    let mut parts = clean.split('.');
    let maj = parts.next()?.parse().ok()?;
    let min = parts.next()?.parse().ok()?;
    let pat = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((maj, min, pat))
}

pub(crate) fn fetch_latest_tag(repo: &str) -> Result<(String, String), String> {
    let stdout = exec_output(
        "git",
        &[
            "ls-remote",
            "--tags",
            &format!("https://github.com/{repo}.git"),
        ],
    )?;
    let mut best: BTreeMap<(u64, u64, u64), (String, String, bool)> = BTreeMap::new();
    for line in stdout.lines() {
        let mut cols = line.split_whitespace();
        let (Some(sha), Some(refname)) = (cols.next(), cols.next()) else {
            continue;
        };
        let Some(rest) = refname.strip_prefix("refs/tags/") else {
            continue;
        };
        let (tag, deref) = match rest.strip_suffix("^{}") {
            Some(t) => (t, true),
            None => (rest, false),
        };
        let Some(ver) = parse_semver(tag) else {
            continue;
        };
        let replace = match best.get(&ver) {
            None => true,
            Some((_, _, prev_deref)) => deref && !prev_deref,
        };
        if replace {
            best.insert(ver, (tag.to_string(), sha.to_string(), deref));
        }
    }
    best.into_iter()
        .next_back()
        .map(|(_, (t, s, _))| (t, s))
        .ok_or_else(|| format!("no stable semver tags for {repo}"))
}

pub(crate) fn cmd_actions(write_mode: bool) -> Result<(), String> {
    let wf_dir = Path::new(".github/workflows");
    if !wf_dir.is_dir() {
        println!("{{\"data\":{{\"checked\":0}}}}");
        return Ok(());
    }

    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(wf_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if matches!(p.extension().and_then(|s| s.to_str()), Some("yml" | "yaml")) {
                files.push(p);
            }
        }
    }
    files.sort();

    let mut repos = BTreeSet::new();
    let mut contents = Vec::new();
    for p in &files {
        let raw = fs::read_to_string(p).unwrap_or_default();
        for line in raw.lines() {
            if let Some((_, after)) = line.split_once("uses:") {
                let spec = after.trim().split_whitespace().next().unwrap_or("");
                if let Some((action, _)) = spec.split_once('@')
                    && !action.starts_with("./")
                    && !action.starts_with("docker://")
                {
                    let repo: String = action.split('/').take(2).collect::<Vec<_>>().join("/");
                    repos.insert(repo);
                }
            }
        }
        contents.push((p.clone(), raw));
    }

    let mut latest = BTreeMap::new();
    for repo in &repos {
        let pair = fetch_latest_tag(repo).map_err(|e| format!("[X06] {e}"))?;
        latest.insert(repo.clone(), pair);
    }

    let mut errors = Vec::new();
    for (path, raw) in contents {
        let mut out_lines = Vec::new();
        let mut changed = false;
        for (idx, line) in raw.lines().enumerate() {
            if let Some((prefix, after)) = line.split_once("uses:") {
                let trimmed = after.trim();
                let spec = trimmed.split_whitespace().next().unwrap_or("");
                if let Some((action, pinned)) = spec.split_once('@')
                    && !action.starts_with("./")
                    && !action.starts_with("docker://")
                {
                    let repo: String = action.split('/').take(2).collect::<Vec<_>>().join("/");
                    if let Some((tag, sha)) = latest.get(&repo) {
                        if write_mode {
                            let next = format!("{prefix}uses: {action}@{sha} # {tag}");
                            if next != line {
                                changed = true;
                            }
                            out_lines.push(next);
                            continue;
                        }
                        if !is_sha40(pinned) {
                            errors.push(format!(
                                "[X06] {}:{} unpinned '{spec}'",
                                path.display(),
                                idx + 1
                            ));
                        } else if pinned != sha {
                            errors.push(format!(
                                "[X06] {}:{} {repo} pinned {} != latest {tag} ({})",
                                path.display(),
                                idx + 1,
                                &pinned[..12],
                                &sha[..12]
                            ));
                        }
                    }
                }
            }
            out_lines.push(line.to_string());
        }
        if write_mode && changed {
            let _ = fs::write(&path, format!("{}\n", out_lines.join("\n")));
        }
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    println!("{{\"data\":{{\"actions_pinned\":{}}}}}", repos.len());
    Ok(())
}
