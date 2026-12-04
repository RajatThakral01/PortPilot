//! `lpm config`: PortPilot settings from the terminal.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use anyhow::anyhow;
use lpm_tui::client::Client;
use serde_json::{json, Value};

/// One setting `lpm config` knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Name on the command line.
    pub name: &'static str,
    /// What it does.
    pub help: &'static str,
    /// Example value.
    pub example: &'static str,
    /// Default value.
    pub default: &'static str,
}

/// Every setting, in display order.
pub const KEYS: &[Key] = &[
    Key {
        name: "port-range",
        help: "ports PortPilot gives to services",
        example: "3100-3999",
        default: "3100-3999",
    },
    Key {
        name: "scan-depth",
        help: "folder levels a workspace scan looks into (1-6)",
        example: "4",
        default: "3",
    },
    Key {
        name: "stop-on-exit",
        help: "stop all services when the PortPilot service stops",
        example: "off",
        default: "on",
    },
    Key {
        name: "max-running",
        help: "most services running at the same time",
        example: "30",
        default: "20",
    },
    Key {
        name: "startup-timeout",
        help: "seconds a new service may take to become ready",
        example: "90",
        default: "60",
    },
    Key {
        name: "health-interval",
        help: "seconds between health checks of new services",
        example: "10",
        default: "5",
    },
    Key {
        name: "log-lines",
        help: "log lines kept in memory per service",
        example: "5000",
        default: "2000",
    },
    Key {
        name: "theme",
        help: "look of the PortPilot window: system, light or dark",
        example: "dark",
        default: "system",
    },
];

/// `lpm config …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigCmd {
    /// `lpm config` / `lpm config list`.
    List,
    /// `lpm config get <key>`.
    Get(String),
    /// `lpm config set <key> <value>`.
    Set(String, String),
}

fn find_key(name: &str) -> Result<&'static Key, String> {
    KEYS.iter().find(|k| k.name == name).ok_or_else(|| {
        format!(
            "unknown setting `{name}`. Settings: {}",
            KEYS.iter().map(|k| k.name).collect::<Vec<_>>().join(", ")
        )
    })
}

/// Parses `lpm config` arguments.
pub fn parse_config(rest: &[&str]) -> Result<ConfigCmd, String> {
    match rest {
        [] | ["list"] | ["ls"] => Ok(ConfigCmd::List),
        ["get", key] => find_key(key).map(|k| ConfigCmd::Get(k.name.into())),
        ["set", key, value] => find_key(key).map(|k| ConfigCmd::Set(k.name.into(), (*value).to_string())),
        ["set", key] => Err(format!("usage: lpm config set {key} <value>")),
        _ => Err("usage: lpm config [list | get <key> | set <key> <value>]".into()),
    }
}

fn on_off(v: &str) -> Result<bool, String> {
    match v.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => Err(format!("`{v}` is not on or off")),
    }
}

fn number(v: &str) -> Result<u64, String> {
    v.trim()
        .parse::<u64>()
        .map_err(|_| format!("`{v}` is not a whole number"))
}

/// The `PATCH /settings` body that sets `key` to `value`. `current` is the
/// present settings (needed for the health-check fields, which are sent whole).
pub fn patch_for(key: &str, value: &str, current: &Value) -> Result<Value, String> {
    let k = find_key(key)?;
    Ok(match k.name {
        "port-range" => {
            let (a, b) = value
                .split_once(['-', ':', '–'])
                .ok_or_else(|| format!("`{value}` is not a range like 3100-3999"))?;
            json!({ "port_range": { "start": number(a)?, "end": number(b)? } })
        }
        "scan-depth" => json!({ "scan_depth": number(value)? }),
        "stop-on-exit" => json!({ "stop_on_exit": on_off(value)? }),
        "max-running" => json!({ "max_running_services": number(value)? }),
        "log-lines" => json!({ "log_buffer_lines": number(value)? }),
        "startup-timeout" | "health-interval" => {
            let mut hc = current["default_health_check"].clone();
            if !hc.is_object() {
                return Err("couldn't read the current health check settings".into());
            }
            let field = if k.name == "startup-timeout" {
                "startup_timeout_secs"
            } else {
                "interval_secs"
            };
            hc[field] = json!(number(value)?);
            json!({ "default_health_check": hc })
        }
        "theme" => {
            let t = value.to_ascii_lowercase();
            if !["system", "light", "dark"].contains(&t.as_str()) {
                return Err(format!("`{value}` is not system, light or dark"));
            }
            json!({ "theme": t })
        }
        _ => return Err(format!("unknown setting `{key}`")),
    })
}

