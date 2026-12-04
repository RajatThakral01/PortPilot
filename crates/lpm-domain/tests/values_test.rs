//! Tests for ids, port, path and command value objects.
mod common;

use lpm_domain::command::CommandSpec;
use lpm_domain::ids::ServiceId;
use lpm_domain::path::{is_within, RelativePath};
use lpm_domain::port::{Port, PortRange};
use std::path::Path;

#[test]
fn ids_roundtrip_and_reject_garbage() {
    let id = ServiceId::new();
    assert_eq!(ServiceId::parse(&id.to_string()).unwrap(), id);
    assert!(ServiceId::parse("nope").is_err());
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, format!("\"{id}\""));
}

#[test]
fn port_bounds() {
    assert!(Port::new(1023).is_err());
    assert!(Port::new(65536).is_err());
    assert_eq!(Port::new(3000).unwrap().get(), 3000);
    assert!(serde_json::from_str::<Port>("80").is_err());
}

#[test]
fn port_range_validation() {
    assert!(PortRange::new(5000, 4000).is_err());
    assert!(PortRange::new(1000, 2000).is_err());
    assert!(PortRange::new(3000, 3000).is_err());
    let r = PortRange::new(3100, 3102).unwrap();
    assert_eq!(r.iter().collect::<Vec<_>>(), vec![3100, 3101, 3102]);
    assert!(r.contains(3101) && !r.contains(3103));
}

#[test]
fn relative_path_rules() {
    assert_eq!(RelativePath::new("a\\b/./c/").unwrap().as_str(), "a/b/c");
    assert!(RelativePath::new("").unwrap().is_root());
    assert!(RelativePath::new("../x").is_err());
    assert!(RelativePath::new("a/../../x").is_err());
    assert!(RelativePath::new("/etc").is_err());
    assert!(RelativePath::new("C:\\x").is_err());
    assert!(RelativePath::new("a\0b").is_err());
    let joined = RelativePath::new("web/app").unwrap().join_to(Path::new("/p"));
    assert!(joined.ends_with("web/app"));
}

#[test]
fn within_checks_by_component() {
    assert!(is_within(Path::new("/ws"), Path::new("/ws/proj")));
    assert!(is_within(Path::new("/ws"), Path::new("/ws")));
    assert!(!is_within(Path::new("/ws"), Path::new("/wsx/proj")));
}

#[test]
fn command_validation_and_render() {
    assert!(CommandSpec::new("", Vec::<String>::new())
        .validate("command")
        .is_err());
    assert!(CommandSpec::new("a", ["b\0"]).validate("command").is_err());
    assert!(CommandSpec::new("a", ["x".repeat(5000)])
        .validate("command")
        .is_err());
    let c = CommandSpec::new("python", ["manage.py", "runserver", "{host}:{port}"]).render(3101, "127.0.0.1");
    assert_eq!(c.args[2], "127.0.0.1:3101");
}

#[test]
fn launch_command_appends_flags() {
    let mut s = common::service("web");
    s.port_strategy = lpm_domain::service::PortStrategy::Flag {
        template: vec![
            "--".into(),
            "--port".into(),
            "{port}".into(),
            "--host".into(),
            "{host}".into(),
        ],
    };
    let c = s.launch_command(3105, "0.0.0.0");
    assert_eq!(
        c.args,
        vec!["run", "dev", "--", "--port", "3105", "--host", "0.0.0.0"]
    );
}

#[test]
fn service_validation() {
    let mut s = common::service("api");
    assert!(s.validate().is_ok());
    s.name = "Bad Name".into();
    assert!(s.validate().is_err());
    let mut s = common::service("api");
    s.preferred_port = Some(80);
    assert!(s.validate().is_err());
    let mut s = common::service("api");
    s.env.push(lpm_domain::service::EnvOverride {
        key: "1BAD".into(),
        value: "x".into(),
        force: false,
    });
    assert!(s.validate().is_err());
    let mut s = common::service("api");
    s.depends_on.push(s.id);
    assert!(s.validate().is_err());
}

#[test]
fn slugify_cases() {
    assert_eq!(lpm_domain::service::slugify("My App_2"), "my-app-2");
    assert_eq!(lpm_domain::service::slugify("___"), "app");
}

#[test]
fn command_parse_line_splits_and_groups_quotes() {
    let c = CommandSpec::parse_line("  npm   run dev ").unwrap();
    assert_eq!(c, CommandSpec::new("npm", ["run", "dev"]));
    let c = CommandSpec::parse_line(r#"python "my server.py" --port 8000"#).unwrap();
    assert_eq!(c, CommandSpec::new("python", ["my server.py", "--port", "8000"]));
    let c = CommandSpec::parse_line("node -e 'console.log(1)'").unwrap();
    assert_eq!(c, CommandSpec::new("node", ["-e", "console.log(1)"]));
    let c = CommandSpec::parse_line(r#"run "" x"#).unwrap();
    assert_eq!(c, CommandSpec::new("run", ["", "x"]));
}

#[test]
fn command_parse_line_rejects_empty_and_unclosed() {
    assert!(CommandSpec::parse_line("   ").is_err());
    assert!(CommandSpec::parse_line(r#"python "oops"#).is_err());
}
