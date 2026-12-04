//! Link inference from env files.

use std::path::Path;

use lpm_application::ports::{DetectedLink, DetectedService};
use lpm_domain::env::parse_dotenv;

const ENV_FILES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.development.local",
    ".env.example",
];

/// Parses `http(s)://(localhost|127.0.0.1|0.0.0.0):<port><rest>` → `(port, rest)`.
pub fn parse_local_url(v: &str) -> Option<(u16, String)> {
    let rest = v.strip_prefix("http://").or_else(|| v.strip_prefix("https://"))?;
    let rest = ["localhost:", "127.0.0.1:", "0.0.0.0:"]
        .iter()
        .find_map(|h| rest.strip_prefix(h))?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let port: u16 = digits.parse().ok()?;
    Some((port, rest[digits.len()..].to_string()))
}

/// Proposes links: a variable in a service's env files pointing at
/// `localhost:<default port of a sibling>` becomes a link to that sibling.
/// If the port matches nothing but there is exactly one backend and the
/// variable name mentions API/BACKEND/SERVER, that backend is proposed.
pub fn infer_links(project_root: &Path, services: &[DetectedService]) -> Vec<DetectedLink> {
    let mut out: Vec<DetectedLink> = Vec::new();
    let backends: Vec<&DetectedService> = services
        .iter()
        .filter(|s| s.kind == lpm_domain::service::ServiceKind::Backend)
        .collect();
    for consumer in services {
        let dir = consumer.working_dir.join_to(project_root);
        for f in ENV_FILES {
            let Ok(content) = std::fs::read_to_string(dir.join(f)) else {
                continue;
            };
            for (key, value) in parse_dotenv(&content) {
                if !key
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                {
                    continue;
                }
                if out
                    .iter()
                    .any(|l| l.consumer == consumer.name && l.env_var == key)
                {
                    continue;
                }
                let Some((port, rest)) = parse_local_url(&value) else {
                    continue;
                };
                let by_port = services
                    .iter()
                    .find(|s| s.name != consumer.name && s.default_port == Some(port));
                let provider = by_port.or_else(|| {
                    let k = key.to_uppercase();
                    (backends.len() == 1
                        && backends[0].name != consumer.name
                        && ["API", "BACKEND", "SERVER"].iter().any(|h| k.contains(h)))
                    .then(|| backends[0])
                });
                if let Some(p) = provider {
                    out.push(DetectedLink {
                        consumer: consumer.name.clone(),
                        provider: p.name.clone(),
                        env_var: key,
                        url_template: format!("http://localhost:{{port}}{rest}"),
                    });
                }
            }
        }
    }
    out
}
