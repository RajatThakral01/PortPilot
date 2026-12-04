//! Per-ecosystem service detectors (Node, Python, Rust, Go, Java, Ruby, PHP).
//! Each detector maps a framework to its dev command, port flag and default port.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use lpm_application::ports::DetectedService;
use lpm_domain::command::CommandSpec;
use lpm_domain::path::RelativePath;
use lpm_domain::service::{Framework, PackageManager, PortStrategy, ServiceKind};

/// Runs every detector on `dir`; first match wins. `name`/`working_dir`
/// are placeholders the caller overwrites.
pub fn detect_service(dir: &Path) -> Option<DetectedService> {
    node(dir)
        .or_else(|| python(dir))
        .or_else(|| rust(dir))
        .or_else(|| go(dir))
        .or_else(|| java(dir))
        .or_else(|| ruby(dir))
        .or_else(|| php(dir))
}

#[allow(clippy::too_many_arguments)]
fn svc(
    kind: ServiceKind,
    framework: Framework,
    command: CommandSpec,
    install: Option<CommandSpec>,
    pm: Option<PackageManager>,
    port_strategy: PortStrategy,
    default_port: u16,
    confidence: f32,
) -> DetectedService {
    DetectedService {
        name: String::new(),
        kind,
        framework,
        working_dir: RelativePath::root(),
        command,
        install_command: install,
        package_manager: pm,
        port_strategy,
        default_port: Some(default_port),
        health_check: None,
        confidence,
    }
}

fn env_port(var: &str) -> PortStrategy {
    PortStrategy::Env { var: var.into() }
}

fn flags(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn read(dir: &Path, file: &str) -> Option<String> {
    fs::read_to_string(dir.join(file)).ok()
}

// ------------------------------------------------------------------ Node

/// Package manager from lockfiles in `dir` or up to two parents (monorepos).
fn node_pm(dir: &Path) -> (PackageManager, bool) {
    let mut d = Some(dir);
    for _ in 0..3 {
        let Some(cur) = d else { break };
        if cur.join("pnpm-lock.yaml").exists() {
            return (PackageManager::Pnpm, true);
        }
        if cur.join("yarn.lock").exists() {
            return (PackageManager::Yarn, true);
        }
        if cur.join("bun.lockb").exists() || cur.join("bun.lock").exists() {
            return (PackageManager::Bun, true);
        }
        if cur.join("package-lock.json").exists() {
            return (PackageManager::Npm, true);
        }
        d = cur.parent();
    }
    (PackageManager::Npm, false)
}

fn node(dir: &Path) -> Option<DetectedService> {
    let pkg: serde_json::Value = serde_json::from_str(&read(dir, "package.json")?).ok()?;
    let scripts = pkg
        .get("scripts")
        .and_then(|s| s.as_object())
        .cloned()
        .unwrap_or_default();
    let mut deps: HashSet<String> = HashSet::new();
    for key in ["dependencies", "devDependencies"] {
        if let Some(o) = pkg.get(key).and_then(|d| d.as_object()) {
            deps.extend(o.keys().cloned());
        }
    }
    let has = |d: &str| deps.contains(d);
    let name_hint = pkg
        .get("name")
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .to_lowercase()
        + " "
        + &dir
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
    let (framework, kind, prefs, default): (Framework, ServiceKind, &[&str], u16) = if has("next") {
        (Framework::Nextjs, ServiceKind::Frontend, &["dev"], 3000)
    } else if has("@angular/core") {
        (Framework::Angular, ServiceKind::Frontend, &["start", "dev"], 4200)
    } else if has("react-scripts") {
        (Framework::Cra, ServiceKind::Frontend, &["start"], 3000)
    } else if has("vite") {
        (
            Framework::Vite,
            ServiceKind::Frontend,
            &["dev", "start", "serve"],
            5173,
        )
    } else if has("@nestjs/core") {
        (
            Framework::Nestjs,
            ServiceKind::Backend,
            &["start:dev", "dev", "start"],
            3000,
        )
    } else if ["express", "fastify", "koa", "hono", "@hapi/hapi", "restify"]
        .iter()
        .any(|d| has(d))
    {
        (
            Framework::Express,
            ServiceKind::Backend,
            &["dev", "start:dev", "start"],
            3000,
        )
    } else {
        let kind = if ["web", "client", "frontend", "ui", "site"]
            .iter()
            .any(|h| name_hint.contains(h))
        {
            ServiceKind::Frontend
        } else {
            ServiceKind::Backend
        };
        (Framework::NodeGeneric, kind, &["dev", "start"], 3000)
    };
    let script = prefs.iter().find(|s| scripts.contains_key(**s))?;
    let script_body = scripts.get(*script).and_then(|v| v.as_str()).unwrap_or("");
    let (pm, has_lock) = node_pm(dir);
    let program = match pm {
        PackageManager::Pnpm => "pnpm",
        PackageManager::Yarn => "yarn",
        PackageManager::Bun => "bun",
        _ => "npm",
    };
    let install = match pm {
        PackageManager::Pnpm => CommandSpec::new("pnpm", ["install", "--frozen-lockfile"]),
        PackageManager::Yarn => CommandSpec::new("yarn", ["install", "--frozen-lockfile"]),
        PackageManager::Bun => CommandSpec::new("bun", ["install"]),
        _ if has_lock => CommandSpec::new("npm", ["ci"]),
        _ => CommandSpec::new("npm", ["install"]),
    };
    let port_flags: Option<Vec<String>> = match framework {
        Framework::Vite => Some(flags(&["--port", "{port}", "--strictPort", "--host", "{host}"])),
        Framework::Nextjs => Some(flags(&["-p", "{port}", "-H", "{host}"])),
        Framework::Angular => Some(flags(&["--port", "{port}", "--host", "{host}"])),
        _ => None,
    };
    let strategy = match port_flags {
        Some(mut f) => {
            // npm needs `--` to forward args to the script; pnpm/yarn/bun forward directly.
            if pm == PackageManager::Npm {
                f.insert(0, "--".into());
            }
            PortStrategy::Flag { template: f }
        }
        None => env_port("PORT"),
    };
    let mut confidence = if framework == Framework::NodeGeneric {
        0.6
    } else {
        0.9
    };
    if script_body.contains("--port") || script_body.contains(" -p ") {
        confidence -= 0.3;
    }
    Some(svc(
        kind,
        framework,
        CommandSpec::new(program, ["run", script]),
        Some(install),
        Some(pm),
        strategy,
        default,
        confidence,
    ))
}

// ------------------------------------------------------------------ Python

fn python_deps(dir: &Path) -> String {
    let mut text = String::new();
    for f in [
        "requirements.txt",
        "requirements-dev.txt",
        "requirements/base.txt",
        "pyproject.toml",
        "Pipfile",
        "setup.py",
    ] {
        if let Some(s) = read(dir, f) {
            text.push_str(&s.to_lowercase());
            text.push('\n');
        }
    }
    text
}

/// Finds `<var> = FastAPI(` and returns `(module, var)`.
fn find_fastapi_app(dir: &Path) -> Option<(String, String)> {
    for rel in [
        "main.py",
        "app.py",
        "server.py",
        "app/main.py",
        "src/main.py",
        "api/main.py",
        "src/app/main.py",
        "app/app.py",
    ] {
        let Some(src) = read(dir, rel) else { continue };
        for line in src.lines() {
            let l = line.trim();
            if let Some(idx) = l.find("FastAPI(") {
                let lhs = l[..idx].trim_end().trim_end_matches('=').trim();
                let var = lhs.split(':').next().unwrap_or("").trim();
                if !var.is_empty() && var.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    let module = rel.trim_end_matches(".py").replace('/', ".");
                    return Some((module, var.to_string()));
                }
            }
        }
    }
    None
}

