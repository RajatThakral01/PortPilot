//! Tests for env composition and the managed env-file block.
use lpm_domain::env::*;
use lpm_domain::service::EnvOverride;

fn map(pairs: &[(&str, &str)]) -> EnvMap {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn compose_precedence() {
    let base = map(&[("PATH", "/bin"), ("PORT", "1")]);
    let overrides = vec![
        EnvOverride {
            key: "PORT".into(),
            value: "2".into(),
            force: false,
        },
        EnvOverride {
            key: "A".into(),
            value: "user".into(),
            force: false,
        },
        EnvOverride {
            key: "API".into(),
            value: "forced".into(),
            force: true,
        },
    ];
    let computed = map(&[("PORT", "3101"), ("API", "http://localhost:3102")]);
    let env = compose(&base, &overrides, &computed);
    assert_eq!(env["PORT"], "3101");
    assert_eq!(env["A"], "user");
    assert_eq!(env["API"], "forced");
    assert_eq!(env["PATH"], "/bin");
}

#[test]
fn block_appended_to_empty_and_plain_files() {
    let vars = map(&[("VITE_API_URL", "http://localhost:3102")]);
    assert_eq!(
        render_managed_block("", &vars),
        "# >>> lpm managed >>>\nVITE_API_URL=http://localhost:3102\n# <<< lpm managed <<<\n"
    );
    let out = render_managed_block("A=1", &vars);
    assert!(out.starts_with("A=1\n# >>> lpm managed >>>\n"));
}

#[test]
fn block_replaced_in_place_and_rest_preserved() {
    let original = "A=1\n# >>> lpm managed >>>\nOLD=x\n# <<< lpm managed <<<\nB=2\n";
    let out = render_managed_block(original, &map(&[("NEW", "y")]));
    assert_eq!(
        out,
        "A=1\n# >>> lpm managed >>>\nNEW=y\n# <<< lpm managed <<<\nB=2\n"
    );
}

#[test]
fn crlf_preserved() {
    let original = "A=1\r\nB=2\r\n";
    let out = render_managed_block(original, &map(&[("X", "1")]));
    assert_eq!(
        out,
        "A=1\r\nB=2\r\n# >>> lpm managed >>>\r\nX=1\r\n# <<< lpm managed <<<\r\n"
    );
    let removed = render_managed_block(&out, &EnvMap::new());
    assert_eq!(removed, original);
}

#[test]
fn removing_block_restores_original() {
    let original = "A=1\nB=2\n";
    let with = render_managed_block(original, &map(&[("X", "1")]));
    assert_eq!(render_managed_block(&with, &EnvMap::new()), original);
    assert_eq!(render_managed_block(original, &EnvMap::new()), original);
}

#[test]
fn quoting_and_parsing() {
    assert_eq!(dotenv_value("plain"), "plain");
    assert_eq!(dotenv_value("a b"), "\"a b\"");
    assert_eq!(dotenv_value("say \"hi\""), "\"say \\\"hi\\\"\"");
    let parsed = parse_dotenv("# c\nexport A=1\nB=\"x y\"\nC='z'\nD=v # comment\n\nbad\n");
    assert_eq!(
        parsed,
        vec![
            ("A".into(), "1".into()),
            ("B".into(), "x y".into()),
            ("C".into(), "z".into()),
            ("D".into(), "v".into())
        ]
    );
    assert!(is_secret_key("DB_PASSWORD") && !is_secret_key("PORT"));
}
