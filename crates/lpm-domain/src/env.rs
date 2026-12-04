//! Environment composition and the managed env-file block.

use std::collections::BTreeMap;

use crate::service::EnvOverride;

/// Ordered environment map.
pub type EnvMap = BTreeMap<String, String>;

/// Start marker of the LPM managed block.
pub const BLOCK_START: &str = "# >>> lpm managed >>>";
/// End marker of the LPM managed block.
pub const BLOCK_END: &str = "# <<< lpm managed <<<";

/// Composes the final environment. Precedence (lowest → highest):
/// `base` (passthrough) < non-forced user overrides < `computed` (PORT, links, …)
/// < forced user overrides.
pub fn compose(base: &EnvMap, overrides: &[EnvOverride], computed: &EnvMap) -> EnvMap {
    let mut env = base.clone();
    for o in overrides.iter().filter(|o| !o.force) {
        env.insert(o.key.clone(), o.value.clone());
    }
    for (k, v) in computed {
        env.insert(k.clone(), v.clone());
    }
    for o in overrides.iter().filter(|o| o.force) {
        env.insert(o.key.clone(), o.value.clone());
    }
    env
}

/// Formats a value for a dotenv file, quoting when needed.
pub fn dotenv_value(v: &str) -> String {
    let needs_quotes = v.is_empty()
        || v.chars()
            .any(|c| c.is_whitespace() || matches!(c, '#' | '"' | '\'' | '\\' | '$' | '`'));
    if !needs_quotes {
        return v.to_string();
    }
    let escaped = v
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "");
    format!("\"{escaped}\"")
}

/// Inserts, replaces or removes (when `vars` is empty) the managed block in
/// an env file's content. Everything outside the block is preserved
/// byte-for-byte, including the file's line-ending style.
pub fn render_managed_block(existing: &str, vars: &EnvMap) -> String {
    let eol = if existing.contains("\r\n") { "\r\n" } else { "\n" };
    let mut block = String::new();
    if !vars.is_empty() {
        block.push_str(BLOCK_START);
        block.push_str(eol);
        for (k, v) in vars {
            block.push_str(k);
            block.push('=');
            block.push_str(&dotenv_value(v));
            block.push_str(eol);
        }
        block.push_str(BLOCK_END);
        block.push_str(eol);
    }

    if let Some((start, end)) = find_block(existing) {
        let mut out = String::with_capacity(existing.len() + block.len());
        out.push_str(&existing[..start]);
        out.push_str(&block);
        out.push_str(&existing[end..]);
        return out;
    }
    if block.is_empty() {
        return existing.to_string();
    }
    let mut out = existing.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(&block);
    out
}

/// Byte range of the managed block including the end marker's line ending.
fn find_block(s: &str) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    let mut start = None;
    for line in s.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if start.is_none() && trimmed == BLOCK_START {
            start = Some(offset);
        } else if start.is_some() && trimmed == BLOCK_END {
            return Some((start.unwrap_or(0), offset + line.len()));
        }
        offset += line.len();
    }
    None
}

/// Parses `KEY=VALUE` lines of a dotenv file (comments/blank lines skipped,
/// surrounding quotes removed, `export ` prefix allowed).
pub fn parse_dotenv(content: &str) -> Vec<(String, String)> {
    content
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            let k = k.trim();
            if k.is_empty() {
                return None;
            }
            let v = v.trim();
            let v = if v.len() >= 2
                && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
            {
                &v[1..v.len() - 1]
            } else {
                v.split(" #").next().unwrap_or(v).trim()
            };
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

/// Returns true if an env var name looks secret (value should be masked).
pub fn is_secret_key(key: &str) -> bool {
    let k = key.to_ascii_uppercase();
    [
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "KEY",
        "CREDENTIAL",
        "PRIVATE",
    ]
    .iter()
    .any(|s| k.contains(s))
}