fn python(dir: &Path) -> Option<DetectedService> {
    let deps = python_deps(dir);
    let has_manage = dir.join("manage.py").exists();
    let pm = if dir.join("poetry.lock").exists() {
        PackageManager::Poetry
    } else if dir.join("uv.lock").exists() {
        PackageManager::Uv
    } else {
        PackageManager::Pip
    };
    let install = match pm {
        PackageManager::Poetry => Some(CommandSpec::new("poetry", ["install"])),
        PackageManager::Uv => Some(CommandSpec::new("uv", ["sync"])),
        _ if dir.join("requirements.txt").exists() => Some(CommandSpec::new(
            "python",
            ["-m", "pip", "install", "-r", "requirements.txt"],
        )),
        _ => None,
    };
    let host_port = PortStrategy::Flag {
        template: flags(&["--host", "{host}", "--port", "{port}"]),
    };
    if has_manage && (deps.contains("django") || read(dir, "manage.py").is_some_and(|m| m.contains("django")))
    {
        return Some(svc(
            ServiceKind::Backend,
            Framework::Django,
            CommandSpec::new("python", ["manage.py", "runserver"]),
            install,
            Some(pm),
            PortStrategy::Flag {
                template: flags(&["{host}:{port}"]),
            },
            8000,
            0.9,
        ));
    }
    if deps.contains("fastapi") {
        let (module, var) = find_fastapi_app(dir).unwrap_or_else(|| ("main".into(), "app".into()));
        return Some(svc(
            ServiceKind::Backend,
            Framework::Fastapi,
            CommandSpec::new(
                "python",
                ["-m", "uvicorn", &format!("{module}:{var}"), "--reload"],
            ),
            install,
            Some(pm),
            host_port,
            8000,
            0.85,
        ));
    }
    if deps.contains("flask") {
        return Some(svc(
            ServiceKind::Backend,
            Framework::Flask,
            CommandSpec::new("python", ["-m", "flask", "run"]),
            install,
            Some(pm),
            host_port,
            5000,
            0.8,
        ));
    }
    None
}