/// Value of `key` in a `GET /settings` body, as `lpm config set` takes it.
pub fn value_of(key: &str, s: &Value) -> String {
    let n = |v: &Value| v.as_u64().map(|x| x.to_string()).unwrap_or_else(|| "?".into());
    match key {
        "port-range" => format!("{}-{}", n(&s["port_range"]["start"]), n(&s["port_range"]["end"])),
        "scan-depth" => n(&s["scan_depth"]),
        "stop-on-exit" => match s["stop_on_exit"].as_bool() {
            Some(true) => "on".into(),
            Some(false) => "off".into(),
            None => "?".into(),
        },
        "max-running" => n(&s["max_running_services"]),
        "startup-timeout" => n(&s["default_health_check"]["startup_timeout_secs"]),
        "health-interval" => n(&s["default_health_check"]["interval_secs"]),
        "log-lines" => n(&s["log_buffer_lines"]),
        "theme" => s["theme"].as_str().unwrap_or("?").to_string(),
        _ => "?".into(),
    }
}

/// The `lpm config` table.
pub fn render_list(s: &Value) -> String {
    let mut out = String::from("SETTING          VALUE       MEANING\n");
    for k in KEYS {
        out.push_str(&format!(
            "{:<16} {:<11} {}\n",
            k.name,
            value_of(k.name, s),
            k.help
        ));
    }
    out.push_str(&format!(
        "\nruntime: {} (set with LPM_RUNTIME)\n",
        s["runtime"].as_str().unwrap_or("?")
    ));
    if let Some(roots) = s["workspace_roots"].as_array() {
        if !roots.is_empty() {
            out.push_str("workspace folders (change on the Scan section of the PortPilot window):\n");
            for r in roots {
                out.push_str(&format!("  {}\n", r["path"].as_str().unwrap_or("?")));
            }
        }
    }
    out.push_str(
        "\nChange one: lpm config set <setting> <value>   e.g. lpm config set port-range 4000-4999\n",
    );
    out
}

/// `lpm config …`.
pub fn config(client: &Client, cmd: ConfigCmd) -> anyhow::Result<()> {
    let settings = client
        .call("GET", "/settings", None)
        .map_err(|e| anyhow!("{e}"))?;
    match cmd {
        ConfigCmd::List => print!("{}", render_list(&settings)),
        ConfigCmd::Get(key) => println!("{}", value_of(&key, &settings)),
        ConfigCmd::Set(key, value) => {
            let patch = patch_for(&key, &value, &settings).map_err(|e| anyhow!(e))?;
            let after = client
                .call("PATCH", "/settings", Some(patch))
                .map_err(|e| anyhow!("{e}"))?;
            println!("{key} = {}", value_of(&key, &after));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current() -> Value {
        json!({
            "port_range": { "start": 3100, "end": 3999 }, "scan_depth": 3, "stop_on_exit": true,
            "max_running_services": 20, "log_buffer_lines": 2000, "theme": "system", "runtime": "native",
            "default_health_check": { "type": "tcp", "interval_secs": 5, "timeout_secs": 2, "startup_timeout_secs": 60 },
            "workspace_roots": [{ "id": "r", "path": "C:\\code" }]
        })
    }

    #[test]
    fn parses_config_commands() {
        assert_eq!(parse_config(&[]), Ok(ConfigCmd::List));
        assert_eq!(
            parse_config(&["get", "scan-depth"]),
            Ok(ConfigCmd::Get("scan-depth".into()))
        );
        assert_eq!(
            parse_config(&["set", "theme", "dark"]),
            Ok(ConfigCmd::Set("theme".into(), "dark".into()))
        );
        assert!(parse_config(&["set", "nope", "1"])
            .unwrap_err()
            .contains("unknown setting"));
        assert!(parse_config(&["set", "theme"]).is_err());
    }

    #[test]
    fn builds_patches() {
        let c = current();
        assert_eq!(
            patch_for("port-range", "4000-4999", &c).unwrap(),
            json!({ "port_range": { "start": 4000, "end": 4999 } })
        );
        assert_eq!(
            patch_for("stop-on-exit", "off", &c).unwrap(),
            json!({ "stop_on_exit": false })
        );
        assert_eq!(
            patch_for("theme", "Dark", &c).unwrap(),
            json!({ "theme": "dark" })
        );
        let hc = patch_for("startup-timeout", "90", &c).unwrap();
        assert_eq!(hc["default_health_check"]["startup_timeout_secs"], 90);
        assert_eq!(
            hc["default_health_check"]["interval_secs"], 5,
            "other fields kept"
        );
        assert!(patch_for("port-range", "4000", &c).is_err());
        assert!(patch_for("scan-depth", "deep", &c).is_err());
        assert!(patch_for("stop-on-exit", "maybe", &c).is_err());
        assert!(patch_for("theme", "pink", &c).is_err());
    }

    #[test]
    fn shows_values() {
        let c = current();
        assert_eq!(value_of("port-range", &c), "3100-3999");
        assert_eq!(value_of("stop-on-exit", &c), "on");
        assert_eq!(value_of("startup-timeout", &c), "60");
        let list = render_list(&c);
        for k in KEYS {
            assert!(list.contains(k.name), "{}", k.name);
        }
        assert!(list.contains("C:\\code"));
        assert!(list.contains("runtime: native"));
    }
}