// ------------------------------------------------------------------ Rust

fn rust(dir: &Path) -> Option<DetectedService> {
    let manifest: toml::Value = toml::from_str(&read(dir, "Cargo.toml")?).ok()?;
    manifest.get("package")?;
    if !dir.join("src/main.rs").exists() && manifest.get("bin").is_none() {
        return None;
    }
    let deps = manifest
        .get("dependencies")
        .and_then(|d| d.as_table())
        .cloned()
        .unwrap_or_default();
    let web = [
        "axum",
        "actix-web",
        "rocket",
        "warp",
        "poem",
        "salvo",
        "tide",
        "hyper",
    ];
    if !web.iter().any(|w| deps.contains_key(*w)) {
        return None;
    }
    let rocket = deps.contains_key("rocket");
    Some(svc(
        ServiceKind::Backend,
        Framework::Rust,
        CommandSpec::new("cargo", ["run"]),
        None,
        Some(PackageManager::Cargo),
        env_port(if rocket { "ROCKET_PORT" } else { "PORT" }),
        if rocket { 8000 } else { 8080 },
        0.8,
    ))
}

// ------------------------------------------------------------------ Go

fn go(dir: &Path) -> Option<DetectedService> {
    let gomod = read(dir, "go.mod")?;
    let target = if dir.join("main.go").exists() {
        ".".to_string()
    } else {
        let cmd = dir.join("cmd");
        let mut found = None;
        if let Ok(rd) = fs::read_dir(&cmd) {
            let mut names: Vec<String> = rd
                .filter_map(Result::ok)
                .filter(|e| e.path().join("main.go").exists())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            found = names.into_iter().next().map(|n| format!("./cmd/{n}"));
        }
        found?
    };
    let web_mods = [
        "gin-gonic/gin",
        "labstack/echo",
        "gofiber/fiber",
        "go-chi/chi",
        "gorilla/mux",
    ];
    let main_src = read(dir, "main.go").unwrap_or_default();
    if !web_mods.iter().any(|m| gomod.contains(m)) && !main_src.contains("net/http") {
        return None;
    }
    Some(svc(
        ServiceKind::Backend,
        Framework::Go,
        CommandSpec::new("go", ["run", &target]),
        None,
        Some(PackageManager::Go),
        env_port("PORT"),
        8080,
        0.75,
    ))
}

// ------------------------------------------------------------------ Java

fn java(dir: &Path) -> Option<DetectedService> {
    if let Some(pom) = read(dir, "pom.xml") {
        if pom.contains("spring-boot") {
            let program = if dir.join("mvnw").exists() || dir.join("mvnw.cmd").exists() {
                "./mvnw"
            } else {
                "mvn"
            };
            return Some(svc(
                ServiceKind::Backend,
                Framework::SpringBoot,
                CommandSpec::new(program, ["spring-boot:run"]),
                None,
                Some(PackageManager::Maven),
                env_port("SERVER_PORT"),
                8080,
                0.85,
            ));
        }
    }
    let gradle = read(dir, "build.gradle").or_else(|| read(dir, "build.gradle.kts"))?;
    if !gradle.contains("org.springframework.boot") {
        return None;
    }
    let program = if dir.join("gradlew").exists() || dir.join("gradlew.bat").exists() {
        "./gradlew"
    } else {
        "gradle"
    };
    Some(svc(
        ServiceKind::Backend,
        Framework::SpringBoot,
        CommandSpec::new(program, ["bootRun"]),
        None,
        Some(PackageManager::Gradle),
        env_port("SERVER_PORT"),
        8080,
        0.85,
    ))
}

// ------------------------------------------------------------------ Ruby / PHP

fn ruby(dir: &Path) -> Option<DetectedService> {
    let gemfile = read(dir, "Gemfile")?;
    if !gemfile.contains("rails") || !dir.join("bin/rails").exists() {
        return None;
    }
    Some(svc(
        ServiceKind::Backend,
        Framework::Rails,
        CommandSpec::new("ruby", ["bin/rails", "server"]),
        Some(CommandSpec::new("bundle", ["install"])),
        Some(PackageManager::Bundler),
        PortStrategy::Flag {
            template: flags(&["-p", "{port}", "-b", "{host}"]),
        },
        3000,
        0.85,
    ))
}

fn php(dir: &Path) -> Option<DetectedService> {
    if !dir.join("artisan").exists() || !read(dir, "composer.json")?.contains("laravel/framework") {
        return None;
    }
    Some(svc(
        ServiceKind::Backend,
        Framework::Laravel,
        CommandSpec::new("php", ["artisan", "serve"]),
        Some(CommandSpec::new("composer", ["install"])),
        Some(PackageManager::Composer),
        PortStrategy::Flag {
            template: flags(&["--host={host}", "--port={port}"]),
        },
        8000,
        0.85,
    ))
}
